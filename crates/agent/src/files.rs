//! Small files of the launcher, in JSON.

use std::fs;
use std::io;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Reads a file, or starts empty if it is missing. A broken one is kept with another name. It is
/// an error if the file is there and cannot be read now.
pub fn read<T: DeserializeOwned + Default>(file: &Path) -> io::Result<T> {
    read_or(file, || ())
}

/// The same, and calls `is_broken` if the file was put aside.
pub fn read_or<T: DeserializeOwned + Default>(
    file: &Path,
    is_broken: impl FnOnce(),
) -> io::Result<T> {
    let text = match fs::read(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        text => text?,
    };
    Ok(serde_json::from_slice(&text).unwrap_or_else(|_| {
        let _ = fs::rename(file, file.with_extension("broken"));
        is_broken();
        T::default()
    }))
}

/// The same, but starts empty in any case.
pub fn load<T: DeserializeOwned + Default>(file: &Path) -> T {
    read(file).unwrap_or_default()
}

/// Writes to a second file first, so that a crash never leaves half of it.
pub fn save(file: &Path, content: &impl Serialize) -> io::Result<()> {
    let new = file.with_extension("new");
    fs::write(&new, serde_json::to_vec_pretty(content)?)?;
    fs::rename(new, file)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_file_is_kept_aside() {
        let folder = std::env::temp_dir().join(format!("tv-files-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("numbers.json");
        assert!(load::<Vec<u32>>(&file).is_empty());
        save(&file, &[1, 2]).unwrap();
        let saved: Vec<u32> = load(&file);
        fs::write(&file, "{ broken").unwrap();
        let broken: Vec<u32> = load(&file);
        let aside = fs::read_to_string(folder.join("numbers.broken"));
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!((saved, broken), (vec![1, 2], vec![]));
        assert_eq!(aside.unwrap(), "{ broken");
    }
}
