//! Squirrel.Mac's part of updateService.darwin.ts: the read-only check before a check, the verification of a
//! downloaded zip and its bundle, and ShipIt, the helper that swaps the bundle after the app quit.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, bail};
use sha2::{Digest, Sha256};

use crate::nls::localize_args;

/// The app bundle the running executable sits in (`<bundle>.app/Contents/MacOS/<executable>`); none when it runs
/// out of a build folder.
#[cfg(target_os = "macos")]
pub fn running_bundle() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    let bundle = executable.parent()?.parent()?.parent()?;
    (bundle.extension()? == "app" && executable.parent()?.ends_with("Contents/MacOS")).then(|| bundle.to_path_buf())
}

/// The Linux and Windows archive's folder (port/tools/linux/package-linux): the executable beside `resources/app`.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub fn running_bundle() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.to_path_buf();
    folder.join("resources/app").is_dir().then_some(folder)
}

/// Squirrel.Mac's `<bundle id>.ShipIt` cache folder: the download (`update`, removed at startup) and the helper's log.
pub fn shipit_dir() -> PathBuf {
    let id = crate::product::get("darwinBundleIdentifier").as_str().expect("product.json has darwinBundleIdentifier");
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(format!("Library/Caches/{id}.ShipIt"))
}

/// SQRLUpdater's check before it looks for updates: a bundle that cannot be replaced (a mounted disk image, App
/// Translocation's read-only mount, a folder without write access) is never updated. Its message, as Electron
/// joins the error's description and recovery suggestion.
#[cfg(all(unix, any(target_os = "macos", test)))]
pub fn check_writable(bundle: &Path) -> anyhow::Result<()> {
    let writable = |path: &Path| {
        let path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).expect("a path without NUL");
        // SAFETY: `path` is a NUL-terminated C string alive for the call.
        unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
    };
    let translocated = bundle.components().any(|part| part.as_os_str() == "AppTranslocation");
    if translocated || !writable(bundle) || !bundle.parent().is_some_and(writable) {
        bail!(localize_args(
            "rscode/update#readOnlyVolume",
            "Cannot update while running on a read-only volume. The application is on a read-only volume. Please move the application and try again. If you're on macOS Sierra or later, you'll need to move the application out of the Downloads directory. See {0} for more information.",
            &["https://github.com/Squirrel/Squirrel.Mac/issues/182"],
        ));
    }
    Ok(())
}

/// Checks the zip against the feed's hash, extracts it into `staging` and verifies the bundle in it against the
/// installed one; answers the extracted bundle.
pub fn verify_download(zip: &Path, sha256hash: &str, staging: &Path, installed: &Path) -> anyhow::Result<PathBuf> {
    check_sha256(zip, sha256hash)?;
    let extracted = staging.join("extracted");
    let _ = std::fs::remove_dir_all(&extracted);
    run(Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(zip).arg(&extracted)).with_context(|| localize_args("rscode/update#extractFailed", "Could not extract the update", &[]))?;
    let mut entries = std::fs::read_dir(&extracted)?.collect::<Result<Vec<_>, _>>()?;
    let app = match entries.pop() {
        Some(entry) if entries.is_empty() && entry.path().extension().is_some_and(|extension| extension == "app") && entry.file_type()?.is_dir() => entry.path(),
        _ => bail!(localize_args("rscode/update#zipNotOneApp", "The update zip does not hold exactly one app bundle", &[])),
    };
    verify_signature(&app, installed)?;
    Ok(app)
}

/// The download against the feed's hash (crypto.ts `checksum`).
pub fn check_sha256(path: &Path, sha256hash: &str) -> anyhow::Result<()> {
    let actual = sha256_file(path)?;
    if actual != sha256hash {
        bail!(localize_args("rscode/update#hashMismatch", "The update's SHA-256 {0} is not the feed's {1}", &[&actual, sha256hash]));
    }
    Ok(())
}

