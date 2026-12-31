//! Puts the PC to sleep and shuts it down.

use std::fs;
use std::path::Path;
use std::time::Duration;

use tv_core::game::Power;
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, GetLastError, HANDLE};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
    SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::{
    EWX_FORCEIFHUNG, EWX_POWEROFF, ExitWindowsEx, SHTDN_REASON_FLAG_PLANNED,
    SHTDN_REASON_MAJOR_OTHER,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{Error, Result};

/// How long no button may be down before the PC sleeps, as letting go of one could wake it.
const WAIT: Duration = Duration::from_secs(1);

/// What the user asked for, until it can be done.
#[derive(Debug)]
pub struct Pending {
    pub power: Power,
    from: Duration,
}

impl Pending {
    pub fn new(power: Power, now: Duration) -> Self {
        Self {
            power,
            from: now + WAIT,
        }
    }

    pub fn is_due(&mut self, now: Duration, all_released: bool) -> bool {
        if !all_released {
            self.from = now + WAIT;
        }
        now >= self.from
    }
}

/// Does it. Sleeping only returns after the PC woke up, so this needs a thread of its own. With a
/// file, only writes there what would be done, for the proofs.
pub fn act(power: Power, fake: Option<&Path>) -> Result<()> {
    if let Some(file) = fake {
        return Ok(fs::write(file, format!("{power:?}"))?);
    }
    allow()?;
    match power {
        // It does not hibernate, does not force and can be woken up as always.
        Power::Sleep => match unsafe { SetSuspendState(0, 0, 0) } {
            0 => Err(Error::from_thread()),
            _ => Ok(()),
        },
        // Only programs that no longer answer are forced, as they would ask for a mouse.
        Power::ShutDown => unsafe {
            ExitWindowsEx(
                EWX_POWEROFF | EWX_FORCEIFHUNG,
                SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED,
            )
        },
    }
}

/// Turns on the right to do it, which every user has but starts off.
fn allow() -> Result<()> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )?;
        let mut wanted = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Attributes: SE_PRIVILEGE_ENABLED,
                ..Default::default()
            }],
        };
        let outcome = LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut wanted.Privileges[0].Luid)
            .and_then(|()| AdjustTokenPrivileges(token, false, Some(&wanted), 0, None, None));
        // It also succeeds without the right, and only this tells.
        let error = GetLastError();
        CloseHandle(token)?;
        outcome?;
        match error {
            ERROR_SUCCESS => Ok(()),
            error => Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn waits_for_the_buttons_and_a_second() {
        let mut pending = Pending::new(Power::Sleep, MS(5000));
        assert!(!pending.is_due(MS(5010), false));
        assert!(!pending.is_due(MS(5100), true));
        assert!(!pending.is_due(MS(6009), true));
        assert!(pending.is_due(MS(6010), true));
    }

    #[test]
    fn a_press_starts_the_wait_again() {
        let mut pending = Pending::new(Power::Sleep, MS(0));
        assert!(!pending.is_due(MS(900), false));
        assert!(!pending.is_due(MS(1899), true));
        assert!(pending.is_due(MS(1900), true));
    }

    #[test]
    fn this_user_may_do_it() {
        allow().unwrap();
    }
}
