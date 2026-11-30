use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null;
use windows_sys::Win32::Foundation::{GetLastError, S_OK};
use windows_sys::Win32::Storage::InstallableFileSystems::FilterUnload;
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, SC_HANDLE,
    SC_MANAGER_ALL_ACCESS, SERVICE_ALL_ACCESS, SERVICE_AUTO_START, SERVICE_BOOT_START,
    SERVICE_CONTROL_STOP, SERVICE_DEMAND_START, SERVICE_START_TYPE, SERVICE_STATUS,
    SERVICE_SYSTEM_START, StartServiceW,
};

/// Wide characters (UTF-16 + null terminator).
pub fn to_wide_chars(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Wide-character bytes (little-endian + null terminator).
pub fn to_wide_bytes(s: &str) -> Vec<u8> {
    let wide: Vec<u16> = OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    wide.iter().flat_map(|&c| c.to_le_bytes()).collect()
}

/// Driver start type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartType {
    Boot,
    System,
    Auto,
    Demand,
}

impl From<StartType> for SERVICE_START_TYPE {
    fn from(val: StartType) -> Self {
        match val {
            StartType::Boot => SERVICE_BOOT_START,
            StartType::System => SERVICE_SYSTEM_START,
            StartType::Auto => SERVICE_AUTO_START,
            StartType::Demand => SERVICE_DEMAND_START,
        }
    }
}

/// RAII guard that automatically calls CloseServiceHandle.
pub struct ScHandleGuard(pub SC_HANDLE);

impl Drop for ScHandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseServiceHandle(self.0);
            }
        }
    }
}

/// Opens the Service Control Manager (requires administrator privileges).
pub fn open_sc_manager() -> io::Result<ScHandleGuard> {
    unsafe {
        let handle = OpenSCManagerW(null(), null(), SC_MANAGER_ALL_ACCESS);
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(ScHandleGuard(handle))
    }
}

/// Opens an existing service.
pub fn open_service(sc_manager: SC_HANDLE, service_name: &str) -> io::Result<ScHandleGuard> {
    let name_w = to_wide_chars(service_name);
    unsafe {
        let handle = OpenServiceW(sc_manager, name_w.as_ptr(), SERVICE_ALL_ACCESS);
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(ScHandleGuard(handle))
    }
}

/// Starts a service.
pub fn start_service(service_name: &str) -> io::Result<()> {
    let sc_manager = open_sc_manager()?;
    let service = open_service(sc_manager.0, service_name)?;
    unsafe {
        if StartServiceW(service.0, 0, null()) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Stops a service.
pub fn stop_service(service_name: &str) -> io::Result<()> {
    let wide_name = to_wide_chars(service_name);
    let hr = unsafe { FilterUnload(wide_name.as_ptr()) };
    if hr == S_OK {
        return Ok(());
    }

    // Fallback to SCM stop – ignore “not running” / “marked for deletion”
    let sc_manager = open_sc_manager()?;
    let service = open_service(sc_manager.0, service_name)?;
    unsafe {
        let mut status: SERVICE_STATUS = std::mem::zeroed();
        if ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) == 0 {
            let err = GetLastError();
            if !matches!(err, 1062 | 1072) {
                // SERVICE_NOT_ACTIVE or MARKED_FOR_DELETE
                return Err(io::Error::from_raw_os_error(err as i32));
            }
        }
    }
    Ok(())
}
