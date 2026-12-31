//! Reads PlayStation controllers, which XInput does not know, while another program is in front.
//! Programs that stream the screen may also make one of these for the controller of the TV.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use tv_core::pad_input::Sample;
use tv_core::playstation;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_ListW, CR_SUCCESS,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetAttributes,
    HidD_GetHidGuid, HidD_GetPreparsedData, HidP_GetCaps, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    ReadFile,
};
use windows::core::{HSTRING, Owned, PCWSTR};

const FIND: Duration = Duration::from_secs(2);
const SONY: u16 = 0x054C;
/// How the paths of its devices name it, over a cable or Bluetooth.
const SONY_IN_PATH: &str = "054c";
/// A gamepad, and not the other things that the same controller has.
const GAMEPAD: (u16, u16) = (1, 5);

/// Those that are connected, by the path of each one, with its last state.
type Connected = Arc<Mutex<Vec<(String, Sample)>>>;

pub struct PlayStation(Connected);

impl PlayStation {
    /// Looks for them until the program ends.
    pub fn start() -> Self {
        let connected = Connected::default();
        let found = connected.clone();
        thread::spawn(move || {
            loop {
                for path in paths() {
                    let is_new = !lock(&found).iter().any(|(known, _)| *known == path);
                    if is_new && let Some(device) = Device::open(&path) {
                        lock(&found).push((path.clone(), Sample::default()));
                        let found = found.clone();
                        thread::spawn(move || follow(&device, &path, &found));
                    }
                }
                thread::sleep(FIND);
            }
        });
        Self(connected)
    }

    pub fn samples(&self) -> Vec<Sample> {
        lock(&self.0).iter().map(|(_, sample)| *sample).collect()
    }
}

fn lock(connected: &Connected) -> MutexGuard<'_, Vec<(String, Sample)>> {
    connected.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keeps the state of a controller until it leaves.
fn follow(device: &Device, path: &str, connected: &Connected) {
    let mut report = vec![0; device.size];
    while let Some(length) = device.read(&mut report) {
        // Some reports are shorter than the largest one.
        let report = &report[..length];
        if let Some(new) = playstation::sample(device.product, report)
            && let Some((_, last)) = lock(connected).iter_mut().find(|(it, _)| it == path)
        {
            *last = new;
        }
    }
    lock(connected).retain(|(it, _)| it != path);
}

struct Device {
    file: Owned<windows::Win32::Foundation::HANDLE>,
    product: u16,
    /// Of the largest report.
    size: usize,
}

// Any thread may use the handle, and only one does.
unsafe impl Send for Device {}

impl Device {
    /// Opens it only to read, together with the games that use it.
    fn open(path: &str) -> Option<Self> {
        unsafe {
            let file = Owned::new(
                CreateFileW(
                    &HSTRING::from(path),
                    GENERIC_READ.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAGS_AND_ATTRIBUTES(0),
                    None,
                )
                .ok()?,
            );
            let mut about = HIDD_ATTRIBUTES {
                Size: size_of::<HIDD_ATTRIBUTES>() as u32,
                ..Default::default()
            };
            let is_told = HidD_GetAttributes(*file, &mut about) != 0;
            if !is_told || about.VendorID != SONY || !playstation::is_known(about.ProductID) {
                return None;
            }
            let mut data = PHIDP_PREPARSED_DATA::default();
            if HidD_GetPreparsedData(*file, &mut data) == 0 {
                return None;
            }
            let mut caps = HIDP_CAPS::default();
            let result = HidP_GetCaps(data, &mut caps);
            HidD_FreePreparsedData(data);
            let is_gamepad = (caps.UsagePage, caps.Usage) == GAMEPAD;
            (result == HIDP_STATUS_SUCCESS && is_gamepad).then_some(Self {
                file,
                product: about.ProductID,
                size: caps.InputReportByteLength.into(),
            })
        }
    }

    /// Waits for the next report, and returns its length, or `None` once it is gone.
    fn read(&self, report: &mut [u8]) -> Option<usize> {
        let mut length = 0;
        unsafe { ReadFile(*self.file, Some(report), Some(&mut length), None).ok()? };
        Some(length as usize)
    }
}

/// The devices that may be one of them.
fn paths() -> Vec<String> {
    let mut names = Vec::new();
    let result = unsafe {
        let class = HidD_GetHidGuid();
        let mut size = 0;
        let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        let none = PCWSTR::null();
        let result = CM_Get_Device_Interface_List_SizeW(&mut size, &class, none, flags);
        if result != CR_SUCCESS {
            return Vec::new();
        }
        names.resize(size as usize, 0);
        CM_Get_Device_Interface_ListW(&class, none, &mut names, flags)
    };
    // One more may have connected between both calls. It is found the next time.
    if result != CR_SUCCESS {
        return Vec::new();
    }
    let names = names.split(|unit| *unit == 0).map(String::from_utf16_lossy);
    names
        .filter(|name| name.to_lowercase().contains(SONY_IN_PATH))
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;

    /// Runs on the real devices, and only reads.
    #[test]
    fn looks_for_controllers() {
        for path in paths() {
            assert!(path.starts_with(r"\\?\"), "{path}");
            if let Some(device) = Device::open(&path) {
                assert!(device.size >= 10);
            }
        }
        assert!(Device::open(r"\\?\nothing").is_none());
    }
}
