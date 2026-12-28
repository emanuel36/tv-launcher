//! The only way to read and change the file of the settings, as several threads and programs do it.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use tv_core::settings::Settings;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::w;

use crate::files;

/// Nobody has the file for longer than this, in milliseconds.
const WAIT: u32 = 2000;

#[derive(Clone, Debug)]
pub struct SettingsFile {
    path: PathBuf,
    /// Shared with the copies, as any of them may be the one that finds the error.
    was_put_aside: Arc<AtomicBool>,
}

impl SettingsFile {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            was_put_aside: Arc::default(),
        }
    }

    /// Whether the file had an error and was put aside since the last time that this was asked.
    pub fn was_put_aside(&self) -> bool {
        self.was_put_aside.swap(false, Relaxed)
    }

    fn load(&self) -> io::Result<Settings> {
        files::read_or(&self.path, || self.was_put_aside.store(true, Relaxed))
    }

    pub fn read(&self) -> Settings {
        let _turn = Turn::wait();
        self.load().unwrap_or_default()
    }

    /// Changes what is in the file now, and returns the result. If it cannot be read or written,
    /// the file stays as it was.
    pub fn change(&self, change: impl FnOnce(&mut Settings)) -> io::Result<Settings> {
        let _turn = Turn::wait();
        let before = self.load()?;
        let mut settings = before.clone();
        change(&mut settings);
        if settings != before {
            files::save(&self.path, &settings)?;
        }
        Ok(settings)
    }
}

type Change = Box<dyn Fn(&mut Settings)>;

/// Changes that the file does not have yet, as it could not be read or written.
#[derive(Default)]
pub struct Unsaved(Vec<Change>);

impl Unsaved {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn add(&mut self, change: impl Fn(&mut Settings) + 'static) {
        self.0.push(Box::new(change));
    }

    /// Saves every change, and brings what is in the file to `settings`. If that is not possible,
    /// they are only in `settings`.
    pub fn save(&mut self, file: &SettingsFile, settings: &mut Settings) -> io::Result<()> {
        let apply = |it: &mut Settings| self.0.iter().for_each(|change| change(it));
        match file.change(apply) {
            Ok(saved) => *settings = saved,
            Err(error) => {
                apply(settings);
                return Err(error);
            }
        }
        self.0.clear();
        Ok(())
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
    fn a_change_waits_until_it_can_be_saved() {
        let path = std::env::temp_dir().join(format!("tv-unsaved-{}", std::process::id()));
        // It cannot be read as a file.
        std::fs::create_dir(&path).unwrap();
        let file = SettingsFile::new(path.clone());
        let (mut unsaved, mut settings) = (Unsaved::default(), Settings::default());
        unsaved.add(|it| it.sounds = true);
        let failed = unsaved.save(&file, &mut settings).is_err();
        let is_known = settings.sounds;
        std::fs::remove_dir(&path).unwrap();
        // What another program wrote meanwhile stays.
        file.change(|it| it.large_text = true).unwrap();
        unsaved.add(|it| it.reduced = true);
        unsaved.save(&file, &mut settings).unwrap();
        let saved = file.read();
        std::fs::remove_file(path).unwrap();
        assert!(failed && is_known && unsaved.is_empty());
        assert!(saved.sounds && saved.large_text && saved.reduced);
        assert_eq!(saved, settings);
    }

    #[test]
    fn tells_once_of_a_file_with_an_error() {
        let path = std::env::temp_dir().join(format!("tv-typo-{}.json", std::process::id()));
        let file = SettingsFile::new(path.clone());
        // A missing one is only new.
        file.read();
        let is_new = file.was_put_aside();
        std::fs::write(&path, "{ \"hdr\": flase }").unwrap();
        file.clone().read();
        let told = [file.was_put_aside(), file.was_put_aside()];
        std::fs::remove_file(path.with_extension("broken")).unwrap();
        assert!(!is_new);
        assert_eq!(told, [true, false]);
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
