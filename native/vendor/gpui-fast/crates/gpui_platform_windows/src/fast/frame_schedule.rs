//! Demand-driven Windows frames, including idle device recovery and manipulation tails.

use super::device_wake::DeviceWake;
use crate::direct_manipulation::DirectManipulationHandler;
use crate::{DrawCoordinator, WindowsPlatformInner, WindowsWindow, WindowsWindowInner};
use gpui::{DispatchEventResult, PlatformInput};
use gpui_util::ResultExt;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    Graphics::{
        Direct3D11::ID3D11Device,
        DirectManipulation::{DIRECTMANIPULATION_INERTIA, DIRECTMANIPULATION_RUNNING},
        Gdi::ValidateRect,
    },
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook},
        WindowsAndMessaging::{
            CHILDID_SELF, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, IsWindow, OBJID_WINDOW,
            WINEVENT_OUTOFCONTEXT,
        },
    },
};
use windows::core::Owned;

/// How long a touchpad contact keeps Direct Manipulation updating before its gesture starts.
const CONTACT_POLL: Duration = Duration::from_secs(1);

const UNCLOAK_RETRIES: u8 = 8;
const UNCLOAK_INTERVAL: Duration = Duration::from_millis(16);

#[derive(Default)]
pub(crate) struct FrameWake {
    pending: parking_lot::Mutex<bool>,
    changed: parking_lot::Condvar,
}

impl FrameWake {
    pub(crate) fn request(&self) {
        *self.pending.lock() = true;
        // A replacement GPU thread may start before the previous one exits.
        self.changed.notify_all();
    }

    fn wait(&self, stopped: &AtomicBool, timeout: Option<Duration>) -> bool {
        let mut pending = self.pending.lock();
        while !*pending && !stopped.load(Ordering::Acquire) {
            if let Some(timeout) = timeout {
                if self.changed.wait_for(&mut pending, timeout).timed_out() {
                    break;
                }
            } else {
                self.changed.wait(&mut pending);
            }
        }
        if stopped.load(Ordering::Acquire) {
            return false;
        }
        *pending = false;
        true
    }
}

const IDLE: u8 = 0;
const PENDING: u8 = 1;
const SUSPENDED: u8 = 2;

pub(crate) struct FrameRequest {
    state: AtomicU8,
    uncloak_retries: AtomicU8,
    wake: Arc<FrameWake>,
}

impl FrameRequest {
    pub(crate) fn new(wake: Arc<FrameWake>) -> Self {
        Self {
            state: AtomicU8::new(IDLE),
            uncloak_retries: AtomicU8::new(0),
            wake,
        }
    }

    pub(crate) fn request(&self) {
        // flush_effects schedules every dirty window on every update. While hidden,
        // leave demand suspended until a visibility transition or another worker pass.
        if self.transition(IDLE, PENDING) {
            self.wake.request();
        }
    }

