//! What differs between Windows, Linux and macOS, in one place: program names, the settings folder, the label of
//! this platform in release file names.

use std::ffi::OsString;
use std::path::PathBuf;

/// The user's override `SWAPCRAFT_<name>`, or `VOIDFLARE_<name>` as it was called before the rename.
pub fn env_var(name: &str) -> Option<OsString> {
    std::env::var_os(format!("SWAPCRAFT_{name}")).or_else(|| std::env::var_os(format!("VOIDFLARE_{name}")))
}

/// `.exe` on Windows, nothing on Linux.
pub const EXE_SUFFIX: &str = std::env::consts::EXE_SUFFIX;

/// A program's file name on this platform: `exe("wordcraft-cli")` is `wordcraft-cli.exe` on Windows and
/// `wordcraft-cli` on Linux.
pub fn exe(stem: &str) -> String {
    format!("{stem}{EXE_SUFFIX}")
}

/// The label of this platform in the names of release files: `windows` (kept as it was before Linux, so hubs
/// up to 0.5 still find their files) or `linux-x86_64`.
pub const RELEASE_TAG: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "macos-universal"
} else {
    "linux-x86_64"
};

/// The label in the names of the app and engine packs: `windows-x64` or `linux-x86_64`.
pub const PACK_TAG: &str = if cfg!(windows) {
    "windows-x64"
} else if cfg!(target_os = "macos") {
    "macos-universal"
} else {
    "linux-x86_64"
};

/// Where SwapCraft keeps its settings (language, recipes, menus...): `swapcraft` in `%APPDATA%` on Windows, in
/// `$XDG_CONFIG_HOME` (normally `~/.config`) on Linux, in `~/Library/Application Support` on macOS. An install from
/// before the rename keeps its `voidflare` folder there (see `settings_dir`).
pub fn data_dir() -> Option<PathBuf> {
    let home = || std::env::var_os("HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)?
    } else if cfg!(target_os = "macos") {
        home()?.join("Library").join("Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| home().map(|h| h.join(".config")))?
    };
    Some(voidflare_dragdrop::config::settings_dir(&base))
}

/// A file in [`data_dir`].
pub fn data_file(name: &str) -> Option<PathBuf> {
    data_dir().map(|d| d.join(name))
}

/// Opens a folder in the system's file manager (Explorer, the Finder, or whatever `xdg-open` picks on Linux).
pub fn open_folder(dir: impl AsRef<std::path::Path>) {
    let dir = dir.as_ref();
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(dir).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
}

/// Shows a file in the file manager: selected in Explorer and in the Finder; on Linux its folder is opened.
pub fn reveal(file: &std::path::Path) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{}", file.display())).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(file).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    if let Some(dir) = file.parent() {
        open_folder(dir);
    }
}

/// On Linux a file unpacked from a ZIP keeps the permissions it was packed with (so programs stay runnable);
/// Windows has no such bits.
#[cfg(unix)]
pub fn set_mode(path: &std::path::Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode & 0o777));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_platform() {
        if cfg!(windows) {
            assert_eq!(exe("wordcraft-cli"), "wordcraft-cli.exe");
            assert_eq!(RELEASE_TAG, "windows");
        } else if cfg!(target_os = "macos") {
            assert_eq!(exe("wordcraft-cli"), "wordcraft-cli");
            assert_eq!(PACK_TAG, "macos-universal");
            assert!(data_dir().is_some_and(|d| d.parent().is_some_and(|p| p.ends_with("Library/Application Support"))));
        } else {
            assert_eq!(exe("wordcraft-cli"), "wordcraft-cli");
            assert_eq!(PACK_TAG, "linux-x86_64");
        }
        assert!(data_file("x.txt").is_none_or(|p| p.ends_with("x.txt")));
    }

    #[test]
    fn the_old_settings_folder_stays_in_use_until_there_is_a_new_one() {
        use voidflare_dragdrop::config::settings_dir;
        let base = std::env::temp_dir().join(format!("vf-settings-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(settings_dir(&base), base.join("swapcraft"), "a new install");
        std::fs::create_dir_all(base.join("voidflare")).unwrap();
        assert_eq!(settings_dir(&base), base.join("voidflare"), "settings from before the rename are read where they are");
        std::fs::create_dir_all(base.join("swapcraft")).unwrap();
        assert_eq!(settings_dir(&base), base.join("swapcraft"), "the new folder wins");
        let _ = std::fs::remove_dir_all(&base);
    }
}
