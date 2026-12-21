//! Cross-platform single-instance mutex/lock guard for daemon, settings, and send windows.

pub struct InstanceGuard {
    #[cfg(target_os = "windows")]
    handle: isize,
    #[cfg(not(target_os = "windows"))]
    path: std::path::PathBuf,
}

#[cfg(target_os = "windows")]
mod imp {
    use super::InstanceGuard;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    const ERROR_ALREADY_EXISTS: u32 = 183;

    unsafe extern "system" {
        fn CreateMutexW(
            lp_mutex_attributes: *const core::ffi::c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> isize;
        fn GetLastError() -> u32;
        fn CloseHandle(h_object: isize) -> i32;
    }

    pub fn try_acquire(name: &str) -> Option<InstanceGuard> {
        let wide: Vec<u16> = OsStr::new(name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let h = CreateMutexW(core::ptr::null(), 0, wide.as_ptr());
            if h == 0 {
                return None;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(h);
                return None;
            }
            Some(InstanceGuard { handle: h })
        }
    }

    impl Drop for InstanceGuard {
        fn drop(&mut self) {
            if self.handle != 0 {
                unsafe {
                    let _ = CloseHandle(self.handle);
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::InstanceGuard;
    use std::io::Write;

    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }

    fn pid_is_alive(pid: u32) -> bool {
        if pid == 0 || pid > i32::MAX as u32 {
            return false;
        }
        let rc = unsafe { kill(pid as i32, 0) };
        if rc == 0 {
            return true;
        }
        // EPERM (1) means the process exists even if owned by another user.
        std::io::Error::last_os_error().raw_os_error() == Some(1)
    }

    pub fn try_acquire(name: &str) -> Option<InstanceGuard> {
        let dir = hyperdrop_core::paths::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let safe: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let path = dir.join(format!("{safe}.lock"));
        if let Ok(content) = std::fs::read_to_string(&path)
            && let Ok(pid) = content.trim().parse::<u32>()
            && pid_is_alive(pid)
        {
            return None;
        }
        let mut f = std::fs::File::create(&path).ok()?;
        let _ = write!(f, "{}", std::process::id());
        Some(InstanceGuard { path })
    }

    impl Drop for InstanceGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

pub fn acquire_daemon() -> Option<InstanceGuard> {
    imp::try_acquire("Local\\HyperDrop_DaemonMutex")
}

pub fn acquire_settings() -> Option<InstanceGuard> {
    imp::try_acquire("Local\\HyperDrop_SettingsMutex")
}

pub fn acquire_send() -> Option<InstanceGuard> {
    imp::try_acquire("Local\\HyperDrop_SendMutex")
}
