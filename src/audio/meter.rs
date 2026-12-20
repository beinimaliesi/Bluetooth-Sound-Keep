//! Endpoint peak meter used by the `SmartIdle` trigger policy to detect when
//! other applications are actively playing audio on the target output device.

#[cfg(windows)]
mod imp {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
    };

    pub struct DevicePeakMeter {
        meter: IAudioMeterInformation,
    }

    impl DevicePeakMeter {
        pub fn open(target_device_name: Option<&str>) -> Option<Self> {
            unsafe {
                // Ignore RPC_E_CHANGED_MODE if COM was already initialized on this thread.
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;

                let device: IMMDevice = match target_device_name {
                    Some(wanted) => find_device_by_name(&enumerator, wanted)?,
                    None => enumerator
                        .GetDefaultAudioEndpoint(eRender, eConsole)
                        .ok()?,
                };

                let meter: IAudioMeterInformation = device.Activate(CLSCTX_ALL, None).ok()?;
                Some(Self { meter })
            }
        }

        pub fn peak_value(&self) -> Option<f32> {
            unsafe { self.meter.GetPeakValue().ok() }
        }
    }

    unsafe fn find_device_by_name(
        enumerator: &IMMDeviceEnumerator,
        wanted: &str,
    ) -> Option<IMMDevice> {
        let collection = enumerator
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .ok()?;
        let count = collection.GetCount().ok()?;
        for idx in 0..count {
            let Ok(dev) = collection.Item(idx) else {
                continue;
            };
            let Ok(store) = dev.OpenPropertyStore(STGM_READ) else {
                continue;
            };
            let Ok(prop) = store.GetValue(&PKEY_Device_FriendlyName) else {
                continue;
            };
            let name = prop.to_string();
            if name == wanted {
                return Some(dev);
            }
        }
        None
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct DevicePeakMeter;

    impl DevicePeakMeter {
        pub fn open(_target_device_name: Option<&str>) -> Option<Self> {
            None
        }

        pub fn peak_value(&self) -> Option<f32> {
            None
        }
    }
}

pub use imp::DevicePeakMeter;
