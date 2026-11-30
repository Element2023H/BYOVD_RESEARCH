// utils.rs
use crate::error::{DriverError, Result};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::io;
use windows::core::PCWSTR;
use windows::Win32::Storage::InstallableFileSystems::FilterUnload;
use windows::Win32::System::Services::*;
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

#[derive(Debug, Clone, Copy)]
pub enum StartType {
    Boot,
    System,
    Auto,
    Demand,
}

impl From<StartType> for SERVICE_START_TYPE {
    fn from(v: StartType) -> Self {
        match v {
            StartType::Boot => SERVICE_BOOT_START,
            StartType::System => SERVICE_SYSTEM_START,
            StartType::Auto => SERVICE_AUTO_START,
            StartType::Demand => SERVICE_DEMAND_START,
        }
    }
}

/// RAII wrapper for SC_HANDLE
pub struct ScHandle(pub(crate) SC_HANDLE);

pub struct ScHandleGuard(pub(crate) SC_HANDLE);

impl Drop for ScHandleGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseServiceHandle(self.0);
        }
    }
}

pub fn open_sc_manager() -> io::Result<ScHandleGuard> {
    let handle = unsafe { OpenSCManagerW(None, None, SC_MANAGER_ALL_ACCESS) }
        .map_err(io::Error::from)?;
    Ok(ScHandleGuard(handle))
}

pub fn open_service(sc_manager: SC_HANDLE, name: &str) -> io::Result<ScHandleGuard> {
    let wide = to_wide(name);
    let handle = unsafe { OpenServiceW(sc_manager, PCWSTR(wide.as_ptr()), SERVICE_ALL_ACCESS) }
        .map_err(io::Error::from)?;
    Ok(ScHandleGuard(handle))
}

pub fn start_service(name: &str) -> io::Result<()> {
    let manager = open_sc_manager()?;
    let service = open_service(manager.0, name)?;
    unsafe { StartServiceW(service.0, None).map_err(io::Error::from) }
}

pub fn stop_service(name: &str) -> io::Result<()> {
    let manager = open_sc_manager()?;
    let service = open_service(manager.0, name)?;
    let mut status = SERVICE_STATUS::default();
    match unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) } {
        Ok(_) => Ok(()),
        Err(error) if matches!(error.code().0 as u32, 1062 | 1072) => Ok(()),
        Err(error) => Err(io::Error::from(error)),
    }
}

impl ScHandle {
    pub fn open_manager() -> Result<Self> {
        let handle = unsafe { OpenSCManagerW(None, None, SC_MANAGER_ALL_ACCESS)? };
        Ok(Self(handle))
    }

    pub fn open_service(&self, name: &str) -> Result<Self> {
        let wide = to_wide(name);
        let handle = unsafe { OpenServiceW(self.0, PCWSTR(wide.as_ptr()), SERVICE_ALL_ACCESS)? };
        Ok(Self(handle))
    }

    pub fn start(&self) -> Result<()> {
        match unsafe { StartServiceW(self.0, None) } {
            Ok(_) => Ok(()),
            Err(e) => {
                let code = e.code().0 as u32;
                // 1056 = already running
                // 1058 = disabled
                // 1072 = marked for deletion
                // 1053 = timed out
                if matches!(code, 1056 | 1058 | 1072 | 1073 | 1053) {
                    Ok(())
                } else {
                    Err(e.into())
                }
            }
        }
    }

    pub fn stop(&self) -> Result<()> {
        let mut status = SERVICE_STATUS::default();
        match unsafe { ControlService(self.0, SERVICE_CONTROL_STOP, &mut status) } {
            Ok(_) => Ok(()),
            Err(e) if matches!(e.code().0 as u32, 1062 | 1072) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn delete(&self) -> Result<()> {
        match unsafe { DeleteService(self.0) } {
            Ok(_) => Ok(()),
            Err(e) if e.code().0 as u32 == 1072 => Err(DriverError::MarkedForDeletion),
            Err(e) => Err(e.into()),
        }
    }
}

impl Drop for ScHandle {
    fn drop(&mut self) {
        unsafe { let _ = CloseServiceHandle(self.0); }
    }
}

fn enable_load_driver_privilege() -> windows::core::Result<()> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )?;

        let mut luid = LUID::default();
        if let Err(e) = LookupPrivilegeValueW(None, w!("SeLoadDriverPrivilege"), &mut luid) {
            let _ = CloseHandle(token);
            return Err(e);
        }

        let tp = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };

        let res = AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None);
        let _ = CloseHandle(token);
        res
    }
}

pub fn stop_minifilter(service_name: &str) -> Result<()> {
    let _ = enable_load_driver_privilege();

    let wide = to_wide(service_name);
    let unload_res = unsafe { FilterUnload(PCWSTR(wide.as_ptr())) };

    let mgr = ScHandle::open_manager()?;
    let Ok(svc) = mgr.open_service(service_name) else {
        return Ok(());
    };

    if unload_res.is_err() {
        let _ = svc.stop();
    }

    Ok(())
}