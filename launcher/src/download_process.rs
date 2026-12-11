//! Only owns processes spawned for this download; never finds or kills Steam.
use anyhow::{Context, Result};
use std::process::{Child, Command};

pub struct OwnedProcess {
    pub child: Child,
    #[cfg(windows)]
    _job: Job,
}
impl OwnedProcess {
    pub fn spawn(command: &mut Command) -> Result<Self> {
        let mut child = command
            .spawn()
            .context("Could not start the Steam downloader")?;
        #[cfg(windows)]
        let job = match Job::attach(&child) {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };
        Ok(Self {
            child,
            #[cfg(windows)]
            _job: job,
        })
    }
    pub fn activity(&self) -> Option<(u64, u64)> {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            let mut io = IoCounters::default();
            if unsafe { GetProcessIoCounters(self.child.as_raw_handle(), &mut io) } != 0 {
                return Some((io.read_bytes, io.write_bytes));
            }
        }
        None
    }
}
impl Drop for OwnedProcess {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[cfg(windows)]
#[derive(Default)]
#[repr(C)]
struct IoCounters {
    reads: u64,
    writes: u64,
    other: u64,
    read_bytes: u64,
    write_bytes: u64,
    other_bytes: u64,
}
#[cfg(windows)]
#[derive(Default)]
#[repr(C)]
struct BasicLimits {
    process_time: i64,
    job_time: i64,
    flags: u32,
    minimum_working_set: usize,
    maximum_working_set: usize,
    active_processes: u32,
    affinity: usize,
    priority: u32,
    scheduling: u32,
}
#[cfg(windows)]
#[derive(Default)]
#[repr(C)]
struct ExtendedLimits {
    basic: BasicLimits,
    io: IoCounters,
    process_memory: usize,
    job_memory: usize,
    peak_process_memory: usize,
    peak_job_memory: usize,
}
#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(
        attributes: *mut std::ffi::c_void,
        name: *const u16,
    ) -> *mut std::ffi::c_void;
    fn SetInformationJobObject(
        job: *mut std::ffi::c_void,
        class: i32,
        info: *const std::ffi::c_void,
        length: u32,
    ) -> i32;
    fn AssignProcessToJobObject(job: *mut std::ffi::c_void, process: *mut std::ffi::c_void) -> i32;
    fn GetProcessIoCounters(process: *mut std::ffi::c_void, io: *mut IoCounters) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}
#[cfg(windows)]
struct Job(*mut std::ffi::c_void);
#[cfg(windows)]
impl Job {
    fn attach(child: &Child) -> Result<Self> {
        use std::os::windows::io::AsRawHandle;
        let job = Self(unsafe { CreateJobObjectW(std::ptr::null_mut(), std::ptr::null()) });
        anyhow::ensure!(
            !job.0.is_null(),
            "Could not create download process ownership"
        );
        let mut limits = ExtendedLimits::default();
        limits.basic.flags = 0x2000; // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        let configured = unsafe {
            SetInformationJobObject(
                job.0,
                9,
                (&limits as *const ExtendedLimits).cast(),
                std::mem::size_of::<ExtendedLimits>() as u32,
            )
        };
        anyhow::ensure!(
            configured != 0,
            "Could not configure download process ownership"
        );
        anyhow::ensure!(
            unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) } != 0,
            "Could not own the download process. Close this attempt and try again."
        );
        Ok(job)
    }
}
#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dropping_owned_process_stops_only_that_child() {
        #[cfg(windows)]
        let mut command = {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-Command", "Start-Sleep -Seconds 60"]);
            c
        };
        #[cfg(not(windows))]
        let mut command = {
            let mut c = Command::new("sleep");
            c.arg("60");
            c
        };
        let mut owned = OwnedProcess::spawn(crate::backend::hidden(&mut command)).unwrap();
        let id = owned.child.id();
        assert!(owned.child.try_wait().unwrap().is_none());
        // Holding another handle lets us verify the process has actually exited.
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn OpenProcess(access: u32, inherit: i32, id: u32) -> *mut std::ffi::c_void;
                fn WaitForSingleObject(handle: *mut std::ffi::c_void, timeout: u32) -> u32;
            }
            let handle = unsafe { OpenProcess(0x100000, 0, id) };
            assert!(!handle.is_null());
            drop(owned);
            assert_eq!(unsafe { WaitForSingleObject(handle, 3000) }, 0);
            unsafe {
                CloseHandle(handle);
            }
        }
        #[cfg(not(windows))]
        {
            drop(owned);
            assert!(!std::path::Path::new(&format!("/proc/{id}")).exists());
        }
    }
}
