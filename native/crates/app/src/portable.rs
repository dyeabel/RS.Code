//! bootstrap-node.ts `configurePortable`: a `data` folder beside the packaged app on Windows and Linux makes it
//! portable. The user data, the extensions and argv.json then live in that folder (userDataPath.ts,
//! environmentService.ts `extensionsPath` and `argvResource`), and its `tmp` folder, if there is one, is the temp
//! folder.

use std::path::{Path, PathBuf};

/// `VSCODE_PORTABLE`, which marks a portable run for the processes the app starts, the extension host included.
pub const ENV: &str = "VSCODE_PORTABLE";

/// `configurePortable` for an app whose files are at `bundled` (`<root>/resources/app`): `VSCODE_PORTABLE` when it is
/// set, else `<root>/data` when that folder exists. A checkout run (no `bundled`) is never portable, as a
/// `VSCODE_DEV` run reads `data` from the sources, which hold none. Sets `VSCODE_PORTABLE` and, with a `tmp` folder,
/// `TMP`, `TEMP` and `TMPDIR`.
pub fn configure(bundled: Option<&Path>) -> Option<PathBuf> {
    let data = match std::env::var_os(ENV) {
        Some(path) => PathBuf::from(path),
        None => bundled?.parent()?.parent()?.join("data"),
    };
    if !data.is_dir() {
        return None;
    }
    let temp = data.join("tmp");
    // SAFETY: main calls this first thing, before it starts any other thread.
    unsafe {
        std::env::set_var(ENV, &data);
        if temp.is_dir() {
            let key = if cfg!(windows) { ["TMP", "TEMP"].as_slice() } else { ["TMPDIR"].as_slice() };
            for key in key {
                std::env::set_var(key, &temp);
            }
        }
    }
    Some(data)
}

/// The portable data folder of this run, once `configure` found one.
pub fn data() -> Option<PathBuf> {
    std::env::var_os(ENV).map(PathBuf::from).filter(|path| path.is_dir())
}

/// userDataPath.ts: `<portable>/user-data`.
pub fn user_data(data: &Path) -> PathBuf {
    data.join("user-data")
}

/// environmentService.ts `extensionsPath`: `<portable>/extensions` in a portable run, else the user data folder's.
pub fn extensions_folder(user_data: &Path) -> PathBuf {
    data().map_or_else(|| user_data.join("extensions"), |data| data.join("extensions"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_data_folder_beside_the_app_makes_it_portable() {
        let root = std::env::temp_dir().join(format!("rscode-portable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = root.join("resources/app");
        std::fs::create_dir_all(&app).unwrap();
        // SAFETY: the only test that sets or reads VSCODE_PORTABLE.
        unsafe { std::env::remove_var(ENV) };
        assert_eq!(configure(Some(&app)), None, "no data folder");
        assert_eq!(configure(None), None, "a checkout run");

        std::fs::create_dir_all(root.join("data")).unwrap();
        let data = configure(Some(&app)).expect("portable");
        assert_eq!(data, root.join("data"));
        assert_eq!(super::data(), Some(root.join("data")));
        assert_eq!(user_data(&data), root.join("data/user-data"));
        assert_eq!(extensions_folder(&user_data(&data)), root.join("data/extensions"));
        // SAFETY: as above.
        unsafe { std::env::remove_var(ENV) };
        assert_eq!(extensions_folder(Path::new("/u")), Path::new("/u/extensions"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
