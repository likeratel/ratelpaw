//! Windows: the script runs in a Job Object, terminated as a whole.
//!
//! The process is created suspended and added to the job before its first
//! thread is resumed, so every process it starts belongs to the job too.
//! The job does not kill on close: processes a script leaves running on
//! purpose survive it, as on Unix.

use std::{
    io,
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::PathBuf,
    process::{Child, Command, ExitStatus},
};

use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
        },
        JobObjects::{AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject},
        SystemInformation::GetSystemDirectoryW,
        Threading::{
            OpenThread, ResumeThread, CREATE_NO_WINDOW, CREATE_SUSPENDED, THREAD_SUSPEND_RESUME,
        },
    },
};

/// Exit code of processes ended by the time limit: unlikely to be one a
/// script returns itself, so the kill can be told from a normal end.
const KILLED_EXIT_CODE: u32 = 0x5254_4C4B;
/// `ResumeThread` failed.
const RESUME_FAILED: u32 = u32::MAX;
const MAX_PATH_UNITS: usize = 260;

/// Starts the script suspended and without a console window.
pub fn prepare(command: &mut Command) {
    command.creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW);
}

pub struct Tree {
    job: HANDLE,
}

impl Drop for Tree {
    fn drop(&mut self) {
        // SAFETY: `job` is a handle this value owns.
        unsafe { CloseHandle(self.job) };
    }
}

/// Puts the suspended `child` into a new job, then lets it run.
pub fn adopt(child: &Child) -> io::Result<Tree> {
    // SAFETY: no security attributes and no name: a private job.
    let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }
    let tree = Tree { job };
    // SAFETY: both handles are valid; the child's is owned by `child`.
    if unsafe { AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE) } == 0 {
        return Err(io::Error::last_os_error());
    }
    resume_threads(child.id())?;
    Ok(tree)
}

impl Tree {
    pub fn kill(&self) {
        // SAFETY: `job` is valid; failure (already empty) is harmless.
        unsafe { TerminateJobObject(self.job, KILLED_EXIT_CODE) };
    }
}

/// Whether `status` is what `Tree::kill` leaves.
pub fn ended_by_kill(status: &ExitStatus) -> bool {
    status.code() == Some(KILLED_EXIT_CODE as i32)
}

/// Resumes the threads of the suspended process `process_id` (just its
/// first one, as it has not run yet).
fn resume_threads(process_id: u32) -> io::Result<()> {
    // SAFETY: a snapshot of all threads; closed below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let mut entry = THREADENTRY32 {
        dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
        // SAFETY: THREADENTRY32 holds only integers, for which all zero
        // bytes are a valid value.
        ..unsafe { std::mem::zeroed() }
    };
    let mut resumed = 0usize;
    // SAFETY: `entry` is a properly sized THREADENTRY32 for every call.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == process_id {
            // SAFETY: a thread id from the snapshot; the handle is closed.
            unsafe {
                let thread = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
                if !thread.is_null() {
                    if ResumeThread(thread) != RESUME_FAILED {
                        resumed += 1;
                    }
                    CloseHandle(thread);
                }
            }
        }
        // SAFETY: as above.
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: the snapshot handle from above.
    unsafe { CloseHandle(snapshot) };
    if resumed == 0 {
        return Err(io::Error::other("the script's thread could not be resumed"));
    }
    Ok(())
}

/// `System32`, from the system (not from an environment variable).
pub fn system_folder() -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    let mut buffer = vec![0u16; MAX_PATH_UNITS];
    // SAFETY: the buffer holds `len` UTF-16 units.
    let written = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
    let written = written as usize;
    if written == 0 || written >= buffer.len() {
        return PathBuf::from("C:\\Windows\\System32");
    }
    PathBuf::from(std::ffi::OsString::from_wide(&buffer[..written]))
}
