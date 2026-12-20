#[cfg(windows)]
const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";
#[cfg(windows)]
const VALUE_NAME: &str = "Bluetooth-Sound-Keep\0";

#[cfg(windows)]
pub fn is_autostart_enabled() -> bool {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };

    let subkey: Vec<u16> = RUN_SUBKEY.encode_utf16().collect();
    let val_name: Vec<u16> = VALUE_NAME.encode_utf16().collect();
    let mut hkey: HKEY = std::ptr::null_mut();

    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let mut size: u32 = 0;
        let status = RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        );
        RegCloseKey(hkey);
        status == 0 && size > 0
    }
}

#[cfg(windows)]
pub fn set_autostart(enable: bool) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    let subkey: Vec<u16> = RUN_SUBKEY.encode_utf16().collect();
    let val_name: Vec<u16> = VALUE_NAME.encode_utf16().collect();
    let mut hkey: HKEY = std::ptr::null_mut();

    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        ) != 0
        {
            return Err("无法打开注册表启动项".to_string());
        }

        let res = if enable {
            let exe = std::env::current_exe()
                .map_err(|e| format!("无法获取程序路径: {e}"))?
                .to_string_lossy()
                .to_string();
            let quoted = format!("\"{exe}\" --minimized\0");
            let wide: Vec<u16> = quoted.encode_utf16().collect();
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            let status = RegSetValueExW(
                hkey,
                val_name.as_ptr(),
                0,
                REG_SZ,
                bytes.as_ptr(),
                bytes.len() as u32,
            );
            if status == 0 {
                Ok(())
            } else {
                Err(format!("写入开机自启失败 (code {status})"))
            }
        } else {
            let _ = RegDeleteValueW(hkey, val_name.as_ptr());
            Ok(())
        };

        RegCloseKey(hkey);
        res
    }
}

#[cfg(target_os = "macos")]
const LAUNCH_AGENT_LABEL: &str = "com.bluetooth-sound-keep.app";

#[cfg(target_os = "macos")]
fn launch_agent_path() -> Option<std::path::PathBuf> {
    dirs::home_dir().map(|home| {
        home.join("Library")
            .join("LaunchAgents")
            .join(format!("{LAUNCH_AGENT_LABEL}.plist"))
    })
}

#[cfg(target_os = "macos")]
fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(target_os = "macos")]
pub fn is_autostart_enabled() -> bool {
    launch_agent_path().is_some_and(|p| p.exists())
}

#[cfg(target_os = "macos")]
pub fn set_autostart(enable: bool) -> Result<(), String> {
    let Some(path) = launch_agent_path() else {
        return Err("Failed to locate LaunchAgents directory".to_string());
    };

    if enable {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Failed to resolve executable path: {e}"))?
            .to_string_lossy()
            .to_string();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create LaunchAgents directory: {e}"))?;
        }
        let escaped_exe = xml_escape(&exe);
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LAUNCH_AGENT_LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{escaped_exe}</string>
        <string>--minimized</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <false/>
</dict>
</plist>
"#
        );
        std::fs::write(path, plist).map_err(|e| format!("Failed to write LaunchAgent plist: {e}"))
    } else {
        if path.exists() {
            std::fs::remove_file(path)
                .map_err(|e| format!("Failed to remove LaunchAgent plist: {e}"))?;
        }
        Ok(())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn is_autostart_enabled() -> bool {
    false
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn set_autostart(_enable: bool) -> Result<(), String> {
    Err("Autostart is not supported on this platform".to_string())
}
