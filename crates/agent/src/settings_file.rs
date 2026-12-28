//! The only way to read and change the file of the settings, as several threads and programs do it.

use std::io;
use std::path::PathBuf;

use tv_core::settings::Settings;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::w;

use crate::files;

/// Nobody has the file for longer than this, in milliseconds.
const WAIT: u32 = 2000;

#[derive(Clone, Debug)]
pub struct SettingsFile(PathBuf);

impl SettingsFile {
    pub fn new(file: PathBuf) -> Self {
        Self(file)
    }

    pub fn read(&self) -> Settings {
        let _turn = Turn::wait();
        files::load(&self.0)
    }

    /// Changes what is in the file now, and returns the result. If it cannot be read or written,
    /// the file stays as it was.
    pub fn change(&self, change: impl FnOnce(&mut Settings)) -> io::Result<Settings> {
        let _turn = Turn::wait();
        let before: Settings = files::read(&self.0)?;
        let mut settings = before.clone();
        change(&mut settings);
        if settings != before {
            files::save(&self.0, &settings)?;
        }
        Ok(settings)
    }
}

/// The turn to use the file, until it is dropped.
struct Turn(Option<HANDLE>);

impl Turn {
    fn wait() -> Self {
        let mutex = unsafe { CreateMutexW(None, false, w!(r"Local\TvLauncherSettings")) };
        let Ok(mutex) = mutex else { return Self(None) };
        let result = unsafe { WaitForSingleObject(mutex, WAIT) };
        if result == WAIT_OBJECT_0 || result == WAIT_ABANDONED {
            return Self(Some(mutex));
        }
        // Better a small risk than a launcher that stops.
        let _ = unsafe { CloseHandle(mutex) };
        Self(None)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(mutex) = self.0 {
            unsafe {
                let _ = ReleaseMutex(mutex);
                let _ = CloseHandle(mutex);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_writers_lose_nothing() {
        let path = std::env::temp_dir().join(format!("tv-settings-{}.json", std::process::id()));
        let file = SettingsFile::new(path.clone());
        std::thread::scope(|scope| {
            for writer in ["a", "b"] {
                let file = file.clone();
                scope.spawn(move || {
                    for number in 0..50 {
                        let id = format!("{writer}{number}");
                        file.change(|it| _ = it.chosen.insert(id, true)).unwrap();
                    }
                });
            }
        });
        let count = file.read().chosen.len();
        std::fs::remove_file(path).unwrap();
        assert_eq!(count, 100);
    }

    #[test]
    fn what_cannot_be_read_is_not_replaced() {
        // A folder is there, but it cannot be read as a file.
        let path = std::env::temp_dir().join(format!("tv-settings-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        let result = SettingsFile::new(path.clone()).change(|it| it.sounds = true);
        std::fs::remove_dir(path).unwrap();
        assert!(result.is_err());
    }
}
