use std::path::Path;
use std::time::{Duration, Instant};
use std::{fs, thread};

/// Windows lets go of an executable some 5 ms after its process ended, while no process has it, and says of it
/// `ERROR_ACCESS_DENIED` until then. As long as Go's `testing` waits for the same.
const LET_GO_MAX: Duration = Duration::from_secs(2);
const PAUSE: Duration = Duration::from_millis(1);

/// Takes away a folder that is there, with all in it, an executable that just ran too.
#[expect(
    clippy::disallowed_methods,
    reason = "it is what the others are to call"
)]
pub fn remove_folder(folder: &Path) {
    const ERROR_ACCESS_DENIED: i32 = 5;
    let start = Instant::now();
    while let Err(error) = fs::remove_dir_all(folder) {
        let is_held = cfg!(windows) && error.raw_os_error() == Some(ERROR_ACCESS_DENIED);
        assert!(
            is_held && start.elapsed() < LET_GO_MAX,
            "{} is not taken away: {error}",
            folder.display()
        );
        thread::sleep(PAUSE);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::process::{Command, Stdio};
    use std::{env, fs, thread};

    use super::{Duration, remove_folder};

    #[test]
    fn an_executable_that_ends_meanwhile_is_taken_away() {
        let folder = env::temp_dir().join(format!("hype-remove-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let program = folder.join("sort.exe");
        // It reads its input to the end.
        fs::copy(r"C:\Windows\System32\sort.exe", &program).unwrap();
        let mut child = Command::new(&program)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(50));
                child.stdin.take();
                child.wait().unwrap();
            });
            assert!(fs::remove_file(&program).is_err());
            remove_folder(&folder);
        });
        assert!(!folder.exists());
    }
}
