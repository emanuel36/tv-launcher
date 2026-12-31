//! What another start of the program asks of the launcher that is already running.

use std::thread;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForMultipleObjects,
};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::{HSTRING, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// Show the launcher.
    Open,
    /// End it.
    Quit,
}

const SIGNALS: [Signal; 2] = [Signal::Open, Signal::Quit];
const NAME: &str = "TvLauncher";

/// Calls `heard` in a thread of its own for each signal, until the program ends.
pub fn listen(heard: impl Fn(Signal) + Send + 'static) -> Result<()> {
    listen_as(NAME, heard)
}

/// Returns whether there is a launcher to get it.
pub fn send(signal: Signal) -> bool {
    send_as(NAME, signal)
}

fn event_name(prefix: &str, signal: Signal) -> HSTRING {
    HSTRING::from(format!(r"Local\{prefix}{signal:?}"))
}

fn listen_as(prefix: &str, heard: impl Fn(Signal) + Send + 'static) -> Result<()> {
    let mut events = Vec::new();
    for signal in SIGNALS {
        let event = unsafe { CreateEventW(None, false, false, &event_name(prefix, signal))? };
        events.push(event.0 as isize);
    }
    thread::spawn(move || {
        let events: Vec<HANDLE> = events.iter().map(|it| HANDLE(*it as *mut _)).collect();
        loop {
            let which = unsafe { WaitForMultipleObjects(&events, false, INFINITE) };
            let which = which.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
            // Anything else is a failure, which would only repeat.
            let Some(signal) = SIGNALS.get(which) else {
                return;
            };
            heard(*signal);
        }
    });
    Ok(())
}

fn send_as(prefix: &str, signal: Signal) -> bool {
    unsafe {
        let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, &event_name(prefix, signal)) else {
            return false;
        };
        // The user started this copy, so Windows lets it give the front to the other one.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let sent = SetEvent(event).is_ok();
        let _ = CloseHandle(event);
        sent
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_signal_arrives() {
        let name = format!("TvLauncherTest{}", std::process::id());
        assert!(!send_as(&name, Signal::Open));
        let (sender, heard) = channel();
        listen_as(&name, move |signal| sender.send(signal).unwrap()).unwrap();
        for signal in [Signal::Open, Signal::Quit, Signal::Open] {
            assert!(send_as(&name, signal));
            assert_eq!(heard.recv_timeout(Duration::from_secs(5)), Ok(signal));
        }
    }
}
