//! workbench/contrib/relauncher: `SettingsChangeRelauncher` asks to restart when a setting that applies only at
//! startup changes, and `hostService.restart` relaunches the app with its arguments.

use gpui::{Context, PromptLevel, Window};
use serde_json::Value;

use super::Workbench;
use super::explorer_actions::confirm;

/// The settings `SettingsChangeRelauncher.update` observes on macOS; the chat and agent host ones are left out with
/// AI (port/notes.md). `window.titleBarStyle` counts only for `native` and `custom`.
const RELAUNCH_SETTINGS: [&str; 9] = [
    "window.titleBarStyle",
    "window.nativeTabs",
    "window.nativeFullScreen",
    "window.clickThroughInactive",
    "security.workspace.trust.enabled",
    "security.restrictUNCAccess",
    "accessibility.verbosity.debug",
    "workbench.enableExperiments",
    "telemetry.feedback.enabled",
];
/// Observed while the product's quality is not `stable`.
const PPE_SETTING: &str = "_extensionsGallery.enablePPE";

/// `ChangeObserver` per setting: the last value seen, `None` before the first.
#[derive(Default)]
pub struct Relauncher {
    seen: Vec<Option<Value>>,
}

impl Relauncher {
    /// `ChangeObserver.handleChange` over every observed value: true when one changed after the first look.
    pub fn handle_change(&mut self, values: Vec<Value>) -> bool {
        if self.seen.is_empty() {
            self.seen = vec![None; values.len()];
        }
        let mut changed = false;
        for (seen, value) in self.seen.iter_mut().zip(values) {
            changed |= seen.as_ref().is_some_and(|seen| *seen != value);
            *seen = Some(value);
        }
        changed
    }
}

impl Workbench {
    /// `update(false)` after a change of the defaults (`ConfigurationTarget.DEFAULT`): the observers take the new
    /// values without asking.
    pub(super) fn observe_relaunch_settings(&mut self) {
        let values = observed_values(|key| self.setting(key));
        self.relauncher.handle_change(values);
    }

    /// Runs on every render, so every settings write path reaches it, as `onDidChangeConfiguration` does upstream.
    pub(super) fn check_relaunch_settings(&mut self, window: &Window, cx: &mut Context<Self>) {
        let values = observed_values(|key| self.setting(key));
        if !self.relauncher.handle_change(values) || !window.is_window_active() {
            return;
        }
        let name = crate::product::name_long();
        let message = crate::nls::localize_key(Some("vs/workbench/contrib/relauncher/browser/relauncher.contribution#relaunchSettingMessage"), "A setting has changed that requires a restart to take effect.").into_owned();
        let detail = crate::nls::localize_args("vs/workbench/contrib/relauncher/browser/relauncher.contribution#relaunchSettingDetail", "Press the restart button to restart {0} and enable the setting.", &[name]);
        cx.spawn_in(window, async move |workbench, cx| {
            if confirm(&workbench, cx, PromptLevel::Info, message, Some(detail), &crate::nls::localize_key(Some("vs/workbench/contrib/relauncher/browser/relauncher.contribution#restart"), "&&Restart")).await {
                let _ = cx.update(|_, cx| relaunch(cx));
            }
        })
        .detach();
    }
}

/// The values `check_relaunch_settings` compares, in RELAUNCH_SETTINGS order, then `window.controlsStyle` off macOS
/// (relauncher.contribution.ts `!isMacintosh`), then the PPE gallery setting.
fn observed_values(setting: impl Fn(&str) -> Value) -> Vec<Value> {
    let mut values: Vec<Value> = RELAUNCH_SETTINGS
        .iter()
        .map(|key| match (*key, setting(key)) {
            ("window.titleBarStyle", style) if style != "native" && style != "custom" => Value::Null,
            (_, value) => value,
        })
        .collect();
    if !cfg!(target_os = "macos") {
        values.push(setting("window.controlsStyle"));
    }
    if !crate::product::is_stable() {
        values.push(setting(PPE_SETTING));
    }
    values
}

/// The variable that names the process a relaunched instance waits for before it claims the single instance.
const WAIT_FOR_PID: &str = "RSCODE_RELAUNCH_WAIT_PID";

/// `INativeHostService.relaunch`: the same executable, arguments and working folder start again once this process
/// has exited, then this process quits. Started any earlier, the new instance would find this one still listening
/// (launch.rs), hand it its arguments and exit, and nothing would come back.
pub fn relaunch(cx: &mut gpui::App) {
    match spawn_after_exit() {
        Ok(()) => cx.quit(),
        Err(error) => eprintln!("relaunching: {error}"),
    }
}

// Not gpui's `App::restart`: it relaunches with `open`, which loses the working folder of an unbundled binary.
#[cfg(unix)]
fn spawn_after_exit() -> std::io::Result<()> {
    use std::os::unix::process::CommandExt as _;
    let script = r#"while kill -0 "$0" 2>/dev/null; do sleep 0.1; done; cd "$1"; shift; exec "$@""#;
    let exe = std::env::current_exe()?;
    let cwd = std::env::current_dir()?;
    std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .arg(std::process::id().to_string())
        .arg(cwd)
        .arg(exe)
        .args(std::env::args_os().skip(1))
        .process_group(0)
        .spawn()
        .map(drop)
}

/// The new instance starts now and waits for this one (`wait_for_relaunching_instance`).
#[cfg(windows)]
fn spawn_after_exit() -> std::io::Result<()> {
    std::process::Command::new(std::env::current_exe()?)
        .args(std::env::args_os().skip(1))
        .env(WAIT_FOR_PID, std::process::id().to_string())
        .spawn()
        .map(drop)
}

/// Run first in a relaunched instance: waits, up to a minute, for the instance that relaunched it to exit.
#[cfg(windows)]
pub fn wait_for_relaunching_instance() {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    let Some(pid) = std::env::var(WAIT_FOR_PID).ok().and_then(|pid| pid.parse::<u32>().ok()) else { return };
    // SAFETY: main calls this first, before it starts any other thread.
    unsafe { std::env::remove_var(WAIT_FOR_PID) };
    // SAFETY: OpenProcess takes plain values; a null handle (the process already exited) is not waited on, and the
    // handle it returns is closed once.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !process.is_null() {
            WaitForSingleObject(process, 60_000);
            CloseHandle(process);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Relauncher;
    use serde_json::json;

    #[test]
    fn only_a_change_after_the_first_look_asks() {
        let mut relauncher = Relauncher::default();
        assert!(!relauncher.handle_change(vec![json!(false), json!("custom")]));
        assert!(!relauncher.handle_change(vec![json!(false), json!("custom")]));
        assert!(relauncher.handle_change(vec![json!(true), json!("custom")]));
        assert!(!relauncher.handle_change(vec![json!(true), json!("custom")]));
    }

    #[test]
    fn window_controls_style_is_observed_off_macos() {
        let values = super::observed_values(|key| json!(key == "window.controlsStyle"));
        assert_eq!(values.contains(&json!(true)), !cfg!(target_os = "macos"));
    }

    #[test]
    fn a_stable_build_does_not_observe_the_ppe_gallery() {
        for (quality, observed) in [(Some("stable"), false), (Some("insider"), true), (None, true)] {
            let _quality = crate::product::test_quality::set(quality);
            let values = super::observed_values(|key| json!(key == super::PPE_SETTING));
            assert_eq!(values.contains(&json!(true)), observed, "{quality:?}");
        }
    }
}
