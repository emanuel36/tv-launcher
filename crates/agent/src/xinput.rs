//! Reads Xbox controllers through XInput, which works while another program is in front.

use std::mem::transmute;

use tv_core::battery::Battery;
use tv_core::pad_input::Sample;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{Error, PCSTR, Result, s, w};

/// `XInputGetStateEx`, which has no name. It is the only one that reports the Xbox button.
const GET_STATE_EX: PCSTR = PCSTR(100 as *const u8);

/// Any function of the library, before knowing which one it is.
type Function = unsafe extern "system" fn() -> isize;

/// What both functions fill in. The undocumented one also writes a last field.
#[repr(C)]
#[derive(Default)]
struct State {
    packet: u32,
    buttons: u16,
    triggers: [u8; 2],
    sticks: [i16; 4],
    reserved: u32,
}

type GetState = unsafe extern "system" fn(slot: u32, state: *mut State) -> u32;
/// `XInputGetBatteryInformation`, which fills in the type and the level.
type GetBattery = unsafe extern "system" fn(slot: u32, device: u8, battery: *mut [u8; 2]) -> u32;
/// The controller itself, and not a headset on it.
const GAMEPAD: u8 = 0;

pub struct XInput {
    get_state: GetState,
    get_battery: Option<GetBattery>,
    has_guide: bool,
}

impl XInput {
    /// Loads XInput from Windows. It stays loaded until the program ends.
    pub fn load() -> Result<Self> {
        let library =
            unsafe { LoadLibraryExW(w!("xinput1_4.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)? };
        let find = |name| unsafe { GetProcAddress(library, name) };
        let with_guide = find(GET_STATE_EX);
        let get_state = with_guide.or_else(|| find(s!("XInputGetState")));
        let get_state = get_state.ok_or_else(Error::from_thread)?;
        let get_battery = find(s!("XInputGetBatteryInformation"));
        // The functions have these signatures.
        Ok(Self {
            get_state: unsafe { transmute::<Function, GetState>(get_state) },
            get_battery: get_battery.map(|it| unsafe { transmute::<Function, GetBattery>(it) }),
            has_guide: with_guide.is_some(),
        })
    }

    /// Whether the Xbox button can be read. Without it, only Menu + View opens the launcher.
    pub fn has_guide(&self) -> bool {
        self.has_guide
    }

    /// The state of a controller, or `None` if that slot (0 to 3) has none.
    pub fn sample(&self, slot: u32) -> Option<Sample> {
        let mut state = State::default();
        let result = unsafe { (self.get_state)(slot, &mut state) };
        (result == ERROR_SUCCESS.0).then_some(Sample {
            buttons: state.buttons,
            x: state.sticks[0],
            y: state.sticks[1],
            right: (state.sticks[2], state.sticks[3]),
        })
    }

    pub fn battery(&self, slot: u32) -> Battery {
        let mut battery = [0; 2];
        let get_battery = self.get_battery;
        let result = get_battery.map(|get| unsafe { get(slot, GAMEPAD, &mut battery) });
        match result {
            Some(result) if result == ERROR_SUCCESS.0 => {
                Battery::from_xinput(battery[0], battery[1])
            }
            _ => Battery::Unknown,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_and_reads_all_slots() {
        let input = XInput::load().unwrap();
        for slot in 0..4 {
            input.sample(slot);
            input.battery(slot);
        }
    }
}