fn sha256_file(path: &Path) -> anyhow::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// SQRLCodeSignature: the candidate must satisfy the installed bundle's designated requirement (Squirrel.Mac's
/// check, which pins an Apple-issued certificate, the Team ID and the bundle id) and carry the same bundle id and
/// Team ID. An installed bundle without a Team ID (ad-hoc signed) cannot vouch for any update.
pub fn verify_signature(candidate: &Path, installed: &Path) -> anyhow::Result<()> {
    let (identifier, team) = signing_identity(installed)?;
    let Some(team) = team else {
        bail!(localize_args("rscode/update#installedNotSigned", "{0} is not signed with a Developer ID, so an update cannot be verified", &[&installed.to_string_lossy()]));
    };
    let (candidate_identifier, candidate_team) = signing_identity(candidate)?;
    let (identifier, requirement) = accepted_identity(&identifier, &designated_requirement(installed)?, &candidate_identifier);
    run(Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict", "-R"]).arg(format!("={requirement}")).arg(candidate))
        .with_context(|| localize_args("rscode/update#signatureInvalid", "The update's code signature is not valid or does not satisfy {0}", &[&requirement]))?;
    if candidate_identifier != identifier || candidate_team.as_deref() != Some(team.as_str()) {
        bail!(localize_args("rscode/update#signedByAnother", "The update is signed as {0} ({1}), not as {2} ({3})", &[&candidate_identifier, candidate_team.as_deref().unwrap_or(&localize_args("rscode/update#noTeamId", "no Team ID", &[])), &identifier, &team]));
    }
    Ok(())
}

/// The bundle id the port shipped as VSRustium, and the one it ships as since it was renamed RSCode.
const RENAMED_BUNDLE_ID: (&str, &str) = ("com.rokartur.vsrustium", "com.rokartur.rscode");

/// The bundle id and designated requirement a candidate must carry: the installed bundle's, except that a
/// VSRustium install accepts its RSCode successor, still pinned to the same certificate and Team ID.
fn accepted_identity(identifier: &str, requirement: &str, candidate_identifier: &str) -> (String, String) {
    let (old, new) = RENAMED_BUNDLE_ID;
    if identifier != old || candidate_identifier != new {
        return (identifier.to_owned(), requirement.to_owned());
    }
    (new.to_owned(), requirement.replace(&format!("identifier \"{old}\""), &format!("identifier \"{new}\"")))
}

/// `Identifier` and `TeamIdentifier` of `codesign -dv` (none for "not set").
fn signing_identity(bundle: &Path) -> anyhow::Result<(String, Option<String>)> {
    let details = run(Command::new("/usr/bin/codesign").args(["-dv", "--verbose=2"]).arg(bundle)).with_context(|| localize_args("rscode/update#notSigned", "{0} is not signed", &[&bundle.to_string_lossy()]))?;
    let field = |name: &str| details.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix('=')).map(str::to_owned);
    let identifier = field("Identifier").with_context(|| localize_args("rscode/update#noIdentifier", "codesign printed no Identifier", &[]))?;
    Ok((identifier, field("TeamIdentifier").filter(|team| team != "not set")))
}

fn designated_requirement(bundle: &Path) -> anyhow::Result<String> {
    let output = run(Command::new("/usr/bin/codesign").args(["-d", "-r-"]).arg(bundle))?;
    // An implicit requirement prints as "# designated => ...".
    output.lines().find_map(|line| line.trim_start_matches("# ").strip_prefix("designated => ")).map(str::to_owned).with_context(|| localize_args("rscode/update#noRequirement", "codesign printed no designated requirement", &[]))
}

/// The helper's first argument: `rscode --apply-update <pid> <staged .app> <installed .app> [--relaunch <args>...]`.
pub const APPLY_UPDATE: &str = "--apply-update";

