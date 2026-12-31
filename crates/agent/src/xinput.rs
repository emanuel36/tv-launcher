//! Reads Xbox controllers through XInput, which works while another program is in front.

use tv_core::pad_input::Sample;
use windows::Win32::Foundation::{ERROR_SUCCESS, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{Error, PCSTR, Result, s, w};

/// `XInputGetStateEx`, which has no name. It is the only one that reports the Xbox button.
const GET_STATE_EX: PCSTR = PCSTR(100 as *const u8);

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

pub struct XInput {
    get_state: GetState,
    has_guide: bool,
}

impl XInput {
    /// Loads XInput from Windows. It stays loaded until the program ends.
    pub fn load() -> Result<Self> {
        let library =
            unsafe { LoadLibraryExW(w!("xinput1_4.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)? };
        if let Some(get_state) = find(library, GET_STATE_EX) {
            return Ok(Self {
                get_state,
                has_guide: true,
            });
        }
        let get_state = find(library, s!("XInputGetState")).ok_or_else(Error::from_thread)?;
        Ok(Self {
            get_state,
            has_guide: false,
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
        })
    }
}

fn find(library: HMODULE, name: PCSTR) -> Option<GetState> {
    let address = unsafe { GetProcAddress(library, name) }?;
    // Both functions have this signature.
    Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, GetState>(address) })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_and_reads_all_slots() {
        let input = XInput::load().unwrap();
        for slot in 0..4 {
            input.sample(slot);
        }
    }
}
