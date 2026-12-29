//! SwapCraft is portable: its folder can be moved while it is in use. The drop bar, which keeps running, notices
//! where its own program file went and hands over to the hub at the new place, which repairs what named the old one
//! (the start with the computer, the shortcuts, the right-click menu).
//!
//! Windows does not tell a running program that its folder moved (the path it was started from stays as it was), so
//! the file is found again by its NTFS identity. That follows a move on the same drive. A move to another drive is a
//! copy and a delete: opening SwapCraft from the new place repairs the links.

use std::path::{Component, Path, PathBuf};

use crate::shortcuts::{self, Place, State};

/// A program file that can be found again after its folder moved.
pub struct Home {
    exe: PathBuf,
    #[cfg(windows)]
    id: i64,
}

impl Home {
    /// The running program.
    pub fn here() -> Option<Home> {
        Home::of(&std::env::current_exe().ok()?)
    }

    fn of(exe: &Path) -> Option<Home> {
        Some(Home {
            exe: exe.to_path_buf(),
            #[cfg(windows)]
            id: win::file_id(exe)?,
        })
    }

    /// Where the file is now, when its folder was moved. None while it is where it was, when it was deleted or put
    /// in the recycle bin, and when only the file was renamed (an update parks the old program under another name).
    pub fn moved_to(&self) -> Option<PathBuf> {
        if self.exe.is_file() {
            return None;
        }
        #[cfg(windows)]
        let now = win::path_of(&self.exe, self.id)?;
        #[cfg(target_os = "linux")]
        let now = std::fs::read_link("/proc/self/exe").ok()?;
        #[cfg(not(any(windows, target_os = "linux")))]
        let now: PathBuf = return None;
        let same_name = now.file_name()?.eq_ignore_ascii_case(self.exe.file_name()?);
        (same_name && now != self.exe && now.is_file() && !thrown_away(&now)).then_some(now)
    }
}

/// Inside the recycle bin (Windows) or the trash (Linux, macOS).
fn thrown_away(path: &Path) -> bool {
    path.components().any(|c| match c {
        Component::Normal(n) => {
            let n = n.to_string_lossy().to_ascii_lowercase();
            n == "$recycle.bin" || n == "recycler" || n == "trash" || n == ".trash" || n.starts_with(".trash-")
        }
        _ => false,
    })
}

/// Points the Start menu and desktop shortcuts at `hub` again when the program they start is not there any more. A
/// shortcut to a SwapCraft that still exists (a second copy) is left alone. Returns how many were repaired.
pub fn repair_shortcuts_in(dirs: &[PathBuf], hub: &Path) -> usize {
    let mut n = 0;
    for dir in dirs {
        if let State::Stale(old) = shortcuts::state_in(dir, hub)
            && !old.as_os_str().is_empty()
            && !old.exists()
            && shortcuts::create_in(dir, hub).is_ok()
        {
            n += 1;
        }
    }
    n
}

/// [`repair_shortcuts_in`] for the user's Start menu and desktop.
pub fn repair_shortcuts(hub: &Path) -> usize {
    if !shortcuts::SUPPORTED {
        return 0;
    }
    let dirs: Vec<PathBuf> = [Place::Start, Place::Desktop].into_iter().filter_map(shortcuts::dir_of).collect();
    repair_shortcuts_in(&dirs, hub)
}

