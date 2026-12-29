use std::fs::{self, File};
use std::path::{Path, PathBuf};

use crate::remove_folder::remove_folder;

/// Where a test process writes its folders, each at one path run after run, so what a failed
/// test left can be looked at. The process has it alone: another run from the same checkout
/// waits until this one ends, as each would remove the other's folders.
#[derive(Debug)]
pub struct Scratch {
    root: PathBuf,
    /// Locked while it is open; the system closes it however the process ends.
    _lock: File,
}

impl Scratch {
    /// Takes `root`, a test's `CARGO_TARGET_TMPDIR`, once the process that has it ends. Once a
    /// process: a second call for one root would wait for the first.
    pub fn lock(root: &Path) -> Self {
        fs::create_dir_all(root).unwrap();
        let lock = File::create(root.join(".lock")).unwrap();
        lock.lock().unwrap();
        Self {
            root: root.to_path_buf(),
            _lock: lock,
        }
    }

    /// Where a file lies that a later run finds again.
    pub fn kept(&self, name: &str) -> PathBuf {
        self.root.join("kept").join(name)
    }

    /// A fresh folder with the files given, each by its path in it.
    pub fn folder(&self, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let folder = self.root.join(name);
        if folder.exists() {
            remove_folder(&folder);
        }
        fs::create_dir_all(&folder).unwrap();
        for (file, bytes) in files {
            let path = folder.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        folder
    }
}
