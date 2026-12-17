//! The window side of `gpui_renderer_d3d11::fast::device_recovery`: a resize that failed without losing
//! the device asks for a frame to retry it, and a window whose renderer failed to rebuild on
//! recovered devices waits for the session's device monitor to recreate them again.

use gpui::{DevicePixels, Size};

use crate::WindowsWindowInner;
use crate::graphics::GraphicsSession;

/// Restore and maximize reach here even when the drawable size is unchanged.
/// Resume suspended frames. The removal notification or one-second fallback
/// wakes the worker for device loss even when a frame is already pending.
pub(crate) fn resize(window: &WindowsWindowInner, size: Size<DevicePixels>) {
    window.state.renderer.borrow_mut().resize(size);
    window.state.fast_frame_request.resume();
}

/// Forwarded to by `WindowsWindowInner::draw_window`: retries a resize that failed. Retrying
/// does not request another frame, which would spin on a size that cannot be allocated yet.
pub(crate) fn retry_resize(window: &WindowsWindowInner) {
    gpui_renderer_d3d11::fast::device_recovery::retry_resize(
        &mut window.state.renderer.borrow_mut(),
    );
}

/// Forwarded to by `WindowsWindowInner::handle_device_lost`: rebuilds the renderer on the
/// session's new devices, and returns whether it can draw again.
pub(crate) fn recover(window: &WindowsWindowInner, graphics: &GraphicsSession) -> bool {
    let recovered = gpui_renderer_d3d11::fast::device_recovery::recover(
        graphics,
        &mut window.state.renderer.borrow_mut(),
    );
    if !recovered {
        window.state.fast_frame_request.retry_device_recovery();
    }
    recovered
}

pub(crate) use gpui_renderer_d3d11::fast::device_recovery::recovery_failed;
