//! Makes helper programs (the built-in model's runtime, a game server started from the IDE)
//! end when Scout IDE ends, however it ends.
//!
//! Stopping them in the exit handler covers a normal close. It does not cover a crash or
//! the process being ended from Task Manager, which would leave a multi-gigabyte model
//! loaded and its port taken. On Windows a job object closes that gap: the system ends
//! every process in the job when the last handle to the job goes away, and the only handle
//! is ours.

use std::process::Child;

/// Tie `child` (and anything it starts) to this app's lifetime. Best effort: if the system
/// refuses, the child simply behaves as before.
#[cfg(windows)]
pub fn tie_to_app_lifetime(child: &Child) {
    use std::os::windows::io::AsRawHandle;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    // Stored as an integer so it can live in a static; never closed on purpose.
    static JOB: OnceLock<usize> = OnceLock::new();

    let job = *JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return 0;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if ok == 0 {
            return 0;
        }
        job as usize
    });

    if job != 0 {
        unsafe {
            AssignProcessToJobObject(job as HANDLE, child.as_raw_handle() as HANDLE);
        }
    }
}

#[cfg(not(windows))]
pub fn tie_to_app_lifetime(_child: &Child) {}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn a_tied_child_still_runs_and_can_be_stopped() {
        let mut child = Command::new("cmd")
            .args(["/C", "ping", "-n", "30", "127.0.0.1"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        tie_to_app_lifetime(&child);
        assert!(child.try_wait().unwrap().is_none(), "the child should still be running");
        child.kill().unwrap();
        child.wait().unwrap();
    }
}
