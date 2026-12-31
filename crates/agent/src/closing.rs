//! Asks a game to close, sees whether it asks something back, and ends it if the user wants to.

use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{IsHungAppWindow, PostMessageW, WM_CLOSE};

use crate::foreground::{main_window, size_on_screen, windows_of};
use crate::processes::{end_if_inside, pids_in_folder};

/// Smaller windows have nothing for the user to read.
const SMALLEST_QUESTION: i32 = 200;
/// How long the processes that Windows did not allow ending have to be gone anyway.
const TIME_TO_END: Duration = Duration::from_millis(500);

/// Windows does not allow ending the game.
#[derive(Debug, PartialEq, Eq)]
pub struct Denied;

/// A game that was asked to close.
pub struct Closing {
    main: Option<HWND>,
    /// The windows that it had when it was asked.
    before: Vec<isize>,
}

impl Closing {
    /// Asks the main window of the game to close, as its X button does.
    pub fn ask(pids: &[u32]) -> Self {
        let main = main_window(pids);
        let before = windows_of(pids);
        if let Some(main) = main {
            // If it closed meanwhile, there is nothing left to ask.
            let _ = unsafe { PostMessageW(Some(main), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        Self {
            main,
            before: before.iter().map(|window| window.0 as isize).collect(),
        }
    }

    /// The window where the game asks something, such as whether to save.
    pub fn question(&self, pids: &[u32]) -> Option<HWND> {
        windows_of(pids)
            .into_iter()
            .find(|window| is_question(&self.before, window.0 as isize, size_on_screen(*window).0))
    }

    /// Whether the game stopped answering Windows.
    pub fn is_frozen(&self) -> bool {
        self.main
            .is_some_and(|window| unsafe { IsHungAppWindow(window) }.as_bool())
    }
}

fn is_question(before: &[isize], window: isize, (width, height): (i32, i32)) -> bool {
    !before.contains(&window) && width >= SMALLEST_QUESTION && height >= SMALLEST_QUESTION
}

/// Ends every process of the game in this folder, without saving anything.
pub fn force(folder: &Path) -> Result<(), Denied> {
    let pids = pids_in_folder(folder).map_err(|_| Denied)?;
    // Goes through all of them, as ending one may take others along.
    let refused: Vec<u32> = pids
        .into_iter()
        .filter(|pid| !end_if_inside(*pid, folder))
        .collect();
    let start = Instant::now();
    loop {
        let left = pids_in_folder(folder).map_err(|_| Denied)?;
        if !refused.iter().any(|pid| left.contains(pid)) {
            return Ok(());
        }
        if start.elapsed() >= TIME_TO_END {
            return Err(Denied);
        }
        sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;
    use crate::processes::real_path;

    #[test]
    fn a_new_window_is_a_question() {
        assert!(is_question(&[1, 2], 3, (200, 200)));
        assert!(!is_question(&[1, 2], 2, (200, 200)));
        assert!(!is_question(&[1, 2], 3, (199, 200)));
        assert!(!is_question(&[1, 2], 3, (200, 199)));
    }

    #[test]
    fn force_ends_every_process_of_the_folder() {
        let folder = std::env::temp_dir().join(format!("tv-force-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("bin")).unwrap();
        let system = std::env::var_os("SystemRoot").unwrap();
        let ping = Path::new(&system).join(r"System32\ping.exe");
        let copies = [folder.join("one.exe"), folder.join(r"bin\two.exe")];
        let mut games = copies.clone().map(|copy| {
            std::fs::copy(&ping, &copy).unwrap();
            let mut game = Command::new(copy);
            game.args(["-n", "60", "127.0.0.1"]).stdout(Stdio::null());
            game.spawn().unwrap()
        });
        let real = real_path(&folder);
        assert_eq!(pids_in_folder(&real).unwrap().len(), 2);
        assert_eq!(force(&real), Ok(()));
        for game in &mut games {
            assert_eq!(game.wait().unwrap().code(), Some(1));
        }
        // Nothing left to end.
        assert_eq!(force(&real), Ok(()));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
