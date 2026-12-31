//! Starting with Windows: an entry in the Run key of the user, which Windows can also turn off.

use std::io;
use std::path::Path;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::core::HSTRING;

/// The launcher without a console, which is the one that starts with Windows.
pub const PROGRAM: &str = "tv-launcher.exe";
/// What the launcher is called in the registry and in the Start menu.
pub const NAME: &str = "TV Launcher";

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Windows keeps what the user turned off in its own settings.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

#[derive(Clone)]
pub struct Startup {
    name: String,
    command: String,
}

impl Startup {
    pub fn new(name: &str, program: &Path) -> Self {
        Self {
            name: name.to_owned(),
            command: command(program),
        }
    }

    /// Whether this program starts with Windows. One in another folder does not count.
    pub fn is_on(&self) -> bool {
        let is_this = read(&self.name).is_some_and(|it| it.eq_ignore_ascii_case(&self.command));
        is_this && !is_turned_off(&self.name)
    }

    pub fn set(&self, is_on: bool) -> io::Result<()> {
        if !is_on {
            return delete(RUN, &self.name);
        }
        let text: Vec<u16> = self.command.encode_utf16().chain([0]).collect();
        let result = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(RUN),
                &HSTRING::from(&self.name),
                REG_SZ.0,
                Some(text.as_ptr().cast()),
                size_of_val(&text[..]) as u32,
            )
        };
        check(result)?;
        // The user wants it now, whatever was chosen in Windows before.
        delete(APPROVED, &self.name)
    }
}

/// The folder may have spaces.
fn command(program: &Path) -> String {
    format!("\"{}\" --background", program.display())
}

/// The command of an entry, if there is one.
pub fn read(name: &str) -> Option<String> {
    let mut buffer = [0u16; 2048];
    let mut bytes = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(RUN),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    let text = buffer.split(|unit| *unit == 0).next()?;
    (result == ERROR_SUCCESS).then(|| String::from_utf16_lossy(text))
}

/// The first byte is odd when it is off. The rest is when that happened.
fn is_turned_off(name: &str) -> bool {
    let mut buffer = [0u8; 64];
    let mut bytes = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(APPROVED),
            &HSTRING::from(name),
            RRF_RT_REG_BINARY,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    result == ERROR_SUCCESS && buffer[0] % 2 == 1
}

fn delete(key: &str, name: &str) -> io::Result<()> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        result => check(result),
    }
}

fn check(result: WIN32_ERROR) -> io::Result<()> {
    match result {
        ERROR_SUCCESS => Ok(()),
        error => Err(io::Error::from_raw_os_error(error.0 as i32)),
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Registry::REG_BINARY;

    use super::*;

    /// An entry with a name of its own, which is removed in the end.
    struct Entry(Startup);

    impl Entry {
        fn new(name: &str) -> Self {
            let name = format!("TV Launcher test {name} {}", std::process::id());
            Self(Startup::new(
                &name,
                Path::new(r"C:\My Games\tv-launcher.exe"),
            ))
        }
    }

    impl Drop for Entry {
        fn drop(&mut self) {
            let _ = delete(RUN, &self.0.name);
            let _ = delete(APPROVED, &self.0.name);
        }
    }

    fn turn_off_in_windows(name: &str) {
        let data = [3u8, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        let result = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(APPROVED),
                &HSTRING::from(name),
                REG_BINARY.0,
                Some(data.as_ptr().cast()),
                data.len() as u32,
            )
        };
        check(result).unwrap();
    }

    #[test]
    fn the_command_is_quoted() {
        let Entry(startup) = &Entry::new("quoted");
        assert!(!startup.is_on());
        startup.set(true).unwrap();
        assert!(startup.is_on());
        let command = r#""C:\My Games\tv-launcher.exe" --background"#;
        assert_eq!(read(&startup.name).as_deref(), Some(command));
        for _ in 0..2 {
            startup.set(false).unwrap();
            assert!(!startup.is_on());
        }
        assert_eq!(read(&startup.name), None);
    }

    #[test]
    fn another_path_is_off() {
        let Entry(startup) = &Entry::new("moved");
        startup.set(true).unwrap();
        let moved = Startup::new(&startup.name, Path::new(r"D:\tv-launcher.exe"));
        assert!(!moved.is_on());
        moved.set(true).unwrap();
        assert!(moved.is_on() && !startup.is_on());
    }

    #[test]
    fn windows_can_turn_it_off() {
        let Entry(startup) = &Entry::new("off");
        startup.set(true).unwrap();
        turn_off_in_windows(&startup.name);
        assert!(!startup.is_on());
        // The user turns it on again in the launcher.
        startup.set(true).unwrap();
        assert!(startup.is_on());
    }
}
