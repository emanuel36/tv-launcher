//! Which output has the sound, and moving it to another one.

use std::ffi::c_void;
use std::ptr::null_mut;

use windows::Win32::Foundation::{E_FAIL, PROPERTYKEY};
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, ERole, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ,
};
use windows::Win32::System::Variant::VT_CLSID;
use windows::core::{Error, GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR, Result};

/// `PKEY_Device_ContainerId`, the same for a display and for its sound.
const CONTAINER: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c),
    pid: 2,
};
/// `IPolicyConfig` is what the sound settings of Windows use. It is not documented, and is the only
/// way for a program to choose the output.
const POLICY_CLASS: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const POLICY: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
/// Place of `SetDefaultEndpoint` among its methods.
const SET_DEFAULT: usize = 13;

type SetDefault = unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT;

/// Windows has one output for each kind of sound.
const ROLES: [ERole; 3] = [eConsole, eMultimedia, eCommunications];

/// Only for the thread that creates it.
pub struct Sound(IMMDeviceEnumerator);

impl Sound {
    pub fn new() -> Result<Self> {
        unsafe {
            // It fails if the thread already has COM of another kind, which also works.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map(Self)
        }
    }

    /// The output that has the sound now.
    pub fn default_output(&self) -> Option<String> {
        self.default_for(eConsole)
    }

    fn default_for(&self, role: ERole) -> Option<String> {
        id(&unsafe { self.0.GetDefaultAudioEndpoint(eRender, role) }.ok()?)
    }

    /// The output of the display with this container id.
    pub fn output_of(&self, container: GUID) -> Option<String> {
        self.outputs()
            .into_iter()
            .find(|device| container_of(device) == Some(container))
            .as_ref()
            .and_then(id)
    }

    pub fn is_available(&self, output: &str) -> bool {
        self.outputs()
            .iter()
            .any(|device| id(device).as_deref() == Some(output))
    }

    /// The outputs that are connected and turned on.
    fn outputs(&self) -> Vec<IMMDevice> {
        let list = unsafe { self.0.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) };
        let Ok(list) = list else {
            return Vec::new();
        };
        let count = unsafe { list.GetCount() }.unwrap_or(0);
        (0..count)
            .filter_map(|index| unsafe { list.Item(index) }.ok())
            .collect()
    }

    /// Moves every kind of sound to an output, and confirms it.
    pub fn set_default(&self, output: &str) -> Result<()> {
        let name = HSTRING::from(output);
        unsafe {
            let object: IUnknown = CoCreateInstance(&POLICY_CLASS, None, CLSCTX_ALL)?;
            let mut raw = null_mut();
            object.query(&POLICY, &mut raw).ok()?;
            // Releases it at the end.
            let policy = IUnknown::from_raw(raw);
            let methods = *policy.as_raw().cast::<*const *const c_void>();
            let set: SetDefault = std::mem::transmute(*methods.add(SET_DEFAULT));
            for role in ROLES {
                set(policy.as_raw(), PCWSTR(name.as_ptr()), role).ok()?;
            }
        }
        let is_there = |role| self.default_for(role).as_deref() == Some(output);
        match ROLES.into_iter().all(is_there) {
            true => Ok(()),
            false => Err(Error::new(E_FAIL, "the sound did not move")),
        }
    }
}

/// The output that gets the sound back, if it is still there. Otherwise, the choice of Windows
/// stays.
pub fn restore(saved: Option<&str>, is_available: impl Fn(&str) -> bool) -> Option<&str> {
    saved.filter(|output| is_available(output))
}

fn id(device: &IMMDevice) -> Option<String> {
    unsafe {
        let text = device.GetId().ok()?;
        let id = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        id
    }
}

fn container_of(device: &IMMDevice) -> Option<GUID> {
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ).ok()?;
        let mut value = store.GetValue(&CONTAINER).ok()?;
        let content = &value.Anonymous.Anonymous;
        let container = (content.vt == VT_CLSID && !content.Anonymous.puuid.is_null())
            .then(|| *content.Anonymous.puuid);
        let _ = PropVariantClear(&mut value);
        container
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::displays;

    /// Runs on the real outputs, and only reads.
    #[test]
    fn finds_the_output_of_the_monitor() {
        let sound = Sound::new().unwrap();
        assert!(!sound.is_available("nothing"));
        if let Some(output) = sound.default_output() {
            assert!(sound.is_available(&output));
        }
        let screens = displays::active().unwrap();
        for container in screens.iter().filter_map(|screen| screen.container()) {
            match sound.output_of(container) {
                Some(output) => assert!(sound.is_available(&output)),
                None => println!("this display has no sound"),
            }
        }
    }

    #[test]
    fn an_unplugged_output_is_not_restored() {
        assert_eq!(restore(Some("headset"), |_| true), Some("headset"));
        assert_eq!(restore(Some("headset"), |_| false), None);
        assert_eq!(restore(None, |_| true), None);
    }
}
