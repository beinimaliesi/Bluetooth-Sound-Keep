pub mod autostart;
pub mod tray;

#[cfg(windows)]
pub struct SingleInstanceGuard {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl SingleInstanceGuard {
    pub fn acquire() -> Option<Self> {
        use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows_sys::Win32::System::Threading::CreateMutexW;

        let name: Vec<u16> = "Local\\Bluetooth-Sound-Keep-GPUI-SingleInstance\0"
            .encode_utf16()
            .collect();
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
            if handle.is_null() {
                return None;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                windows_sys::Win32::Foundation::CloseHandle(handle);
                // Bring existing instance's window to front if hidden
                show_existing_instance_window();
                return None;
            }
            Some(Self { handle })
        }
    }
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

#[cfg(target_os = "macos")]
pub struct SingleInstanceGuard {
    _lock_file: std::fs::File,
}

#[cfg(target_os = "macos")]
impl SingleInstanceGuard {
    pub fn acquire() -> Option<Self> {
        use std::fs::OpenOptions;
        use std::os::unix::io::AsRawFd;

        let lock_dir = dirs::cache_dir()
            .map(|d| d.join("Bluetooth-Sound-Keep"))
            .unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
        let _ = std::fs::create_dir_all(&lock_dir);
        let lock_path = lock_dir.join("instance.lock");

        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(lock_path)
            .ok()?;

        let ret = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if ret != 0 {
            return None;
        }

        Some(Self { _lock_file: file })
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub struct SingleInstanceGuard;

#[cfg(not(any(windows, target_os = "macos")))]
impl SingleInstanceGuard {
    pub fn acquire() -> Option<Self> {
        Some(Self)
    }
}

#[cfg(windows)]
const MAIN_WINDOW_TITLE: &str = "Bluetooth-Sound-Keep";

#[cfg(windows)]
fn find_own_main_hwnd() -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId,
    };

    struct SearchState {
        target_pid: u32,
        found: HWND,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = &mut *(lparam as *mut SearchState);
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != state.target_pid {
            return 1;
        }

        let mut buf = [0u16; 128];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len > 0 {
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title == MAIN_WINDOW_TITLE {
                state.found = hwnd;
                return 0;
            }
        }
        1
    }

    let mut state = SearchState {
        target_pid: unsafe { GetCurrentProcessId() },
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(Some(enum_cb), (&mut state as *mut SearchState) as LPARAM);
    }
    state.found
}

#[cfg(windows)]
fn show_existing_instance_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    let title: Vec<u16> = format!("{MAIN_WINDOW_TITLE}\0").encode_utf16().collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_SHOW);
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(windows)]
pub fn is_main_window_visible() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    let hwnd = find_own_main_hwnd();
    if hwnd.is_null() {
        return false;
    }
    unsafe { IsWindowVisible(hwnd) != 0 }
}

#[cfg(windows)]
pub fn hide_main_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    let hwnd = find_own_main_hwnd();
    if !hwnd.is_null() {
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

#[cfg(windows)]
pub fn show_main_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    let hwnd = find_own_main_hwnd();
    if !hwnd.is_null() {
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(windows)]
pub fn toggle_main_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    let hwnd = find_own_main_hwnd();
    if !hwnd.is_null() {
        let visible = unsafe { IsWindowVisible(hwnd) != 0 };
        if visible {
            hide_main_window();
        } else {
            show_main_window();
        }
    }
}

#[cfg(windows)]
pub fn apply_window_icon() -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED,
        WM_SETICON,
    };

    let hwnd = find_own_main_hwnd();
    if hwnd.is_null() {
        return false;
    }

    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        // Resource ID 1 defined in assets/app.rc
        let res_id = 1usize as *const u16;
        let big_icon = LoadImageW(hinst, res_id, IMAGE_ICON, 32, 32, LR_SHARED | LR_DEFAULTSIZE);
        let small_icon = LoadImageW(hinst, res_id, IMAGE_ICON, 16, 16, LR_SHARED);
        if !big_icon.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, big_icon as isize);
        }
        if !small_icon.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, small_icon as isize);
        }
    }
    true
}

pub fn platform_label() -> &'static str {
    #[cfg(windows)]
    {
        "Windows · WASAPI"
    }
    #[cfg(target_os = "macos")]
    {
        "macOS · CoreAudio"
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        "Desktop · Audio"
    }
}

pub fn open_url(url: &str) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(url).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}
