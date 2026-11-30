//! Unix: the script leads a new process group, killed as a whole.

use std::{
    io,
    os::unix::process::{CommandExt, ExitStatusExt},
    process::{Child, Command, ExitStatus},
};

/// Puts the script in a process group of its own (its id is the script's
/// process id), so everything it starts can be killed together.
pub fn prepare(command: &mut Command) {
    command.process_group(0);
}

pub struct Tree {
    group: libc::pid_t,
}

pub fn adopt(child: &Child) -> io::Result<Tree> {
    let group = libc::pid_t::try_from(child.id())
        .map_err(|_| io::Error::other("process id out of range"))?;
    Ok(Tree { group })
}

impl Tree {
    /// Kills every process still in the group. Called before the script
    /// is reaped, so the group id cannot have been reused.
    pub fn kill(&self) {
        // SAFETY: killpg only sends a signal; failure (the group is already
        // gone) is harmless.
        unsafe { libc::killpg(self.group, libc::SIGKILL) };
    }
}

/// Whether `status` is what `Tree::kill` leaves: ended by `SIGKILL`.
pub fn ended_by_kill(status: &ExitStatus) -> bool {
    status.signal() == Some(libc::SIGKILL)
}
