//! Looks through folders directly, for a PC without an index.

use std::{collections::VecDeque, fs, path::PathBuf, time::Instant};

use super::{FileKind, FoundFile};

/// Goes through the folders nearest to `roots` first, until `deadline`. Unreadable folders are
/// skipped, and links are not followed because they can form a loop.
pub(super) fn search(
    roots: Vec<PathBuf>,
    words: &[String],
    max_results: usize,
    deadline: Instant,
) -> Vec<FoundFile> {
    let mut found = Vec::new();
    let mut folders = VecDeque::from(roots);
    while let Some(folder) = folders.pop_front() {
        let Ok(entries) = fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            if found.len() >= max_results || Instant::now() >= deadline {
                return found;
            }
            let kind = match entry.file_type() {
                Ok(kind) if kind.is_dir() => FileKind::Folder,
                Ok(kind) if kind.is_file() => FileKind::File,
                _ => continue,
            };
            let path = entry.path();
            if kind == FileKind::Folder {
                folders.push_back(path.clone());
            }
            if contains_all(&entry.file_name().to_string_lossy(), words) {
                found.push(FoundFile { path, kind });
            }
        }
    }
    found
}

fn contains_all(name: &str, words: &[String]) -> bool {
    let name = name.to_lowercase();
    words.iter().all(|word| name.contains(word))
}

#[cfg(test)]
mod tests {
    use std::{io, path::Path, time::Duration};

    use super::*;

    /// A folder of the tests, deleted on drop.
    struct Folder(PathBuf);

    impl Folder {
        fn create() -> io::Result<Self> {
            let root = std::env::temp_dir().join(format!("ledge-scan-{}", std::process::id()));
            fs::create_dir_all(root.join("deep").join("Report folder"))?;
            fs::write(root.join("deep").join("Annual REPORT 2024.txt"), "")?;
            fs::write(root.join("other.txt"), "")?;
            Ok(Self(root))
        }

        fn search(&self, words: &[&str], max_results: usize, time: Duration) -> Vec<FoundFile> {
            let words: Vec<String> = words.iter().map(ToString::to_string).collect();
            let deadline = Instant::now() + time;
            search(vec![self.0.clone()], &words, max_results, deadline)
        }

        fn path(&self, relative: &str) -> PathBuf {
            self.0.join(Path::new(relative))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            if let Err(error) = fs::remove_dir_all(&self.0) {
                eprintln!("cannot delete {}: {error}", self.0.display());
            }
        }
    }

    #[test]
    fn scan_matches_every_word_within_its_limits() -> io::Result<()> {
        const TIME: Duration = Duration::from_secs(5);
        let folder = Folder::create()?;
        let file = FoundFile {
            path: folder.path(r"deep\Annual REPORT 2024.txt"),
            kind: FileKind::File,
        };
        assert_eq!(folder.search(&["2024", "report"], 10, TIME), [file]);
        let reports = folder.search(&["report"], 10, TIME);
        assert_eq!(reports.len(), 2);
        assert!(reports.iter().any(|found| found.kind == FileKind::Folder));
        assert_eq!(folder.search(&["report"], 1, TIME).len(), 1);
        assert_eq!(folder.search(&["report"], 10, Duration::ZERO), []);
        Ok(())
    }
}