/// Starts the helper (ShipIt) from this executable, in its own process group so it outlives the app, logging to
/// `ShipIt_stderr.log`. With `relaunch` it starts the app again with this process's arguments.
#[cfg(unix)]
pub fn spawn_helper(staged: &Path, installed: &Path, relaunch: bool) -> anyhow::Result<()> {
    use std::os::unix::process::CommandExt;
    let log = std::fs::OpenOptions::new().create(true).append(true).open(shipit_dir().join("ShipIt_stderr.log"))?;
    let mut command = Command::new(std::env::current_exe()?);
    command.arg(APPLY_UPDATE).arg(std::process::id().to_string()).arg(staged).arg(installed);
    if relaunch {
        command.arg("--relaunch").args(std::env::args_os().skip(1));
    }
    command.stdin(std::process::Stdio::null()).stdout(log.try_clone()?).stderr(log).process_group(0).spawn()?;
    Ok(())
}

/// The helper: waits for the app to exit, verifies the staged bundle against the installed one, swaps them
/// (`replace`), relaunches, then deletes the old copy. A failed swap leaves the installed app as it was. On Windows it
/// installs a portable update's staged parts (`apply_portable_update`).
pub fn apply_update(args: &[String]) -> anyhow::Result<()> {
    if cfg!(windows) {
        return apply_portable_update(args);
    }
    let [pid, staged, installed, rest @ ..] = args else { bail!("usage: {APPLY_UPDATE} <pid> <staged .app> <installed .app> [--relaunch <args>...]") };
    let (staged, installed) = (Path::new(staged), Path::new(installed));
    let relaunch = rest.first().is_some_and(|arg| arg == "--relaunch").then(|| &rest[1..]);
    let log = |message: String| eprintln!("{} [ShipIt] {message}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"));
    wait_for_exit(pid.parse()?)?;
    let aside = installed.with_file_name(format!(".{}.old", installed.file_name().context("an app path")?.to_string_lossy()));
    let swapped = verify_signature(staged, installed).and_then(|()| replace(staged, installed, &aside));
    match &swapped {
        Ok(()) => log(format!("installed {} at {}", staged.display(), installed.display())),
        Err(error) => log(format!("update not installed: {error:#}")),
    }
    if let Some(args) = relaunch {
        let executable = bundle_executable(installed)?;
        #[cfg(target_os = "macos")]
        run(&mut relaunch_command(installed, args, Path::new("."))).with_context(|| format!("relaunching {}", installed.display()))?;
        #[cfg(not(target_os = "macos"))]
        Command::new(&executable).args(args).spawn().with_context(|| format!("relaunching {}", executable.display()))?;
        log(format!("relaunched {}", executable.display()));
    }
    if swapped.is_ok() {
        std::fs::remove_dir_all(&aside)?;
    }
    swapped
}

#[cfg(target_os = "macos")]
pub const RELAUNCH_CWD: &str = "RSCODE_UPDATE_CWD";

/// Let LaunchServices start the installed bundle so terminal children do not inherit the old
/// application's identity from the update helper (rscode#1478).
#[cfg(target_os = "macos")]
fn relaunch_command(installed: &Path, args: &[String], cwd: &Path) -> Command {
    let mut command = Command::new("/usr/bin/open");
    command.args(["-n", "-a"]).arg(installed).arg("--args").args(args);
    // Relative data and extension flags use the process directory, which can differ from VSCODE_CWD.
    // macOS volume paths follow a rename without following a replacement at the old path.
    use std::os::unix::fs::MetadataExt;
    command.current_dir("/").env_remove(RELAUNCH_CWD);
    if let Ok(meta) = cwd.metadata() {
        let reference = PathBuf::from(format!("/.vol/{}/{}", meta.dev(), meta.ino()));
        if reference.is_dir() {
            command.env(RELAUNCH_CWD, reference);
        } else if let Ok(path) = cwd.canonicalize() {
            command.env(RELAUNCH_CWD, path);
        }
    }
    command
}

