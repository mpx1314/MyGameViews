//! Win32 process enumeration: full image path + creation time.
//!
//! Process name alone is not enough to identify a game (launchers, anti-cheat
//! helpers and multiple installs can share names), so we collect the full
//! image path and the process creation time whenever Windows allows it.

#[derive(Clone, Debug, PartialEq)]
pub struct ProcessInfo {
    pub pid: u32,
    /// Full executable path, when it could be queried.
    pub exe_path: Option<String>,
    /// Executable file name, always available from the snapshot.
    pub name: String,
    /// Creation time as Unix seconds (fractional), when available.
    pub created_unix: Option<f64>,
}

impl ProcessInfo {
    pub fn display_path(&self) -> String {
        self.exe_path
            .clone()
            .unwrap_or_else(|| self.name.clone())
    }
}

#[cfg(windows)]
mod win {
    use super::ProcessInfo;
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    /// 1601-01-01 to 1970-01-01 in 100 ns ticks.
    const FILETIME_UNIX_OFFSET: u64 = 116_444_736_000_000_000;

    pub fn snapshot() -> Vec<ProcessInfo> {
        let mut out = Vec::new();
        unsafe {
            let snap: HANDLE = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE || snap.is_null() {
                return out;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut entry);
            while ok != 0 {
                let pid = entry.th32ProcessID;
                if pid != 0 {
                    let name = wide_to_string(&entry.szExeFile);
                    let (exe_path, created_unix) = query_process(pid);
                    out.push(ProcessInfo {
                        pid,
                        exe_path,
                        name,
                        created_unix,
                    });
                }
                ok = Process32NextW(snap, &mut entry);
            }
            CloseHandle(snap);
        }
        out
    }

    pub fn creation_unix(pid: u32) -> Option<f64> {
        query_process(pid).1
    }

    fn query_process(pid: u32) -> (Option<String>, Option<f64>) {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return (None, None);
            }
            let mut buf = vec![0u16; 32_768];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
            let path = if ok != 0 {
                Some(String::from_utf16_lossy(&buf[..size as usize]))
            } else {
                None
            };
            let mut creation: FILETIME = std::mem::zeroed();
            let mut exit: FILETIME = std::mem::zeroed();
            let mut kernel: FILETIME = std::mem::zeroed();
            let mut user: FILETIME = std::mem::zeroed();
            let created = if GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) != 0
            {
                let ticks = ((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64;
                if ticks > FILETIME_UNIX_OFFSET {
                    Some((ticks - FILETIME_UNIX_OFFSET) as f64 / 10_000_000.0)
                } else {
                    None
                }
            } else {
                None
            };
            CloseHandle(handle);
            (path, created)
        }
    }

    fn wide_to_string(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    // Keep the c_void import meaningful on older windows-sys layouts.
    #[allow(dead_code)]
    fn _handle_type(_: *mut c_void) {}
}

#[cfg(windows)]
pub use win::{creation_unix, snapshot};

#[cfg(not(windows))]
pub fn snapshot() -> Vec<ProcessInfo> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn creation_unix(_pid: u32) -> Option<f64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn snapshot_contains_this_process_with_full_path() {
        let me = std::process::id();
        let list = snapshot();
        assert!(!list.is_empty());
        let entry = list
            .iter()
            .find(|p| p.pid == me)
            .expect("current process must be in the snapshot");
        let path = entry.exe_path.as_ref().expect("own image path is readable");
        assert!(path.to_lowercase().ends_with(".exe"));
        let created = entry.created_unix.expect("own creation time is readable");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64();
        assert!(created > 1_400_000_000.0 && created <= now + 1.0);
        assert!(creation_unix(me).is_some());
    }

    #[cfg(windows)]
    #[test]
    fn snapshot_has_no_pid_zero() {
        assert!(snapshot().iter().all(|p| p.pid != 0));
    }
}