#[cfg(windows)]
mod win {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::{Path, PathBuf};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAGS_AND_ATTRIBUTES, FILE_ID_DESCRIPTOR, FILE_ID_DESCRIPTOR_0, FILE_NAME_NORMALIZED, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, FileIdType, GetFileInformationByHandle, GetFinalPathNameByHandleW, OpenFileById,
    };

    /// Opens a file or a folder to ask about it only: nobody is kept from renaming or deleting it.
    fn open(path: &Path) -> Option<std::fs::File> {
        std::fs::OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES.0)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(path)
            .ok()
    }

    pub fn file_id(path: &Path) -> Option<i64> {
        let file = open(path)?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is open for the length of the call and `info` is ours.
        unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }.ok()?;
        Some((u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow)) as i64)
    }

    /// The path the file with this id has now, on the drive `was` is on.
    pub fn path_of(was: &Path, id: i64) -> Option<PathBuf> {
        let drive = was.ancestors().last()?;
        let hint = open(drive)?;
        let wanted = FILE_ID_DESCRIPTOR { dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32, Type: FileIdType, Anonymous: FILE_ID_DESCRIPTOR_0 { FileId: id } };
        // SAFETY: `hint` stays open during the call; the returned handle is owned and closed below.
        let file = unsafe {
            let h = OpenFileById(HANDLE(hint.as_raw_handle()), &wanted, FILE_READ_ATTRIBUTES.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, FILE_FLAGS_AND_ATTRIBUTES(0)).ok()?;
            OwnedHandle::from_raw_handle(h.0)
        };
        let mut buf = vec![0u16; 32_768];
        // SAFETY: the handle is open and the buffer's length is passed with it.
        let n = unsafe { GetFinalPathNameByHandleW(HANDLE(file.as_raw_handle()), &mut buf, FILE_NAME_NORMALIZED) } as usize;
        if n == 0 || n >= buf.len() {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..n]);
        Some(PathBuf::from(path.strip_prefix(r"\\?\").unwrap_or(&path)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vf-relocate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_recycle_bin_and_the_trash_are_not_a_new_home() {
        for p in ["/home/a/.local/share/Trash/files/SwapCraft/x", "/media/usb/.Trash-1000/files/x", "/x/$Recycle.Bin/S-1/x"] {
            assert!(thrown_away(Path::new(p)), "{p}");
        }
        assert!(!thrown_away(Path::new("/home/a/Trashcan tools/SwapCraft/x")));
    }

    /// Windows only: the file is found again by its identity after its folder is renamed.
    #[cfg(windows)]
    #[test]
    fn a_program_is_found_again_after_its_folder_moved() {
        let root = scratch("moved");
        let old = root.join("SwapCraft");
        std::fs::create_dir_all(old.join("bin")).unwrap();
        let exe = old.join("bin").join("swapcraft-tray.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let home = Home::of(&exe).unwrap();
        assert_eq!(home.moved_to(), None);
        let new = root.join("Altro posto");
        std::fs::rename(&old, &new).unwrap();
        let found = home.moved_to().expect("the moved program");
        assert_eq!(found.canonicalize().unwrap(), new.join("bin").join("swapcraft-tray.exe").canonicalize().unwrap());
        std::fs::remove_file(&found).unwrap();
        assert_eq!(home.moved_to(), None, "a deleted program has no new home");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn only_a_shortcut_to_a_program_that_is_gone_is_repaired() {
        let root = scratch("links");
        let (old, new, desk) = (root.join("old"), root.join("new"), root.join("desk"));
        std::fs::create_dir_all(&old).unwrap();
        let exe = old.join(crate::update::HUB_NAME);
        std::fs::write(&exe, b"MZ").unwrap();
        shortcuts::create_in(&desk, &exe).unwrap();
        // a second copy elsewhere takes nothing over while the first one is still there
        let other = root.join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join(crate::update::HUB_NAME), b"MZ").unwrap();
        assert_eq!(repair_shortcuts_in(std::slice::from_ref(&desk), &other.join(crate::update::HUB_NAME)), 0);
        std::fs::rename(&old, &new).unwrap();
        let moved = new.join(crate::update::HUB_NAME);
        assert_eq!(repair_shortcuts_in(std::slice::from_ref(&desk), &moved), 1);
        assert_eq!(shortcuts::state_in(&desk, &moved), State::Ok);
        let _ = std::fs::remove_dir_all(&root);
    }
}