/// updateService.win32.ts `doQuitAndInstall` without background updates: Restart to Update runs the downloaded user
/// setup, detached, whose `runcode` task starts the app again once installed; a plain quit installs nothing.
#[cfg(windows)]
pub fn spawn_helper(setup: &Path, _installed: &Path, relaunch: bool) -> anyhow::Result<()> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
    if !relaunch {
        return Ok(());
    }
    Command::new(setup)
        .args(["/silent", "/log", "/mergetasks=runcode,!desktopicon"])
        .env("__COMPAT_LAYER", "RunAsInvoker")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .with_context(|| format!("running {}", setup.display()))?;
    Ok(())
}

#[cfg(windows)]
fn wait_for_exit(pid: u32) -> anyhow::Result<()> {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    // SAFETY: OpenProcess takes no pointers; a null handle means the process is gone (or not ours to wait on).
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        return Ok(());
    }
    // SAFETY: `handle` is the process handle OpenProcess returned, closed once after the wait.
    let waited = unsafe { WaitForSingleObject(handle, 5 * 60 * 1000) };
    // SAFETY: as above.
    unsafe { CloseHandle(handle) };
    if waited != WAIT_OBJECT_0 {
        bail!("process {pid} did not exit in 5 minutes");
    }
    Ok(())
}

/// Fork: the parts of a Windows portable update, as `update.rs` stages them in `<install>\update.staging`: `core`
/// (the executable and `resources\app\product.json`) and, when its content changed, `app` (everything else: bun.exe,
/// `bin`, `resources`).
pub const PORTABLE_STAGING: &str = "update.staging";
/// What a portable update replaced, kept until the update is in and removed at the next start.
pub const PORTABLE_OLD: &str = "update.old";

/// Fork: starts the portable update's helper, the staged new executable (the installed one is about to be replaced),
/// detached so that it outlives the app: `<staged rscode.exe> --apply-update <pid> <staging> <install> --relaunch
/// <args>...`. Only Restart to Update installs; a plain quit leaves the staged update, removed at the next start.
#[cfg(windows)]
pub fn spawn_portable_helper(staging: &Path, installed: &Path, relaunch: bool) -> anyhow::Result<()> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::{CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
    if !relaunch {
        return Ok(());
    }
    let executable = std::env::current_exe()?;
    let helper = staging.join("core").join(executable.file_name().context("the executable's name")?);
    let spawn = |flags: u32| {
        Command::new(&helper)
            .arg(APPLY_UPDATE)
            .arg(std::process::id().to_string())
            .arg(staging)
            .arg(installed)
            .arg("--relaunch")
            .args(std::env::args_os().skip(1))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(flags)
            .spawn()
    };
    // Out of the app's job, if it runs in one that allows it, so that closing the app does not end the helper.
    let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    spawn(flags | CREATE_BREAKAWAY_FROM_JOB).or_else(|_| spawn(flags)).with_context(|| format!("running {}", helper.display()))?;
    Ok(())
}

/// Fork: the Windows portable helper: waits for the app to exit, swaps the staged parts in (`swap_portable_parts`),
/// relaunches the app (the new one, or the old one after a failed swap), then removes what it replaced. It logs to
/// `<install>\data\update.log`.
pub fn apply_portable_update(args: &[String]) -> anyhow::Result<()> {
    let [pid, staging, installed, rest @ ..] = args else { bail!("usage: {APPLY_UPDATE} <pid> <staging> <install> [--relaunch <args>...]") };
    let (staging, installed) = (Path::new(staging), Path::new(installed));
    let relaunch = rest.first().is_some_and(|arg| arg == "--relaunch").then(|| &rest[1..]);
    let log = |message: String| {
        let line = format!("{} [update] {message}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"));
        let file = std::fs::OpenOptions::new().create(true).append(true).open(installed.join("data").join("update.log"));
        if let Ok(mut file) = file {
            let _ = std::io::Write::write_all(&mut file, line.as_bytes());
        }
    };
    wait_for_exit(pid.parse()?)?;
    let old = installed.join(PORTABLE_OLD);
    let swapped = swap_portable_parts(staging, installed, &old, retry_while_in_use);
    match &swapped {
        Ok(()) => log(format!("installed the update staged in {} at {}", staging.display(), installed.display())),
        Err(error) => log(format!("update not installed: {error:#}")),
    }
    if let Some(args) = relaunch {
        let executable = installed.join(std::env::current_exe()?.file_name().context("the executable's name")?);
        match Command::new(&executable).args(args).spawn() {
            Ok(_) => log(format!("relaunched {}", executable.display())),
            Err(error) => log(format!("could not relaunch {}: {error}", executable.display())),
        }
    }
    if swapped.is_ok() {
        let _ = std::fs::remove_dir_all(&old);
    }
    swapped
}

