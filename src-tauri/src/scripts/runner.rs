//! Runs a script with a time limit and a cap on what it prints.
//!
//! - The script's standard output and standard error go into one pipe, so
//!   they keep their order. The first `cap` bytes are kept; the rest is
//!   read and dropped, so a chatty script never blocks on a full pipe.
//! - The script runs in a process tree of its own: a new process group on
//!   Unix, a Job Object on Windows (the process starts suspended and is
//!   added to the job before it runs, so nothing it starts can slip out).
//!   When the time limit passes, the whole tree is killed (`SIGKILL` to the
//!   group; `TerminateJobObject`). Processes that leave the tree themselves
//!   (`setsid`, a job breakaway) are out of reach.
//! - A script that ends normally may leave processes behind on purpose
//!   (`nohup … &`); they are not killed. If they keep the pipe open,
//!   reading stops `OUTPUT_GRACE` after the script ended; the reading thread
//!   stays until they close it (it drops what it reads) and the report says
//!   so (`output_left_open`), so the caller can log it.
//! - Standard input is empty, and the working folder is the script folder.
//! - The script gets no other open file of ratelrun's: Rust opens its own
//!   files close-on-exec, and on Unix every other descriptor above standard
//!   error is marked close-on-exec just before the script starts (libraries
//!   may open files without it). Windows only passes handles marked
//!   inheritable, which ratelrun never creates.
//! - The script inherits ratelrun's environment (`PATH`, `HOME`, the
//!   locale), as a script started from a terminal would. Started from the
//!   Dock or Finder, that `PATH` is the system's short default.
//! - The script keeps running if ratelrun quits while it runs.
//! - A script that ends on its own just as the time limit passes is
//!   reported as it ended, not as timed out: the status is checked once
//!   more before the kill, and the kill is judged from the real status.

