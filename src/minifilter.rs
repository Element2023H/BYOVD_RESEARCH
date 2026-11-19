use std::io;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_SERVICE_EXISTS, ERROR_SUCCESS, GetLastError};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW,
};
use windows_sys::Win32::System::Services::{
    ChangeServiceConfigW, CloseServiceHandle, ControlService, CreateServiceW, DeleteService,
    OpenSCManagerW, OpenServiceW, SC_HANDLE, SC_MANAGER_ALL_ACCESS, SERVICE_ALL_ACCESS,
    SERVICE_AUTO_START, SERVICE_BOOT_START, SERVICE_CONTROL_STOP, SERVICE_DEMAND_START,
    SERVICE_ERROR_NORMAL, SERVICE_FILE_SYSTEM_DRIVER, SERVICE_START_TYPE, SERVICE_STATUS,
    SERVICE_SYSTEM_START, StartServiceW,
};
use crate::utils::{to_wide_bytes, to_wide_chars};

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

#[derive(Debug, Clone)]
pub struct MinifilterConfig {
    pub service_name: String,
    pub display_name: String,
    pub driver_path: PathBuf,
    pub load_order_group: String,
    pub instance_name: String,
    pub altitude: String,
    pub flags: u32,
    pub start_type: StartType,
}

impl MinifilterConfig {
    pub fn new(
        service_name: impl Into<String>,
        driver_path: impl AsRef<Path>,
        altitude: impl Into<String>,
    ) -> Self {
        let svc = service_name.into();
        let instance_name = format!("{} Instance", svc);
        Self {
            display_name: svc.clone(),
            service_name: svc,
            driver_path: driver_path.as_ref().to_path_buf(),
            load_order_group: "FSFilter Activity Monitor".to_string(),
            instance_name,
            altitude: altitude.into(),
            flags: 0,
            start_type: StartType::Demand,
        }
    }
    
    pub fn with_start_type(mut self, start_type: StartType) -> Self {
        self.start_type = start_type;
        self
    }
    
}

struct ScHandleGuard(SC_HANDLE);

impl Drop for ScHandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseServiceHandle(self.0);
            }
        }
    }
}

pub struct MinifilterManager {
    config: MinifilterConfig,
}

impl MinifilterManager {
    pub fn new(config: MinifilterConfig) -> Self {
        Self { config }
    }

    /// Registers the driver service and writes its Minifilter registry entries.
    pub fn install(&self) -> io::Result<()> {
        let svc_name_w = to_wide_chars(&self.config.service_name);
        let display_name = to_wide_chars(&self.config.display_name);
        let bin_path_str = self.config.driver_path.to_string_lossy();
        let bin_path_w = to_wide_chars(&bin_path_str);
        let group_w = to_wide_chars(&self.config.load_order_group);

        unsafe {
            let sc_manager = OpenSCManagerW(null(), null(), SC_MANAGER_ALL_ACCESS);
            if sc_manager.is_null() {
                return Err(io::Error::last_os_error());
            }
            let sc_manager = ScHandleGuard(sc_manager);

            let mut service = CreateServiceW(
                sc_manager.0,
                svc_name_w.as_ptr(),
                display_name.as_ptr(),
                SERVICE_ALL_ACCESS,
                SERVICE_FILE_SYSTEM_DRIVER,
                self.config.start_type.into(),
                SERVICE_ERROR_NORMAL,
                bin_path_w.as_ptr(),
                group_w.as_ptr(),
                null_mut(),
                null(),
                null(),
                null(),
            );

            if service.is_null() {
                let err = GetLastError();
                if err == ERROR_SERVICE_EXISTS {
                    service = OpenServiceW(sc_manager.0, svc_name_w.as_ptr(), SERVICE_ALL_ACCESS);
                    if service.is_null() {
                        return Err(io::Error::last_os_error());
                    }
                    let ok = ChangeServiceConfigW(
                        service,
                        SERVICE_FILE_SYSTEM_DRIVER,
                        self.config.start_type.into(),
                        SERVICE_ERROR_NORMAL,
                        bin_path_w.as_ptr(),
                        group_w.as_ptr(),
                        null_mut(),
                        null(),
                        null(),
                        null(),
                        display_name.as_ptr(),
                    );
                    if ok == 0 {
                        let e = io::Error::last_os_error();
                        CloseServiceHandle(service);
                        return Err(e);
                    }
                } else {
                    return Err(io::Error::from_raw_os_error(err as i32));
                }
            }

            let _service_guard = ScHandleGuard(service);
        }

        self.write_registry()
    }

