use std::io;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use crate::utils::{
    ScHandleGuard, StartType, open_sc_manager, open_service, start_service, stop_service,
    to_wide_bytes, to_wide_chars,
};
use windows_sys::Win32::Foundation::{ERROR_SERVICE_EXISTS, ERROR_SUCCESS, GetLastError};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW,
};
use windows_sys::Win32::System::Services::{
    ChangeServiceConfigW, CreateServiceW, DeleteService, SERVICE_ALL_ACCESS, SERVICE_ERROR_NORMAL,
    SERVICE_FILE_SYSTEM_DRIVER,
};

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

pub struct MinifilterManager {
    config: MinifilterConfig,
}

impl MinifilterManager {
    pub fn new(config: MinifilterConfig) -> Self {
        Self { config }
    }

    pub fn install_and_start(&self) -> io::Result<()> {
        self.install()?;

        match self.start() {
            Ok(()) => Ok(()),
            Err(error) if matches!(error.raw_os_error(), Some(1056) | Some(1058) | Some(1072)) => {
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    pub fn install(&self) -> io::Result<()> {
        let svc_name_w = to_wide_chars(&self.config.service_name);
        let display_name = to_wide_chars(&self.config.display_name);
        let bin_path_w = to_wide_chars(&self.config.driver_path.to_string_lossy());
        let group_w = to_wide_chars(&self.config.load_order_group);

        let sc_manager = open_sc_manager()?;

        unsafe {
            let service = CreateServiceW(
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

            if !service.is_null() {
                let _guard = ScHandleGuard(service);
            } else {
                let err = GetLastError();
                match err {
                    ERROR_SERVICE_EXISTS => {
                        // Service already exists – try to reconfigure it
                        let service = open_service(sc_manager.0, &self.config.service_name)?;
                        let ok = ChangeServiceConfigW(
                            service.0,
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
                            let change_err = GetLastError();
                            // 1072 = marked for deletion → treat as non-fatal
                            if change_err != 1072 {
                                return Err(io::Error::from_raw_os_error(change_err as i32));
                            }
                        }
                    }
                    1072 => {
                        // Already marked for deletion – nothing we can do until reboot
                        // Just continue; caller will try to use the still-running instance
                    }
                    _ => return Err(io::Error::from_raw_os_error(err as i32)),
                }
            }
        }

        // Always try to write / refresh the Instances key
        self.write_registry()
    }

    pub fn start(&self) -> io::Result<()> {
        start_service(&self.config.service_name)
    }

    pub fn stop(&self) -> io::Result<()> {
        stop_service(&self.config.service_name)
    }

    pub fn uninstall(&self) -> io::Result<()> {
        // Best-effort stop (FilterUnload first, then SCM)
        let _ = self.stop();

        let sc_manager = open_sc_manager()?;
        let service = match open_service(sc_manager.0, &self.config.service_name) {
            Ok(s) => s,
            Err(e) if e.raw_os_error() == Some(1060) => {
                // Service does not exist – already gone
                return Ok(());
            }
            Err(e) => return Err(e),
        };

        unsafe {
            if DeleteService(service.0) == 0 {
                let err = GetLastError();
                // 1072 = already marked for deletion → consider it a success
                // (the service will disappear after the next reboot)
                if err != 1072 {
                    return Err(io::Error::from_raw_os_error(err as i32));
                }
            }
        }

        // Clean registry regardless of the DeleteService result
        let service_subkey = format!(
            r"SYSTEM\CurrentControlSet\Services\{}",
            self.config.service_name
        );
        unsafe {
            // Ignore the return value – the key may already be gone or locked
            let _ = RegDeleteTreeW(HKEY_LOCAL_MACHINE, to_wide_chars(&service_subkey).as_ptr());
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
            // 1. Create / open the Instances key and set DefaultInstance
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

            // 2. Create / open the specific instance key and set Altitude + Flags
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
