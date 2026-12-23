//! Closes files that the program starting Commander left open.
//!
//! An open file passes from parent to child and would reach a sandboxed
//! command, where it could lead outside the granted folder.

use std::fs;
use std::os::fd::{FromRawFd, OwnedFd, RawFd};

/// Close everything except standard input, output and error. Call this first
/// in `main`, before anything else opens a file or starts a thread.
pub fn close_inherited_files() -> std::io::Result<()> {
    let numbers: Vec<RawFd> = fs::read_dir("/proc/self/fd")?
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .filter(|number| *number > 2)
        .collect();
    for number in numbers {
        // The folder listing above had a file of its own, closed by now.
        if fs::symlink_metadata(format!("/proc/self/fd/{number}")).is_ok() {
            // SAFETY: this runs before any other code in the process, so
            // nothing here owns the file or will use its number again.
            #[allow(unsafe_code)]
            drop(unsafe { OwnedFd::from_raw_fd(number) });
        }
    }
    Ok(())
}