    /// Starts the registered driver service.
    pub fn start(&self) -> io::Result<()> {
        let svc_name_w = to_wide_chars(&self.config.service_name);
        unsafe {
            let sc_manager = OpenSCManagerW(null(), null(), SC_MANAGER_ALL_ACCESS);
            if sc_manager.is_null() {
                return Err(io::Error::last_os_error());
            }
            let sc_manager = ScHandleGuard(sc_manager);

            let service = OpenServiceW(sc_manager.0, svc_name_w.as_ptr(), SERVICE_ALL_ACCESS);
            if service.is_null() {
                return Err(io::Error::last_os_error());
            }
            let service = ScHandleGuard(service);

            if StartServiceW(service.0, 0, null()) == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }

    /// Stops the driver service.
    pub fn stop(&self) -> io::Result<()> {
        let svc_name_w = to_wide_chars(&self.config.service_name);
        unsafe {
            let sc_manager = OpenSCManagerW(null(), null(), SC_MANAGER_ALL_ACCESS);
            if sc_manager.is_null() {
                return Err(io::Error::last_os_error());
            }
            let sc_manager = ScHandleGuard(sc_manager);

            let service = OpenServiceW(sc_manager.0, svc_name_w.as_ptr(), SERVICE_ALL_ACCESS);
            if service.is_null() {
                return Err(io::Error::last_os_error());
            }
            let service = ScHandleGuard(service);

            let mut status: SERVICE_STATUS = std::mem::zeroed();
            if ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }

    /// Stops and uninstalls the driver.
    pub fn uninstall(&self) -> io::Result<()> {
        let _ = self.stop();

        let svc_name_w = to_wide_chars(&self.config.service_name);
        unsafe {
            let sc_manager = OpenSCManagerW(null(), null(), SC_MANAGER_ALL_ACCESS);
            if sc_manager.is_null() {
                return Err(io::Error::last_os_error());
            }
            let sc_manager = ScHandleGuard(sc_manager);

            let service = OpenServiceW(sc_manager.0, svc_name_w.as_ptr(), SERVICE_ALL_ACCESS);
            if service.is_null() {
                return Err(io::Error::last_os_error());
            }
            let service = ScHandleGuard(service);

            if DeleteService(service.0) == 0 {
                return Err(io::Error::last_os_error());
            }
        }

        let service_subkey = format!(
            r"SYSTEM\CurrentControlSet\Services\{}",
            self.config.service_name
        );
        unsafe {
            RegDeleteTreeW(HKEY_LOCAL_MACHINE, to_wide_chars(&service_subkey).as_ptr());
        }

        Ok(())
    }

    fn write_registry(&self) -> io::Result<()> {
        let instances_subkey = format!(
            r"SYSTEM\CurrentControlSet\Services\{}\Instances",
            self.config.service_name
        );
        let instance_detail_subkey = format!(r"{}\{}", instances_subkey, self.config.instance_name);

        unsafe {
            let mut key_instances: HKEY = null_mut();
            let status = RegCreateKeyExW(
                HKEY_LOCAL_MACHINE,
                to_wide_chars(&instances_subkey).as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                null(),
                &mut key_instances,
                null_mut(),
            );
            if status != ERROR_SUCCESS {
                return Err(io::Error::from_raw_os_error(status as i32));
            }

            let default_inst_data = to_wide_bytes(&self.config.instance_name);
            let res1 = RegSetValueExW(
                key_instances,
                to_wide_chars("DefaultInstance").as_ptr(),
                0,
                REG_SZ,
                default_inst_data.as_ptr(),
                default_inst_data.len() as u32,
            );
            RegCloseKey(key_instances);
            if res1 != ERROR_SUCCESS {
                return Err(io::Error::from_raw_os_error(res1 as i32));
            }

            let mut key_detail: HKEY = null_mut();
            let status2 = RegCreateKeyExW(
                HKEY_LOCAL_MACHINE,
                to_wide_chars(&instance_detail_subkey).as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                null(),
                &mut key_detail,
                null_mut(),
            );
            if status2 != ERROR_SUCCESS {
                return Err(io::Error::from_raw_os_error(status2 as i32));
            }
            let altitude_data = to_wide_bytes(&self.config.altitude);
            let res2 = RegSetValueExW(
                key_detail,
                to_wide_chars("Altitude").as_ptr(),
                0,
                REG_SZ,
                altitude_data.as_ptr(),
                altitude_data.len() as u32,
            );
            let flags_bytes = self.config.flags.to_le_bytes();
            let res3 = RegSetValueExW(
                key_detail,
                to_wide_chars("Flags").as_ptr(),
                0,
                REG_DWORD,
                flags_bytes.as_ptr(),
                flags_bytes.len() as u32,
            );
            RegCloseKey(key_detail);
            if res2 != ERROR_SUCCESS {
                return Err(io::Error::from_raw_os_error(res2 as i32));
            }
            if res3 != ERROR_SUCCESS {
                return Err(io::Error::from_raw_os_error(res3 as i32));
            }
        }
        Ok(())
    }
}