    fn transition(&self, from: u8, to: u8) -> bool {
        self.state
            .compare_exchange(from, to, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    pub(crate) fn start(&self) {
        // The worker may already have consumed the wake for a pending request.
        self.state.swap(PENDING, Ordering::AcqRel);
        self.wake.request();
    }

    pub(crate) fn retry_device_recovery(&self) {
        // The device monitor runs before poll(), so even a PENDING window
        // needs a fresh wake to run the monitor again.
        self.start();
    }

    pub(crate) fn is_suspended(&self) -> bool {
        self.state.load(Ordering::Acquire) == SUSPENDED
    }

    pub(crate) fn resume(&self) {
        if self.state.swap(PENDING, Ordering::AcqRel) != PENDING {
            self.wake.request();
        }
    }

    fn resume_uncloak(&self) {
        // DWMWA_CLOAKED can lag EVENT_OBJECT_UNCLOAKED without another notification.
        self.uncloak_retries
            .store(UNCLOAK_RETRIES, Ordering::Release);
        self.resume();
    }

    fn poll(&self, is_presentable: impl FnOnce() -> bool) -> FrameStatus {
        // Consume before sampling. An earlier resume shares this pass. A later
        // one leaves PENDING and a fresh wake that neither CAS can erase (rscode#991).
        let requested = self.transition(PENDING, IDLE);
        // Take the budget before sampling so a concurrent uncloak keeps its own.
        let retries = if self.uncloak_retries.load(Ordering::Acquire) != 0 {
            self.uncloak_retries.swap(0, Ordering::AcqRel)
        } else {
            0
        };
        if !is_presentable() {
            self.transition(IDLE, SUSPENDED);
            if retries > 0 {
                self.uncloak_retries
                    .fetch_max(retries - 1, Ordering::AcqRel);
                return FrameStatus::UncloakPending;
            }
            FrameStatus::Hidden
        } else if requested || self.transition(SUSPENDED, IDLE) {
            // Another window or the fallback timer can discover an uncloak first.
            FrameStatus::Requested
        } else {
            FrameStatus::Idle
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FrameStatus {
    Invalid,
    Hidden,
    UncloakPending,
    Idle,
    Requested,
}

/// The VSync worker's side of the schedule: its wake, and the device-removal registration
/// that lets it sleep without polling for device loss.
pub(crate) struct Worker {
    wake: Arc<FrameWake>,
    device_wake: Option<DeviceWake>,
}

impl Worker {
    pub(crate) fn new(wake: Arc<FrameWake>, device: &ID3D11Device) -> Self {
        let device_wake = DeviceWake::start(device, &wake);
        Self { wake, device_wake }
    }

    pub(crate) fn wait(
        &self,
        stopped: &AtomicBool,
        poll_cloaking: bool,
        retrying_uncloak: bool,
    ) -> bool {
        let timeout = if retrying_uncloak {
            Some(UNCLOAK_INTERVAL)
        } else if self.device_wake.is_none() || poll_cloaking {
            // Recheck device loss or suspended windows when registration failed.
            Some(Duration::from_secs(1))
        } else {
            None
        };
        self.wake.wait(stopped, timeout)
    }

    /// Registers for removal of the device that replaced a lost one.
    pub(crate) fn watch(&mut self, device: &ID3D11Device) {
        self.device_wake = DeviceWake::start(device, &self.wake);
    }

    /// After the session's device monitor ran: registers for removal of the device it
    /// recreated, if it recreated one.
    pub(crate) fn watch_recovered(&mut self, device: &WatchedDevice) {
        if let Some(recovered) = device.0.lock().1.take() {
            self.watch(&recovered);
        }
    }
}

/// The device the VSync worker registers for removal: the session's device, and the one
/// zed#67885's device monitor recreated after a loss, until the worker takes it.
#[derive(Clone)]
pub(crate) struct WatchedDevice(Arc<parking_lot::Mutex<(ID3D11Device, Option<ID3D11Device>)>>);

impl WatchedDevice {
    pub(crate) fn new(graphics: &crate::graphics::GraphicsSession) -> Self {
        let device = gpui_renderer_d3d11::fast::device(graphics);
        Self(Arc::new(parking_lot::Mutex::new((device, None))))
    }

    /// Called from the device monitor's recovery callback with the new session snapshot.
    pub(crate) fn recovered(&self, graphics: &crate::graphics::GraphicsSession) {
        let device = gpui_renderer_d3d11::fast::device(graphics);
        let mut watched = self.0.lock();
        watched.0 = device.clone();
        watched.1 = Some(device);
    }

    pub(crate) fn device(&self) -> ID3D11Device {
        self.0.lock().0.clone()
    }
}

pub(crate) fn frame_wake(coordinator: &DrawCoordinator) -> Arc<FrameWake> {
    coordinator.fast_frame_wake.clone()
}

/// Retires the request even when presentation is suspended. Only a live, presentable
/// window with a request may latch a frame signal and be invalidated.
pub(crate) fn take_request(hwnd: HWND, request: &FrameRequest) -> FrameStatus {
    #[cfg(test)]
    crate::fast::native_tests::before_frame_request(hwnd);
    let status = request.poll(|| crate::is_window_presentable(hwnd));
    // SAFETY: IsWindow accepts a potentially stale handle from the worker's registry.
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return FrameStatus::Invalid;
    }
    status
}

thread_local! {
    static CLOAK_PLATFORM: RefCell<Weak<WindowsPlatformInner>> = const { RefCell::new(Weak::new()) };
}

pub(crate) struct CloakWatch {
    hook: Owned<HWINEVENTHOOK>,
    previous: Weak<WindowsPlatformInner>,
}

impl CloakWatch {
    pub(crate) fn registered(&self) -> bool {
        !self.hook.is_invalid()
    }
}

impl Drop for CloakWatch {
    fn drop(&mut self) {
        CLOAK_PLATFORM.replace(std::mem::take(&mut self.previous));
    }
}

/// DWM can uncloak an inactive window without sending it a window message. The
/// sleeping worker cannot discover that transition until something wakes it.
pub(crate) fn watch_cloaking(platform: &Rc<WindowsPlatformInner>) -> CloakWatch {
    // SetWinEventHook filters the event source. Windows does not guarantee that
    // shell cloak events originate on the HWND's thread or even in its process.
    // Listen across the desktop and accept only our tracked HWNDs in the callback.
    // SAFETY: The static out-of-context callback runs on this UI thread. The message
    // loop owns the hook and drops it on the same thread, unregistering it exactly once.
    let hook = unsafe {
        Owned::new(SetWinEventHook(
            EVENT_OBJECT_CLOAKED,
            EVENT_OBJECT_UNCLOAKED,
            None,
            Some(cloak_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        ))
    };
    if hook.is_invalid() {
        log::warn!("failed to register for window cloaking changes");
    }
    CloakWatch {
        hook,
        previous: CLOAK_PLATFORM.replace(Rc::downgrade(platform)),
    }
}

unsafe extern "system" fn cloak_changed(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _: u32,
    _: u32,
) {
    if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 {
        return;
    }
    let _ = std::panic::catch_unwind(|| {
        let Some(platform) = CLOAK_PLATFORM.with_borrow(Weak::upgrade) else {
            return;
        };
        if let Some(window) = platform.window_from_hwnd(hwnd) {
            if event == EVENT_OBJECT_UNCLOAKED {
                window.state.fast_frame_request.resume_uncloak();
                #[cfg(test)]
                crate::fast::native_tests::uncloaked(hwnd);
            }
            window.report_visibility();
        }
    });
}

/// A gap longer than this between frames means the worker woke from idle.
const IDLE_GAP: std::time::Duration = std::time::Duration::from_millis(40);

/// Waits for the VSync that paces the next frame on the VSync worker thread.
///
/// A worker woken from idle draws at once: DWM has nothing queued for the window, so the
/// Present lands at the next composition anyway, while `DwmFlush` after an idle period tends
/// to return early and fall back to sleeping a full interval. Frames that follow closely stay
/// on VSync, so continuous animation cannot spin.
pub(crate) fn next(
    vsync: &crate::vsync::VSyncProvider,
    last_frame: Option<Instant>,
) -> gpui::FrameRequestSource {
    if last_frame.is_none_or(|at| at.elapsed() > IDLE_GAP) {
        gpui::FrameRequestSource::LocalSchedule
    } else {
        vsync.wait_for_vsync()
    }
}

pub(crate) fn stop_vsync(stop: Arc<AtomicBool>, coordinator: &DrawCoordinator) {
    // Joining here would deadlock a worker sending a synchronous window message.
    stop.store(true, Ordering::Release);
    coordinator.fast_frame_wake.request();
}

pub(crate) fn new_request(coordinator: &DrawCoordinator) -> Arc<FrameRequest> {
    Arc::new(FrameRequest::new(coordinator.fast_frame_wake.clone()))
}

pub(crate) fn frame_waker(window: &WindowsWindow) -> Option<Rc<dyn Fn()>> {
    let request = window.state.fast_frame_request.clone();
    Some(Rc::new(move || request.request()))
}

pub(crate) fn schedule_frame(window: &WindowsWindow) {
    if window.state.fast_teardown.destroyed() {
        return;
    }
    window.state.fast_frame_request.request();
}

pub(crate) fn on_input(
    window: &WindowsWindow,
    mut callback: Box<dyn FnMut(PlatformInput) -> DispatchEventResult>,
) {
    #[cfg(test)]
    let hwnd = gpui::PlatformWindow::get_raw_handle(window).0 as usize;
    window
        .state
        .callbacks
        .input
        .set(Some(Box::new(move |event| {
            #[cfg(test)]
            crate::fast::native_tests::input(hwnd);
            let result = callback(event);
            result
        })));
}

pub(crate) fn defer_draw(window: &WindowsWindowInner, handle: HWND) {
    // Validate nested paints now and retry at VSync instead of spinning a modal message loop.
    validate_current_paint(handle);
    window.state.fast_frame_request.request();
}

pub(crate) fn validate_current_paint(handle: HWND) {
    // Retire only the current paint, before callbacks can request another one.
    // A trailing ValidateRect would also erase a concurrent worker invalidation.
    unsafe {
        ValidateRect(Some(handle), None).ok().log_err();
    }
}

/// Keeps Direct Manipulation updating while a touchpad gesture may be in progress.
pub(crate) struct ManipulationFrames {
    request: Arc<FrameRequest>,
    contact_at: Cell<Option<Instant>>,
}

impl ManipulationFrames {
    pub(crate) fn new(request: Arc<FrameRequest>) -> Self {
        Self {
            request,
            contact_at: Cell::new(None),
        }
    }

    pub(crate) fn contact(&self) {
        self.contact_at.set(Some(Instant::now()));
        self.request.request();
    }
}

pub(crate) fn update_manipulation(handler: &DirectManipulationHandler) {
    let frames = &handler.fast_manipulation;
    unsafe {
        handler.update_manager.Update(None).log_err();
        let running = handler.viewport.GetStatus().is_ok_and(|status| {
            status == DIRECTMANIPULATION_RUNNING || status == DIRECTMANIPULATION_INERTIA
        });
        if running {
            frames.contact_at.set(None);
        }
        // Direct Manipulation consumes a contact's pointer messages, so until the gesture
        // starts nothing else requests the frames that run Update.
        let contact = frames
            .contact_at
            .get()
            .is_some_and(|at| at.elapsed() < CONTACT_POLL);
        if running || contact {
            frames.request.request();
        } else {
            frames.contact_at.set(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FrameRequest, FrameStatus, FrameWake, IDLE, PENDING, SUSPENDED, UNCLOAK_RETRIES};
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        thread,
        time::Duration,
    };

    #[test]
    fn window_registration_schedules_initial_frame() {
        for (requested, consumed) in [(false, false), (true, false), (true, true)] {
            let wake = Arc::new(FrameWake::default());
            let request = FrameRequest::new(wake.clone());
            if requested {
                request.request();
                assert!(wake.wait(&AtomicBool::new(false), None));
            }
            if consumed {
                assert_eq!(request.poll(|| true), FrameStatus::Requested);
            }
            request.start();
            assert!(*wake.pending.lock());
            assert!(wake.wait(&AtomicBool::new(false), None));
            assert_eq!(request.poll(|| true), FrameStatus::Requested);
            assert_eq!(request.poll(|| true), FrameStatus::Idle);
            assert!(!*wake.pending.lock());
        }
    }

    #[test]
    fn hidden_registration_suppresses_dirty_wakes_until_resume() {
        let wake = Arc::new(FrameWake::default());
        let request = FrameRequest::new(wake.clone());
        let stop = AtomicBool::new(false);
        request.start();
        assert!(*wake.pending.lock());
        assert!(wake.wait(&stop, None));
        assert_eq!(request.poll(|| false), FrameStatus::Hidden);
        for _ in 0..100 {
            request.request();
            assert_eq!(request.state.load(Ordering::Acquire), SUSPENDED);
            assert!(!*wake.pending.lock());
        }

        request.resume();
        assert!(*wake.pending.lock());
        assert!(wake.wait(&stop, None));
        assert_eq!(request.poll(|| true), FrameStatus::Requested);
        request.request();
        assert!(*wake.pending.lock());
        assert!(wake.wait(&stop, None));
        assert_eq!(request.poll(|| true), FrameStatus::Requested);
        assert_eq!(request.poll(|| true), FrameStatus::Idle);
        assert!(!*wake.pending.lock());
    }

    #[test]
    fn delayed_uncloak_requests_one_frame_and_clears_retries() {
        let wake = Arc::new(FrameWake::default());
        let request = FrameRequest::new(wake.clone());
        assert_eq!(request.poll(|| false), FrameStatus::Hidden);
        request.resume_uncloak();
        assert!(std::mem::take(&mut *wake.pending.lock()));
        for _ in 0..2 {
            assert_eq!(request.poll(|| false), FrameStatus::UncloakPending);
            assert!(!*wake.pending.lock());
        }
        assert_eq!(request.poll(|| true), FrameStatus::Requested);
        assert_eq!(request.uncloak_retries.load(Ordering::Acquire), 0);
        assert_eq!(request.poll(|| true), FrameStatus::Idle);
        assert_eq!(request.poll(|| false), FrameStatus::Hidden);
        assert!(!*wake.pending.lock());
    }

    #[test]
    fn still_hidden_after_uncloak_exhausts_retries_and_parks() {
        let wake = Arc::new(FrameWake::default());
        let request = FrameRequest::new(wake.clone());
        request.resume_uncloak();
        assert!(std::mem::take(&mut *wake.pending.lock()));
        for _ in 0..UNCLOAK_RETRIES {
            assert_eq!(request.poll(|| false), FrameStatus::UncloakPending);
            assert!(!*wake.pending.lock());
        }
        assert_eq!(request.poll(|| false), FrameStatus::Hidden);
        assert_eq!(request.uncloak_retries.load(Ordering::Acquire), 0);
        for _ in 0..10 {
            request.request();
            assert!(request.is_suspended());
            assert!(!*wake.pending.lock());
        }
    }

    #[test]
    fn uncloak_during_visibility_sample_keeps_its_full_retry_budget() {
        for visible in [false, true] {
            let wake = Arc::new(FrameWake::default());
            let request = FrameRequest::new(wake.clone());
            request.resume_uncloak();
            assert!(std::mem::take(&mut *wake.pending.lock()));
            request.poll(|| {
                request.resume_uncloak();
                visible
            });
            assert!(*wake.pending.lock());
            assert_eq!(
                request.uncloak_retries.load(Ordering::Acquire),
                UNCLOAK_RETRIES
            );
        }
    }

    #[test]
    fn fallback_pass_recovers_suspended_demand_once() {
        let wake = Arc::new(FrameWake::default());
        let request = FrameRequest::new(wake.clone());
        assert_eq!(request.poll(|| false), FrameStatus::Hidden);
        request.request();
        assert_eq!(request.poll(|| false), FrameStatus::Hidden);
        assert_eq!(request.poll(|| true), FrameStatus::Requested);
        assert_eq!(request.state.load(Ordering::Acquire), IDLE);
        assert_eq!(request.poll(|| true), FrameStatus::Idle);
        assert!(!*wake.pending.lock());
    }

    #[test]
    fn failed_device_recovery_wakes_worker_even_with_a_pending_request() {
        let wake = Arc::new(FrameWake::default());
        let request = FrameRequest::new(wake.clone());
        let stop = AtomicBool::new(false);
        request.request();
        assert!(wake.wait(&stop, None));
        assert!(!*wake.pending.lock());
        assert_eq!(request.state.load(Ordering::Acquire), PENDING);

        request.retry_device_recovery();
        assert!(*wake.pending.lock());
        assert_eq!(request.poll(|| true), FrameStatus::Requested);
        assert!(wake.wait(&stop, None));
    }

    #[test]
    fn show_before_the_worker_takes_the_request_shares_the_current_pass() {
        let wake = Arc::new(FrameWake::default());
        let request = FrameRequest::new(wake.clone());
        request.start();
        assert!(wake.wait(&AtomicBool::new(false), None));
        request.resume();
        assert_eq!(request.poll(|| true), FrameStatus::Requested);
        assert_eq!(request.poll(|| true), FrameStatus::Idle);
        assert!(!*wake.pending.lock());
    }

    #[test]
    fn start_or_resume_during_visibility_sample_preserves_the_new_wake() {
        // Inject the UI operation between the worker's two atomic operations.
        // This covers both orders relative to the visibility change without sleeps.
        for initial in [IDLE, PENDING, SUSPENDED] {
            for visible in [false, true] {
                for schedule in [FrameRequest::start, FrameRequest::resume] {
                    let wake = Arc::new(FrameWake::default());
                    let request = FrameRequest::new(wake.clone());
                    request.state.store(initial, Ordering::Release);
                    let status = request.poll(|| {
                        schedule(&request);
                        visible
                    });
                    let expected = if !visible {
                        FrameStatus::Hidden
                    } else if initial == PENDING {
                        FrameStatus::Requested
                    } else {
                        FrameStatus::Idle
                    };
                    assert_eq!(status, expected);
                    assert_eq!(request.state.load(Ordering::Acquire), PENDING);
                    assert!(*wake.pending.lock());
                    assert!(wake.wait(&AtomicBool::new(false), None));
                    assert_eq!(request.poll(|| true), FrameStatus::Requested);
                    assert_eq!(request.poll(|| true), FrameStatus::Idle);
                    assert!(!*wake.pending.lock());
                }
            }
        }
    }

    #[test]
    fn request_during_hidden_sample_gets_one_followup_pass() {
        let wake = Arc::new(FrameWake::default());
        let request = FrameRequest::new(wake.clone());
        let status = request.poll(|| {
            request.request();
            false
        });
        assert_eq!(status, FrameStatus::Hidden);
        assert!(*wake.pending.lock());
        assert!(wake.wait(&AtomicBool::new(false), None));
        assert_eq!(request.poll(|| false), FrameStatus::Hidden);
        request.request();
        assert!(!*wake.pending.lock());
    }

    #[test]
    fn requests_coalesce_without_invalidating_other_windows() {
        let wake = Arc::new(FrameWake::default());
        let first = FrameRequest::new(wake.clone());
        let second = FrameRequest::new(wake.clone());
        first.request();
        first.request();
        assert!(wake.wait(&AtomicBool::new(false), None));
        assert_eq!(first.poll(|| true), FrameStatus::Requested);
        assert_eq!(first.poll(|| true), FrameStatus::Idle);
        assert_eq!(second.poll(|| true), FrameStatus::Idle);
        assert!(!*wake.pending.lock());
    }

    #[test]
    fn invalid_handle_is_not_a_visibility_transition() {
        let request = FrameRequest::new(Arc::new(FrameWake::default()));
        request.start();
        assert_eq!(
            super::take_request(super::HWND::default(), &request),
            FrameStatus::Invalid
        );
    }

    #[test]
    fn stop_wakes_a_sleeping_worker() {
        let wake = Arc::new(FrameWake::default());
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let worker = {
            let wake = wake.clone();
            let stop = stop.clone();
            thread::spawn(move || {
                tx.send(wake.wait(&stop, None)).unwrap();
            })
        };
        assert!(matches!(
            rx.recv_timeout(Duration::from_millis(20)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        stop.store(true, Ordering::Release);
        wake.request();
        assert!(!rx.recv_timeout(Duration::from_secs(2)).unwrap());
        worker.join().unwrap();
    }

    #[test]
    fn replacement_worker_cannot_consume_the_old_workers_stop() {
        let wake = Arc::new(FrameWake::default());
        let old_stop = Arc::new(AtomicBool::new(false));
        let new_stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let workers = [(true, old_stop.clone()), (false, new_stop)].map(|(old, stop)| {
            let wake = wake.clone();
            let tx = tx.clone();
            thread::spawn(move || {
                tx.send((old, wake.wait(&stop, None))).unwrap();
            })
        });
        old_stop.store(true, Ordering::Release);
        wake.request();
        let mut results = [
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        ];
        results.sort_by_key(|(old, _)| *old);
        assert_eq!(results, [(false, true), (true, false)]);
        for worker in workers {
            worker.join().unwrap();
        }
    }
}
