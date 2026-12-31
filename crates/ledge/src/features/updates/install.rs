//! Replaces the program that runs. Windows lets a running program be renamed, not overwritten.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Tells the new version to wait until the old one has closed.
pub const RESTARTED: &str = "--updated";
const OLD_EXTENSION: &str = "old.exe";

/// Puts the new program in place and starts it. Ledge must close right after.
pub fn install(new: &Path) -> io::Result<()> {
    let running = env::current_exe()?;
    replace(&running, new)?;
    Command::new(&running)
        .arg(RESTARTED)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        // Without the new version running, the old one must be there at the next start.
        .or_else(|error| {
            fs::rename(old_path(&running), &running)?;
            Err(error)
        })
}

/// Deletes the version replaced by the last update. It may still be closing: then the next start
/// does it.
pub fn clean_up() {
    let removed = env::current_exe().and_then(|running| remove(&old_path(&running)));
    if let Err(error) = removed {
        eprintln!("ledge: the previous version is still there: {error}");
    }
}

/// A failure leaves the running program where it was.
fn replace(running: &Path, new: &Path) -> io::Result<()> {
    let old = old_path(running);
    remove(&old)?;
    fs::rename(running, &old)?;
    fs::rename(new, running).or_else(|error| {
        fs::rename(&old, running)?;
        Err(error)
    })
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

fn old_path(running: &Path) -> PathBuf {
    running.with_extension(OLD_EXTENSION)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for each test, deleted at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> io::Result<Self> {
            let path = env::temp_dir().join(format!("ledge-{name}-{}", std::process::id()));
            fs::create_dir_all(&path)?;
            Ok(Self(path))
        }

        fn write(&self, name: &str) -> io::Result<PathBuf> {
            let path = self.0.join(name);
            fs::write(&path, name)?;
            Ok(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            // Windows cleans the temporary folder when this fails.
            let _removed = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_new_program_takes_the_name_of_the_old_one() -> io::Result<()> {
        let folder = Folder::new("replace")?;
        let running = folder.write("ledge.exe")?;
        folder.write("ledge.old.exe")?;
        let new = folder.write("new.exe")?;
        replace(&running, &new)?;
        assert_eq!(fs::read_to_string(&running)?, "new.exe");
        assert_eq!(fs::read_to_string(old_path(&running))?, "ledge.exe");
        assert!(!new.exists());
        Ok(())
    }

    #[test]
    fn a_missing_new_program_changes_nothing() -> io::Result<()> {
        let folder = Folder::new("missing")?;
        let running = folder.write("ledge.exe")?;
        assert!(replace(&running, &folder.0.join("new.exe")).is_err());
        assert_eq!(fs::read_to_string(&running)?, "ledge.exe");
        Ok(())
    }
}