/// Fork: extracts `zip` into a new `folder` with Windows' own bsdtar (System32\tar.exe reads zip archives; a GNU tar
/// first on the PATH, Git's, does not).
pub fn extract_zip(zip: &Path, folder: &Path) -> anyhow::Result<()> {
    let _ = std::fs::remove_dir_all(folder);
    std::fs::create_dir_all(folder)?;
    let tar = match std::env::var_os("SystemRoot") {
        Some(root) if cfg!(windows) => PathBuf::from(root).join("System32").join("tar.exe"),
        _ => PathBuf::from("tar"),
    };
    let mut command = Command::new(tar);
    command.arg("-xf").arg(zip).arg("-C").arg(folder);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    run(&mut command).with_context(|| format!("Could not extract {}", zip.display()))?;
    Ok(())
}

/// Fork: a staged portable update holds the core part's executable and product.json, that product.json is the
/// feed's build (its `commit`), and a staged app part holds the app files.
pub fn check_portable_staging(staging: &Path, commit: &str) -> anyhow::Result<()> {
    let executable = std::env::current_exe()?;
    let name = executable.file_name().context("the executable's name")?;
    let core = staging.join("core");
    if !core.join(name).is_file() {
        bail!("The update's core part has no {}", name.to_string_lossy());
    }
    let product: serde_json::Value = serde_json::from_slice(&std::fs::read(core.join("resources/app/product.json")).context("The update's core part has no product.json")?)?;
    if product["commit"].as_str() != Some(commit) {
        bail!("The update's core part is not build {commit}");
    }
    let app = staging.join("app");
    if app.exists() && !app.join("resources/app/package.json").is_file() {
        bail!("The update's app part has no resources\\app");
    }
    Ok(())
}

/// Retries `operation` while another process still holds the file (a host or a tool the app started, which can
/// outlive it by a moment): for up to 30 s.
fn retry_while_in_use(operation: &mut dyn FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match operation() {
            // ERROR_ACCESS_DENIED and ERROR_SHARING_VIOLATION.
            Err(error) if matches!(error.raw_os_error(), Some(5 | 32)) && tries < 60 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            result => return result,
        }
    }
}

/// Fork: puts the staged parts of a portable update into `installed`. The `app` part's top-level entries replace the
/// installed ones (renamed, the staging is on the install's volume), then the `core` part's files are copied over
/// theirs (the helper runs from the staged executable). Whatever is replaced moves to `old`; on any failure all of it
/// moves back, so a failed update leaves the install as it was. `data` and what no part names stay.
pub fn swap_portable_parts(staging: &Path, installed: &Path, old: &Path, retry: fn(&mut dyn FnMut() -> std::io::Result<()>) -> std::io::Result<()>) -> anyhow::Result<()> {
    let _ = std::fs::remove_dir_all(old);
    std::fs::create_dir_all(old)?;
    // Each path put in, relative to the install, and whether it replaced one (moved to `old`).
    let mut done: Vec<(PathBuf, bool)> = Vec::new();
    let mut swap = || -> anyhow::Result<()> {
        let app = staging.join("app");
        if app.is_dir() {
            for entry in std::fs::read_dir(&app)? {
                let name = PathBuf::from(entry?.file_name());
                if name.as_os_str() == "data" {
                    continue;
                }
                let replaced = put_aside(installed, old, &name, retry)?;
                done.push((name.clone(), replaced));
                retry(&mut || std::fs::rename(app.join(&name), installed.join(&name))).with_context(|| format!("Could not move {} in", name.display()))?;
            }
        }
        let core = staging.join("core");
        for file in files_under(&core)? {
            let replaced = put_aside(installed, old, &file, retry)?;
            done.push((file.clone(), replaced));
            let target = installed.join(&file);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(core.join(&file), &target).with_context(|| format!("Could not copy {} in", file.display()))?;
        }
        Ok(())
    };
    let Err(error) = swap() else { return Ok(()) };
    for (path, replaced) in done.iter().rev() {
        let target = installed.join(path);
        let _ = if target.is_dir() { std::fs::remove_dir_all(&target) } else { std::fs::remove_file(&target) };
        if *replaced {
            retry(&mut || std::fs::rename(old.join(path), &target)).with_context(|| format!("Could not move the update in ({error:#}), nor {} back", path.display()))?;
        }
    }
    Err(error).context("Could not move the update in; the installed app was put back")
}

