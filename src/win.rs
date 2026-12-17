//! Small wrappers around Windows functions: the Recycle Bin, local time and free space.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

// SHFILEOPSTRUCTW. On 64-bit Windows it uses normal C layout.
#[repr(C)]
struct ShFileOpStructW {
    hwnd: *mut c_void,
    w_func: u32,
    p_from: *const u16,
    p_to: *const u16,
    f_flags: u16,
    f_any_operations_aborted: i32,
    h_name_mappings: *mut c_void,
    lpsz_progress_title: *const u16,
}

#[repr(C)]
#[derive(Default)]
struct SystemTimeW {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[link(name = "shell32")]
extern "system" {
    fn SHFileOperationW(op: *mut ShFileOpStructW) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(st: *mut SystemTimeW);
    fn GetDiskFreeSpaceExW(
        dir: *const u16,
        avail: *mut u64,
        total: *mut u64,
        free: *mut u64,
    ) -> i32;
}

const FO_DELETE: u32 = 3;
const FOF_SILENT: u16 = 0x0004;
const FOF_NOCONFIRMATION: u16 = 0x0010;
const FOF_ALLOWUNDO: u16 = 0x0040;
const FOF_NOERRORUI: u16 = 0x0400;
/// Ask before deleting permanently something that does not fit in the Recycle Bin.
const FOF_WANTNUKEWARNING: u16 = 0x4000;

/// What happened when moving items to the Recycle Bin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecycleResult {
    Done,
    /// The user answered "No" when Windows asked to delete something permanently.
    UserDeclined,
    /// Windows reported an error code.
    Failed(i32),
}

/// Moves files and folders to the Recycle Bin. Never deletes permanently without asking:
/// if an item is too big for the Recycle Bin, Windows shows its own question first.
pub fn recycle(paths: &[PathBuf]) -> RecycleResult {
    if paths.is_empty() {
        return RecycleResult::Done;
    }
    // A list of NUL-terminated paths, ending with an extra NUL.
    let mut from: Vec<u16> = Vec::new();
    for p in paths {
        if !p.is_absolute() {
            return RecycleResult::Failed(-1);
        }
        from.extend(wide(p.as_os_str()));
    }
    from.push(0);
    let mut op = ShFileOpStructW {
        hwnd: std::ptr::null_mut(),
        w_func: FO_DELETE,
        p_from: from.as_ptr(),
        p_to: std::ptr::null(),
        f_flags: FOF_ALLOWUNDO
            | FOF_NOCONFIRMATION
            | FOF_SILENT
            | FOF_NOERRORUI
            | FOF_WANTNUKEWARNING,
        f_any_operations_aborted: 0,
        h_name_mappings: std::ptr::null_mut(),
        lpsz_progress_title: std::ptr::null(),
    };
    // SAFETY: `op` is fully initialised and `from` is a valid double-NUL-terminated list
    // that outlives the call.
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 {
        RecycleResult::Failed(code)
    } else if op.f_any_operations_aborted != 0 {
        RecycleResult::UserDeclined
    } else {
        RecycleResult::Done
    }
}

/// The local date and time, like "2026-12-15 14:03:22".
pub fn local_time() -> String {
    let mut st = SystemTimeW::default();
    // SAFETY: `st` is a valid, writable SYSTEMTIME.
    unsafe { GetLocalTime(&mut st) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        st.year, st.month, st.day, st.hour, st.minute, st.second
    )
}

/// The drive a path is on, like `C:\`.
pub fn drive_of(path: &Path) -> Option<PathBuf> {
    match path.components().next()? {
        Component::Prefix(p) => {
            let mut root = PathBuf::from(p.as_os_str());
            root.push("\\");
            Some(root)
        }
        _ => None,
    }
}

/// Free space on the drive holding `path`, in bytes.
pub fn free_space(path: &Path) -> Option<u64> {
    let root = drive_of(path)?;
    let w = wide(root.as_os_str());
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    // SAFETY: `w` is NUL-terminated and the out-pointers are valid.
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) };
    (ok != 0).then_some(avail)
}