use std::{
    io::{self, Read},
    path::Path,
    process::{Command, Stdio},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use super::launch::Launch;

#[cfg(unix)]
#[path = "tree_unix.rs"]
mod tree;
#[cfg(windows)]
#[path = "tree_windows.rs"]
mod tree;

#[cfg(windows)]
pub use tree::system_folder;

/// How often the script is checked for having ended.
const POLL: Duration = Duration::from_millis(20);
/// How long output is still read after the script ended or was killed.
const OUTPUT_GRACE: Duration = Duration::from_millis(300);
const READ_CHUNK: usize = 8 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Report {
    /// `None` when the script was killed (time limit or a signal).
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    /// The first `cap` bytes of output, decoded as UTF-8 (invalid bytes
    /// become U+FFFD).
    pub output: String,
    /// More was printed than `cap` bytes.
    pub truncated: bool,
    /// Something the script left running still holds its output open.
    pub output_left_open: bool,
}

impl Report {
    pub fn succeeded(&self) -> bool {
        !self.timed_out && self.exit_code == Some(0)
    }
}

/// Starts `launch` in `folder` and waits for it, at most `timeout`. An
/// error means it could not be started at all.
pub fn run(launch: &Launch, folder: &Path, timeout: Duration, cap: usize) -> io::Result<Report> {
    let (reader, writer) = io::pipe()?;
    let mut command = Command::new(&launch.program);
    command
        .args(&launch.args)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer);
    tree::prepare(&mut command);
    #[cfg(unix)]
    close_other_files_on_exec(&mut command);
    let spawned = command.spawn();
    // Our copies of the pipe's write end live in `command`; closing them
    // lets the reader see the end once the script's copies close.
    drop(command);
    let mut child = spawned?;
    let tree = match tree::adopt(&child) {
        Ok(tree) => tree,
        Err(error) => {
            // Best effort: the script never ran (it is suspended on Windows).
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let capture = match Capture::start(reader, cap) {
        Ok(capture) => capture,
        Err(error) => {
            tree.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= deadline => break stop(&mut child, &tree),
            Ok(None) => thread::sleep(POLL),
            Err(error) => {
                tree.kill();
                let _ = child.wait();
                return Err(error);
            }
        }
    };
    let (mut output, truncated, output_left_open) = capture.finish(OUTPUT_GRACE);
    if truncated {
        drop_partial_character(&mut output);
    }
    Ok(Report {
        exit_code: status.and_then(|status| status.code()),
        timed_out: status.is_none(),
        output: String::from_utf8_lossy(&output).into_owned(),
        truncated,
        output_left_open,
    })
}

/// The time limit passed: kills the tree unless the script ended just now.
/// `None` when it was killed, else the status it ended with by itself.
fn stop(child: &mut std::process::Child, tree: &tree::Tree) -> Option<std::process::ExitStatus> {
    if let Ok(Some(status)) = child.try_wait() {
        return Some(status);
    }
    tree.kill();
    // Reaps the script; the kill makes this return at once.
    match child.wait() {
        Ok(status) if !tree::ended_by_kill(&status) => Some(status),
        Ok(_) | Err(_) => None,
    }
}

/// Unix: marks every descriptor above standard error close-on-exec in the
/// child, just before `exec`. Marking rather than closing keeps the pipe the
/// standard library uses to report a failed `exec`.
#[cfg(unix)]
fn close_other_files_on_exec(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    /// Descriptors looked at, at most, whatever the limit says.
    const MAX_DESCRIPTORS: libc::c_int = 65_536;
    const FIRST_OTHER: libc::c_int = 3;
    // SAFETY: getdtablesize has no preconditions.
    let limit = unsafe { libc::getdtablesize() }.clamp(FIRST_OTHER, MAX_DESCRIPTORS);
    // SAFETY: the closure runs in the child between fork and exec and only
    // calls fcntl, which is async-signal-safe; it allocates nothing.
    unsafe {
        command.pre_exec(move || {
            for descriptor in FIRST_OTHER..limit {
                let flags = libc::fcntl(descriptor, libc::F_GETFD);
                if flags >= 0 && flags & libc::FD_CLOEXEC == 0 {
                    libc::fcntl(descriptor, libc::F_SETFD, flags | libc::FD_CLOEXEC);
                }
            }
            Ok(())
        });
    }
}

/// Cuts a UTF-8 character the cap split in two, so the kept output does
/// not end in a replacement character it never printed.
fn drop_partial_character(bytes: &mut Vec<u8>) {
    const MAX_CHARACTER_BYTES: usize = 4;
    let tail_start = bytes.len().saturating_sub(MAX_CHARACTER_BYTES - 1);
    let Some(lead) = (tail_start..bytes.len())
        .rev()
        .find(|&index| bytes[index] & 0b1100_0000 != 0b1000_0000)
    else {
        return;
    };
    let needed = match bytes[lead] {
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1,
    };
    if bytes.len() - lead < needed {
        bytes.truncate(lead);
    }
}

#[derive(Default)]
struct Captured {
    bytes: Vec<u8>,
    truncated: bool,
    /// The caller took the bytes; later output is dropped.
    taken: bool,
}

/// Reads the pipe on a thread of its own.
struct Capture {
    shared: Arc<Mutex<Captured>>,
    done: mpsc::Receiver<()>,
}

impl Capture {
    fn start(mut reader: io::PipeReader, cap: usize) -> io::Result<Self> {
        let shared = Arc::new(Mutex::new(Captured::default()));
        let (signal, done) = mpsc::channel();
        let sink = Arc::clone(&shared);
        thread::Builder::new()
            .name("ratelrun-script-output".into())
            .spawn(move || {
                let mut chunk = [0u8; READ_CHUNK];
                loop {
                    let read = match reader.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(read) => read,
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    };
                    let mut captured = lock(&sink);
                    if captured.taken {
                        continue;
                    }
                    let room = cap.saturating_sub(captured.bytes.len());
                    let kept = read.min(room);
                    captured.bytes.extend_from_slice(&chunk[..kept]);
                    if kept < read {
                        captured.truncated = true;
                    }
                }
                // The receiver may be gone; nothing to tell then.
                let _ = signal.send(());
            })?;
        Ok(Self { shared, done })
    }

    /// The bytes read so far and whether there were more, after waiting
    /// up to `grace` for the end of the output; and whether the output is
    /// still open (the reading thread then stays until it closes).
    fn finish(self, grace: Duration) -> (Vec<u8>, bool, bool) {
        // A timeout means something still holds the pipe open; what was
        // read is kept.
        let left_open = self.done.recv_timeout(grace).is_err();
        let mut captured = lock(&self.shared);
        captured.taken = true;
        (
            std::mem::take(&mut captured.bytes),
            captured.truncated,
            left_open,
        )
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(all(test, unix))]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

    use super::*;

    fn script(folder: &Path, name: &str, body: &str) -> Launch {
        let path = folder.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        Launch {
            program: path,
            args: Vec::new(),
        }
    }

    fn alive(pid: i32) -> bool {
        // SAFETY: signal 0 only checks that the process exists.
        unsafe { libc::kill(pid, 0) == 0 }
    }

    #[test]
    fn reports_output_and_exit_code() {
        let folder = tempfile::tempdir().unwrap();
        let mut launch = script(
            folder.path(),
            "hello.sh",
            "echo \"out $1\"; echo err >&2; pwd; exit 3",
        );
        launch.args.push("a b; $(touch injected)".into());
        let report = run(&launch, folder.path(), Duration::from_secs(10), 1024).unwrap();
        assert_eq!(report.exit_code, Some(3));
        assert!(!report.timed_out);
        assert!(!report.succeeded());
        let canonical: PathBuf = folder.path().canonicalize().unwrap();
        assert_eq!(
            report.output,
            format!("out a b; $(touch injected)\nerr\n{}\n", canonical.display())
        );
        assert!(!report.truncated);
        assert!(!folder.path().join("injected").exists());
    }

    #[test]
    fn the_time_limit_kills_the_whole_process_group() {
        let folder = tempfile::tempdir().unwrap();
        let pid_file = folder.path().join("background.pid");
        // A background child and a foreground sleep: both must die.
        let launch = script(
            folder.path(),
            "slow.sh",
            &format!(
                "sleep 30 &\necho $! > '{}'\necho started\nsleep 30",
                pid_file.display()
            ),
        );
        let started = Instant::now();
        let report = run(&launch, folder.path(), Duration::from_millis(700), 1024).unwrap();
        let took = started.elapsed();
        assert!(report.timed_out);
        assert_eq!(report.exit_code, None);
        assert_eq!(report.output, "started\n");
        assert!(took < Duration::from_secs(5), "took {took:?}");
        let background: i32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // Killed with the group; give the kernel a moment to reap it.
        let deadline = Instant::now() + Duration::from_secs(2);
        while alive(background) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!alive(background), "the background sleep survived");
    }

    #[test]
    fn output_is_capped_and_the_script_is_not_blocked() {
        let folder = tempfile::tempdir().unwrap();
        // About 1 MB, far more than a pipe buffer holds.
        let launch = script(
            folder.path(),
            "chatty.sh",
            "i=0; while [ $i -lt 16384 ]; do echo 0123456789012345678901234567890123456789012345678901234567890123; i=$((i+1)); done",
        );
        let report = run(&launch, folder.path(), Duration::from_secs(20), 64 * 1024).unwrap();
        assert_eq!(report.exit_code, Some(0));
        assert!(report.succeeded());
        assert!(report.truncated);
        assert_eq!(report.output.len(), 64 * 1024);
    }

    #[test]
    fn invalid_utf8_is_replaced_not_fatal() {
        let folder = tempfile::tempdir().unwrap();
        let launch = script(folder.path(), "bytes.sh", "printf 'a\\377b'");
        let report = run(&launch, folder.path(), Duration::from_secs(10), 1024).unwrap();
        assert_eq!(report.output, "a\u{fffd}b");
    }

    #[test]
    fn a_background_process_holding_the_pipe_does_not_hold_the_answer() {
        let folder = tempfile::tempdir().unwrap();
        let pid_file = folder.path().join("left.pid");
        let launch = script(
            folder.path(),
            "leaves.sh",
            &format!("sleep 5 &\necho $! > '{}'\necho done", pid_file.display()),
        );
        let started = Instant::now();
        let report = run(&launch, folder.path(), Duration::from_secs(10), 1024).unwrap();
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_eq!(report.exit_code, Some(0));
        assert_eq!(report.output, "done\n");
        // Left running on purpose; clean it up.
        let pid: i32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // SAFETY: a plain signal to the test's own child.
        unsafe { libc::kill(pid, libc::SIGKILL) };
    }

    #[test]
    fn a_cut_character_is_dropped_from_the_end() {
        let mut cut = "a한".as_bytes()[..3].to_vec();
        drop_partial_character(&mut cut);
        assert_eq!(cut, b"a");
        let mut whole = "a한".as_bytes().to_vec();
        drop_partial_character(&mut whole);
        assert_eq!(whole, "a한".as_bytes());
        let mut emoji = "😀".as_bytes()[..3].to_vec();
        drop_partial_character(&mut emoji);
        assert!(emoji.is_empty());
        let mut ascii = b"abc".to_vec();
        drop_partial_character(&mut ascii);
        assert_eq!(ascii, b"abc");
        // Through a run: 3-byte characters past a cap that splits one.
        let folder = tempfile::tempdir().unwrap();
        let launch = script(folder.path(), "korean.sh", "printf '가나다라'");
        let report = run(&launch, folder.path(), Duration::from_secs(10), 7).unwrap();
        assert!(report.truncated);
        assert_eq!(report.output, "가나");
    }

    #[test]
    fn a_script_that_ends_at_the_limit_is_not_called_timed_out() {
        let folder = tempfile::tempdir().unwrap();
        let launch = script(folder.path(), "quick.sh", "exit 4");
        let mut child = Command::new(&launch.program).spawn().unwrap();
        let tree = tree::adopt(&child).unwrap();
        // It has ended (maybe not yet reaped) when the limit passes.
        thread::sleep(Duration::from_millis(200));
        let status = stop(&mut child, &tree).expect("ended by itself");
        assert_eq!(status.code(), Some(4));
    }

    #[test]
    fn a_left_open_output_is_reported() {
        let folder = tempfile::tempdir().unwrap();
        let pid_file = folder.path().join("left.pid");
        let launch = script(
            folder.path(),
            "leaves.sh",
            &format!("sleep 5 &\necho $! > '{}'", pid_file.display()),
        );
        let report = run(&launch, folder.path(), Duration::from_secs(10), 1024).unwrap();
        assert!(report.output_left_open);
        let pid: i32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // SAFETY: a plain signal to the test's own child.
        unsafe { libc::kill(pid, libc::SIGKILL) };
        let closed = script(folder.path(), "closed.sh", "echo hi");
        let report = run(&closed, folder.path(), Duration::from_secs(10), 1024).unwrap();
        assert!(!report.output_left_open);
    }

    #[test]
    fn the_script_gets_no_other_open_file() {
        let folder = tempfile::tempdir().unwrap();
        // An inheritable descriptor, as a library might leave one.
        let file = fs::File::create(folder.path().join("private.db")).unwrap();
        use std::os::fd::AsRawFd;
        let descriptor = file.as_raw_fd();
        // SAFETY: clears close-on-exec on a descriptor this test owns.
        unsafe { libc::fcntl(descriptor, libc::F_SETFD, 0) };
        let launch = script(
            folder.path(),
            "peek.sh",
            &format!("if [ -e /dev/fd/{descriptor} ]; then echo open; else echo closed; fi"),
        );
        let report = run(&launch, folder.path(), Duration::from_secs(10), 1024).unwrap();
        assert_eq!(report.output, "closed\n");
    }

    #[test]
    fn a_program_that_cannot_start_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let launch = Launch {
            program: folder.path().join("missing.sh"),
            args: Vec::new(),
        };
        assert!(run(&launch, folder.path(), Duration::from_secs(1), 1024).is_err());
    }
}
