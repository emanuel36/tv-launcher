//! Puts the launcher in the folder of the programs of the user, and takes it out.

use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface};

use crate::signals::{self, Signal};
use crate::startup::{PROGRAM, Startup};
use crate::system;

/// Everything that the launcher needs.
const FILES: [&str; 2] = [PROGRAM, "tv-ui.exe"];

/// How long the launcher has to end, and the files to be free.
const END: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(100);

type Outcome<T> = Result<T, Box<dyn Error>>;

/// Where the launcher goes. Only the proofs change it.
#[derive(Clone, Debug)]
pub struct Places {
    /// The folder of the launcher.
    pub programs: PathBuf,
    /// The folder of the shortcut.
    pub menu: PathBuf,
    /// The name of the shortcut and of the entry in the registry.
    pub name: String,
}

impl Places {
    pub fn of_user(name: &str) -> Outcome<Self> {
        let folder = |name| std::env::var_os(name).map(PathBuf::from);
        let local = folder("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
        let roaming = folder("APPDATA").ok_or("APPDATA is not set")?;
        Ok(Self {
            programs: local.join("Programs").join(name),
            menu: roaming.join(r"Microsoft\Windows\Start Menu\Programs"),
            name: name.to_owned(),
        })
    }

    pub fn program(&self) -> PathBuf {
        self.programs.join(PROGRAM)
    }

    fn shortcut(&self) -> PathBuf {
        self.menu.join(format!("{}.lnk", self.name))
    }

    fn startup(&self) -> Startup {
        Startup::new(&self.name, &self.program())
    }
}

/// Asks the launcher that is running to end, and waits for it.
pub fn stop() -> Outcome<()> {
    let start = Instant::now();
    signals::send(Signal::Quit);
    while system::is_running() {
        if start.elapsed() > END {
            return Err("the launcher did not end".into());
        }
        sleep(POLL);
    }
    Ok(())
}

/// Copies the launcher from this folder, or updates it. Only the first time it is set to start with
/// Windows, as the user may have changed that since.
pub fn install(from: &Path, places: &Places) -> Outcome<()> {
    for name in FILES {
        if !from.join(name).is_file() {
            return Err(format!("{name} is not in the folder of this program").into());
        }
    }
    let is_first = !places.program().is_file();
    fs::create_dir_all(&places.programs)?;
    // All of them are there before any is replaced.
    let new = |name: &str| places.programs.join(name).with_extension("new");
    for name in FILES {
        fs::copy(from.join(name), new(name))?;
    }
    for name in FILES {
        insist(|| fs::rename(new(name), places.programs.join(name)))?;
    }
    create_shortcut(&places.shortcut(), &places.program())?;
    if is_first {
        places.startup().set(true)?;
    }
    Ok(())
}

/// Removes what `install` made. What the user chose stays, as it is in another folder.
pub fn uninstall(places: &Places) -> Outcome<()> {
    places.startup().set(false)?;
    remove(&places.shortcut())?;
    for name in FILES {
        remove(&places.programs.join(name))?;
    }
    // Anything else in it is not of the launcher, and then it stays.
    let _ = fs::remove_dir(&places.programs);
    Ok(())
}

/// A program cannot delete itself, so a copy of it in the temporary folder does it. Returns whether
/// that was needed.
pub fn leave_to_copy(places: &Places, args: &[String]) -> Outcome<bool> {
    let own = std::env::current_exe()?;
    if own.parent() != Some(places.programs.as_path()) {
        return Ok(false);
    }
    let copy = std::env::temp_dir().join("tv-launcher-uninstall.exe");
    fs::copy(own, &copy)?;
    Command::new(copy).args(args).spawn()?;
    Ok(true)
}

fn remove(file: &Path) -> io::Result<()> {
    insist(|| match fs::remove_file(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        outcome => outcome,
    })
}

/// A program is in use for a moment after it ends.
fn insist(act: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let start = Instant::now();
    loop {
        match act() {
            Err(error)
                if error.kind() == io::ErrorKind::PermissionDenied && start.elapsed() < END =>
            {
                sleep(POLL);
            }
            outcome => return outcome,
        }
    }
}

fn create_shortcut(file: &Path, program: &Path) -> Outcome<()> {
    fs::create_dir_all(file.parent().unwrap_or(Path::new("")))?;
    unsafe {
        // It may be ready already, in another way, which also works.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(program))?;
        if let Some(folder) = program.parent() {
            link.SetWorkingDirectory(&HSTRING::from(folder))?;
        }
        link.cast::<IPersistFile>()?
            .Save(&HSTRING::from(file), true)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::programs;

    /// Folders of the test, which go away with the entry in the registry.
    struct Test {
        root: PathBuf,
        places: Places,
    }

    impl Test {
        fn new(name: &str) -> Self {
            let name = format!("TV Launcher test {name} {}", std::process::id());
            let root = std::env::temp_dir().join(&name);
            fs::create_dir_all(root.join("build")).unwrap();
            let places = Places {
                programs: root.join("Programs").join(&name),
                menu: root.join("menu"),
                name,
            };
            Self { root, places }
        }

        fn build(&self, text: &str) -> PathBuf {
            let folder = self.root.join("build");
            for name in FILES {
                fs::write(folder.join(name), text).unwrap();
            }
            folder
        }

        fn installed(&self) -> Vec<String> {
            let files = fs::read_dir(&self.places.programs).unwrap().flatten();
            let mut files: Vec<_> = files
                .map(|it| it.file_name().into_string().unwrap())
                .collect();
            files.sort();
            files
        }
    }

    impl Drop for Test {
        fn drop(&mut self) {
            let _ = self.places.startup().set(false);
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn copies_both_and_creates_the_shortcut() {
        let test = Test::new("first");
        install(&test.build("one"), &test.places).unwrap();
        assert_eq!(test.installed(), [PROGRAM, "tv-ui.exe"]);
        assert!(test.places.startup().is_on());
        let (program, _) = programs::target(&test.places.shortcut()).unwrap();
        assert_eq!(program, test.places.program());
    }

    #[test]
    fn updating_keeps_the_choice_of_startup() {
        let test = Test::new("update");
        install(&test.build("one"), &test.places).unwrap();
        test.places.startup().set(false).unwrap();
        install(&test.build("two"), &test.places).unwrap();
        assert!(!test.places.startup().is_on());
        assert_eq!(fs::read(test.places.program()).unwrap(), b"two");
        assert_eq!(test.installed().len(), 2);
    }

    #[test]
    fn removes_everything_but_what_is_not_its_own() {
        let test = Test::new("remove");
        install(&test.build("one"), &test.places).unwrap();
        uninstall(&test.places).unwrap();
        assert!(!test.places.programs.exists() && !test.places.shortcut().exists());
        assert!(!test.places.startup().is_on());
        // Again, with nothing to remove.
        uninstall(&test.places).unwrap();
        install(&test.build("one"), &test.places).unwrap();
        fs::write(test.places.programs.join("notes.txt"), "mine").unwrap();
        uninstall(&test.places).unwrap();
        assert_eq!(test.installed(), ["notes.txt"]);
    }

    #[test]
    fn without_the_interface_nothing_changes() {
        let test = Test::new("half");
        let folder = test.build("one");
        fs::remove_file(folder.join("tv-ui.exe")).unwrap();
        assert!(install(&folder, &test.places).is_err());
        assert!(!test.places.programs.exists() && !test.places.menu.exists());
        assert!(!test.places.startup().is_on());
    }
}
