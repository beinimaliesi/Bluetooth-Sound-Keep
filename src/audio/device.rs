use cpal::traits::{DeviceTrait, HostTrait};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_default: bool,
    pub is_likely_bluetooth: bool,
}

pub fn device_display_name(device: &cpal::Device) -> String {
    device
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|_| "未知音频设备".to_string())
}

pub fn list_output_devices() -> Vec<AudioDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host
        .default_output_device()
        .map(|d| device_display_name(&d));

    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };

    let mut result = Vec::new();
    for dev in devices {
        let name = device_display_name(&dev);
        let lower = name.to_lowercase();
        let is_likely_bluetooth = lower.contains("jbl")
            || lower.contains("bluetooth")
            || lower.contains("bose")
            || lower.contains("sony")
            || lower.contains("marshall")
            || lower.contains("harman")
            || lower.contains("airpods")
            || lower.contains("beats")
            || lower.contains("homepod")
            || lower.contains("sonos")
            || lower.contains("anker")
            || lower.contains("soundcore")
            || lower.contains("sennheiser")
            || lower.contains("edifier")
            || lower.contains("蓝牙")
            || lower.contains("hands-free");
        let is_default = default_name.as_deref() == Some(name.as_str());
        result.push(AudioDeviceInfo {
            name,
            is_default,
            is_likely_bluetooth,
        });
    }

    // Put Bluetooth / default devices first for convenience
    result.sort_by(|a, b| {
        b.is_likely_bluetooth
            .cmp(&a.is_likely_bluetooth)
            .then_with(|| b.is_default.cmp(&a.is_default))
            .then_with(|| a.name.cmp(&b.name))
    });
    result
}

pub fn find_output_device(target_name: Option<&str>) -> Option<(cpal::Device, String)> {
    let host = cpal::default_host();
    match target_name {
        Some(wanted) => {
            let devices = host.output_devices().ok()?;
            for dev in devices {
                let name = device_display_name(&dev);
                if name == wanted {
                    return Some((dev, name));
                }
            }
            None
        }
        None => {
            let dev = host.default_output_device()?;
            let name = device_display_name(&dev);
            Some((dev, name))
        }
    }
}
