//! The speakers and headphones of this computer, for choosing where it plays.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speakers {
    /// The computer's own name for them: that's what Soloist goes by.
    pub id: String,
    pub name: String,
}

/// All that are plugged in. This may take a moment.
#[cfg(windows)]
pub fn list() -> Vec<Speakers> {
    windows::list().unwrap_or_else(|e| {
        log::warn!("can't list the speakers: {e}");
        Vec::new()
    })
}

/// All that are plugged in. This may take a moment.
#[cfg(not(windows))]
pub fn list() -> Vec<Speakers> {
    use cpal::traits::{DeviceTrait, HostTrait};
    match cpal::default_host().output_devices() {
        Ok(all) => all.filter_map(|d| d.name().ok()).filter(|name| sensible(name)).map(|name| Speakers { id: name.clone(), name }).collect(),
        Err(e) => {
            log::warn!("can't list the speakers: {e}");
            Vec::new()
        }
    }
}

/// Linux has a dozen names for every sound card. These play on it as others do.
#[cfg(not(windows))]
fn sensible(name: &str) -> bool {
    cfg!(not(target_os = "linux")) || name.starts_with("sysdefault:") || name.starts_with("hdmi:")
}

#[cfg(windows)]
mod windows {
    use super::Speakers;
    use windows::core::{Result, PWSTR};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE};
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};

    /// The text, which Windows leaves to us to free.
    unsafe fn text(from: PWSTR) -> Option<String> {
        let text = from.to_string().ok();
        CoTaskMemFree(Some(from.0.cast()));
        text
    }

    unsafe fn about(device: &IMMDevice) -> Option<Speakers> {
        let name = device.OpenPropertyStore(STGM_READ).ok()?.GetValue(&PKEY_Device_FriendlyName).ok()?;
        Some(Speakers { id: text(device.GetId().ok()?)?, name: text(PropVariantToStringAlloc(&name).ok()?)? })
    }

    pub fn list() -> Result<Vec<Speakers>> {
        unsafe {
            // Someone else may have set the thread up already, in another way: that's fine too.
            let ours = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let found = all();
            if ours {
                CoUninitialize();
            }
            found
        }
    }

    unsafe fn all() -> Result<Vec<Speakers>> {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let all = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        Ok((0..all.GetCount()?).filter_map(|n| about(&all.Item(n).ok()?)).collect())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn looking_for_speakers_never_fails() {
        for speakers in super::list() {
            assert!(!speakers.id.is_empty() && !speakers.name.is_empty());
        }
    }
}
