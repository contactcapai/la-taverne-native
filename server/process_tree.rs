//! Own the complete helper tree, including extractor-created JS workers.
use std::io;
use tokio::process::{Child, Command};

pub fn configure(command: &mut Command) {
    command.kill_on_drop(true);
    #[cfg(windows)]
    {
        command.creation_flags(0x08000000 | 0x00000200);
    }
    #[cfg(unix)]
    {
        command.process_group(0);
    }
}

#[cfg(windows)]
pub struct ProcessTree(windows_sys::Win32::Foundation::HANDLE);
#[cfg(windows)]
// Windows job handles are kernel objects with no thread affinity.
unsafe impl Send for ProcessTree {}
#[cfg(windows)]
impl ProcessTree {
    pub fn attach(child: &Child) -> io::Result<Self> {
        use windows_sys::Win32::{Foundation::CloseHandle, System::JobObjects::*};
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &limits as *const _ as *const _,
                std::mem::size_of_val(&limits) as u32,
            ) == 0
            {
                let e = io::Error::last_os_error();
                CloseHandle(job);
                return Err(e);
            }
            let Some(handle) = child.raw_handle() else {
                CloseHandle(job);
                return Err(io::Error::other("Process handle unavailable"));
            };
            if AssignProcessToJobObject(job, handle as _) == 0 {
                let e = io::Error::last_os_error();
                CloseHandle(job);
                return Err(e);
            }
            Ok(Self(job))
        }
    }
}
#[cfg(windows)]
impl Drop for ProcessTree {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(unix)]
pub struct ProcessTree(u32);
#[cfg(unix)]
impl ProcessTree {
    pub fn attach(child: &Child) -> io::Result<Self> {
        child
            .id()
            .map(Self)
            .ok_or_else(|| io::Error::other("Process id unavailable"))
    }
}
#[cfg(unix)]
impl Drop for ProcessTree {
    fn drop(&mut self) {
        unsafe {
            libc::kill(-(self.0 as i32), libc::SIGKILL);
        }
    }
}

#[cfg(not(any(windows, unix)))]
pub struct ProcessTree;
#[cfg(not(any(windows, unix)))]
impl ProcessTree {
    pub fn attach(_: &Child) -> io::Result<Self> {
        Err(io::Error::other("Process tree ownership unsupported"))
    }
}

pub async fn spawn(mut command: Command) -> io::Result<(Child, ProcessTree)> {
    configure(&mut command);
    let mut child = command.spawn()?;
    match ProcessTree::attach(&child) {
        Ok(tree) => Ok((child, tree)),
        Err(error) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            Err(error)
        }
    }
}