/// Moves `installed\path` to `old\path` when it exists; answers whether it did.
fn put_aside(installed: &Path, old: &Path, path: &Path, retry: fn(&mut dyn FnMut() -> std::io::Result<()>) -> std::io::Result<()>) -> anyhow::Result<bool> {
    let (current, aside) = (installed.join(path), old.join(path));
    if std::fs::symlink_metadata(&current).is_err() {
        return Ok(false);
    }
    if let Some(parent) = aside.parent() {
        std::fs::create_dir_all(parent)?;
    }
    retry(&mut || std::fs::rename(&current, &aside)).with_context(|| format!("Could not move {} aside", current.display()))?;
    Ok(true)
}

/// The files under `root`, relative to it, sorted.
fn files_under(root: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(root.join(&folder))? {
            let entry = entry?;
            let path = folder.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(unix)]
fn wait_for_exit(pid: libc::pid_t) -> anyhow::Result<()> {
    for _ in 0..3000 {
        // SAFETY: signal 0 only asks whether the process exists; no pointers pass.
        if unsafe { libc::kill(pid, 0) } != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    bail!("process {pid} did not exit in 5 minutes")
}

/// The bundle's `CFBundleExecutable`: an update may rename it (vsrustium to rscode).
fn bundle_executable(bundle: &Path) -> anyhow::Result<PathBuf> {
    let name = run(Command::new("/usr/bin/plutil").args(["-extract", "CFBundleExecutable", "raw", "-o", "-"]).arg(bundle.join("Contents/Info.plist")))?;
    Ok(bundle.join("Contents/MacOS").join(name.trim()))
}

/// Moves `installed` to `aside`, then `new` to `installed` (a copy with ditto across volumes); any failure after the
/// first move puts the installed app back, so a failed update never leaves a broken install.
pub fn replace(new: &Path, installed: &Path, aside: &Path) -> anyhow::Result<()> {
    let _ = std::fs::remove_dir_all(aside);
    std::fs::rename(installed, aside).with_context(|| format!("Could not move {} aside", installed.display()))?;
    let moved = match std::fs::rename(new, installed) {
        Err(error) if error.raw_os_error() == Some(libc::EXDEV) => run(Command::new("/usr/bin/ditto").arg(new).arg(installed)).map(drop),
        moved => moved.map_err(anyhow::Error::from),
    };
    let Err(error) = moved else { return Ok(()) };
    let _ = std::fs::remove_dir_all(installed);
    std::fs::rename(aside, installed).with_context(|| format!("Could not move the update in ({error:#}), nor {} back", aside.display()))?;
    Err(error).context("Could not move the update in; the installed app was put back")
}

/// Runs the command; its stdout and stderr together on success (codesign prints its details to stderr), an error
/// with stderr otherwise.
fn run(command: &mut Command) -> anyhow::Result<String> {
    let output = command.output()?;
    if !output.status.success() {
        bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
}

#[cfg(test)]
mod tests;
