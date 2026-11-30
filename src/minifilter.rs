// minifilter.rs
use crate::error::{DriverError, Result};
use crate::utils::{to_wide, ScHandle, StartType, stop_minifilter};
use std::path::{Path, PathBuf};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Services::*;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
    HKEY, HKEY_LOCAL_MACHINE, KEY_WRITE, KEY_READ, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
};

#[derive(Debug, Clone)]
pub struct MinifilterConfig {
    pub service_name: String,
    pub display_name: String,
    pub driver_path: PathBuf,
    pub altitude: String,
    pub instance_name: String,
    pub start_type: StartType,
}

struct OwnedHKey(HKEY);
impl Drop for OwnedHKey {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

fn to_reg_sz_bytes(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(|c| c.to_le_bytes())
        .collect()
}

impl MinifilterConfig {
    pub fn new(
        service_name: impl Into<String>,
        driver_path: impl AsRef<Path>,
        altitude: impl Into<String>,
    ) -> Self {
        let name = service_name.into();
        Self {
            display_name: name.clone(),
            instance_name: format!("{name} Instance"),
            service_name: name,
            driver_path: driver_path.as_ref().to_path_buf(),
            altitude: altitude.into(),
            start_type: StartType::Demand,
        }
    }

    pub fn with_start_type(mut self, t: StartType) -> Self {
        self.start_type = t;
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

    fn update_service_config(&self, svc: &ScHandle) -> Result<()> {
        let path_w = to_wide(&self.config.driver_path.to_string_lossy());
        let disp_w = to_wide(&self.config.display_name);
        let group_w = to_wide("FSFilter Activity Monitor");

        unsafe {
            let _ = ChangeServiceConfigW(
                svc.0,
                SERVICE_FILE_SYSTEM_DRIVER,
                self.config.start_type.into(),
                SERVICE_ERROR_NORMAL,
                PCWSTR(path_w.as_ptr()),
                PCWSTR(group_w.as_ptr()),
                None,
                None,
                None,
                None,
                PCWSTR(disp_w.as_ptr()),
            );
        }
        Ok(())
    }

    /// Install and start the minifilter driver, handling the "marked for deletion" case
    pub fn install_and_start(&self) -> Result<()> {
        let mgr = ScHandle::open_manager()?;

        match mgr.open_service(&self.config.service_name) {
            Ok(svc) => {
                println!("[*] Service already exists, checking status...");

                // Query the service status
                let mut status = SERVICE_STATUS::default();
                let query_ok = unsafe {
                    QueryServiceStatus(svc.0, &mut status).is_ok()
                };

                if query_ok {
                    match status.dwCurrentState {
                        SERVICE_RUNNING => {
                            println!("[*] Service is already RUNNING, skip start");
                        }
                        SERVICE_STOP_PENDING | SERVICE_START_PENDING => {
                            println!("[*] Service is pending, wait a moment...");
                            // Wait for a short duration to allow the service to transition
                            std::thread::sleep(std::time::Duration::from_millis(500));
                        }
                        _ => {
                            // Try to start the service
                            match svc.start() {
                                Ok(()) => println!("[+] Service started"),
                                Err(DriverError::Windows(e))
                                if matches!(e.code().0 as u32, 1056 | 1058 | 1072 | 1073 | 1053) => {
                                    println!("[*] Start ignored (code {}), continue...", e.code().0);
                                }
                                Err(e) => {
                                    println!("[!] Start failed: {}, but continue to try connect port", e);
                                    // Continue to try connect port even if start fails
                                }
                            }
                        }
                    }
                } else {
                    // Query failed, try to start the service anyway
                    let _ = svc.start();
                }

                // Update the service configuration in case the driver path or other settings have changed
                let _ = self.update_service_config(&svc);
            }
            Err(_) => {
                // Service does not exist, install it
                println!("[*] Service not found, installing...");
                self.install()?;
                match self.start() {
                    Ok(()) => println!("[+] Service installed and started"),
                    Err(e) => {
                        println!("[!] Start after install failed: {}, continue...", e);
                    }
                }
            }
        }

        // Write the necessary registry entries for the minifilter instance
        let _ = self.write_instances_registry();
        Ok(())
    }

    pub fn install(&self) -> Result<()> {
        let mgr = ScHandle::open_manager()?;
        let name_w = to_wide(&self.config.service_name);
        let disp_w = to_wide(&self.config.display_name);
        let path_w = to_wide(&self.config.driver_path.to_string_lossy());
        let group_w = to_wide("FSFilter Activity Monitor");

        let create_result = unsafe {
            CreateServiceW(
                mgr.0,
                PCWSTR(name_w.as_ptr()),
                PCWSTR(disp_w.as_ptr()),
                SERVICE_ALL_ACCESS,
                SERVICE_FILE_SYSTEM_DRIVER,
                self.config.start_type.into(),
                SERVICE_ERROR_NORMAL,
                PCWSTR(path_w.as_ptr()),
                PCWSTR(group_w.as_ptr()),
                None,
                None,
                None,
                None,
            )
        };

        match create_result {
            Ok(handle) => {
                unsafe { let _ = CloseServiceHandle(handle); }
            }
            Err(e) => {
                let code = e.code().0 as u32;
                match code {
                    1073 => {
                        // Service already exists, update its configuration
                        println!("[*] Service already exists (1073), updating config...");
                        if let Ok(svc) = mgr.open_service(&self.config.service_name) {
                            let _ = unsafe {
                                ChangeServiceConfigW(
                                    svc.0,
                                    SERVICE_FILE_SYSTEM_DRIVER,
                                    self.config.start_type.into(),
                                    SERVICE_ERROR_NORMAL,
                                    PCWSTR(path_w.as_ptr()),
                                    PCWSTR(group_w.as_ptr()),
                                    None,
                                    None,
                                    None,
                                    None,
                                    PCWSTR(disp_w.as_ptr()),
                                )
                            };
                        }
                    }
                    1072 => {
                        // Service marked for deletion, attempt to force cleanup
                        println!("[!] CreateService returned 1072 (marked for deletion)");
                        return Err(DriverError::MarkedForDeletion);
                    }
                    _ => return Err(e.into()),
                }
            }
        }

        let _ = self.write_instances_registry();
        Ok(())
    }

    /// Force cleanup the service if it's marked for deletion (1072)
    #[allow(dead_code)]
    pub fn force_cleanup_marked_service(&self) -> Result<()> {
        println!("[*] Attempting force cleanup for marked-for-deletion service...");

        // 1. Stop the minifilter service if it's running
        let _ = stop_minifilter(&self.config.service_name);

        // 2. Delete the service using the Service Control Manager
        let mgr = ScHandle::open_manager()?;
        if let Ok(svc) = mgr.open_service(&self.config.service_name) {
            let _ = svc.delete();
        }

        // 3. Delete the "DeleteFlag" registry value if it exists
        let subkey = format!(r"SYSTEM\CurrentControlSet\Services\{}", self.config.service_name);
        let wide = to_wide(&subkey);

        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(wide.as_ptr()),
                Some(0),
                KEY_READ | KEY_WRITE,
                &mut hkey,
            )
                .is_ok()
            {
                // Delete the "DeleteFlag" value
                let flag_name = to_wide("DeleteFlag");
                let _ = RegDeleteValueW(hkey, PCWSTR(flag_name.as_ptr()));
                let _ = RegCloseKey(hkey);
                println!("[+] Deleted registry DeleteFlag (if existed)");
            }
        }

        println!("[*] Force cleanup finished. If still fails, please reboot.");
        Ok(())
    }

    pub fn start(&self) -> Result<()> {
        let mgr = ScHandle::open_manager()?;
        let svc = mgr.open_service(&self.config.service_name)?;

        match svc.start() {
            Ok(()) => Ok(()),
            Err(DriverError::Windows(e)) if matches!(e.code().0 as u32, 1056 | 1058 | 1072 | 1073) => {
                // 1056 = already running
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    pub fn uninstall(&self) -> Result<()> {
        let _ = stop_minifilter(&self.config.service_name);

        let mgr = ScHandle::open_manager()?;
        match mgr.open_service(&self.config.service_name) {
            Ok(svc) => {
                match svc.delete() {
                    Ok(_) | Err(DriverError::MarkedForDeletion) => {}
                    Err(e) => return Err(e),
                }
            }
            Err(_) => {}
        }

        let subkey = format!(r"SYSTEM\CurrentControlSet\Services\{}", self.config.service_name);
        let wide = to_wide(&subkey);
        unsafe {
            let _ = RegDeleteTreeW(HKEY_LOCAL_MACHINE, PCWSTR(wide.as_ptr()));
        }
        Ok(())
    }

    fn write_instances_registry(&self) -> Result<()> {
        let instances = format!(
            r"SYSTEM\CurrentControlSet\Services\{}\Instances",
            self.config.service_name
        );
        let detail = format!(r"{}\{}", instances, self.config.instance_name);

        // DefaultInstance
        {
            let mut raw_key = HKEY::default();
            let instances_h = HSTRING::from(&instances);

            unsafe {
                RegCreateKeyExW(
                    HKEY_LOCAL_MACHINE,
                    &instances_h,
                    Some(0),
                    None,
                    REG_OPTION_NON_VOLATILE,
                    KEY_WRITE,
                    None,
                    &mut raw_key,
                    None,
                )
                    .ok()?;
            }
            let key = OwnedHKey(raw_key);

            let bytes = to_reg_sz_bytes(&self.config.instance_name);
            let val_name = HSTRING::from("DefaultInstance");

            unsafe {
                RegSetValueExW(key.0, &val_name, None, REG_SZ, Some(&bytes)).ok()?;
            }
        }

        // Altitude + Flags
        {
            let mut raw_key = HKEY::default();
            let detail_h = HSTRING::from(&detail);

            unsafe {
                RegCreateKeyExW(
                    HKEY_LOCAL_MACHINE,
                    &detail_h,
                    Some(0),
                    None,
                    REG_OPTION_NON_VOLATILE,
                    KEY_WRITE,
                    None,
                    &mut raw_key,
                    None,
                )
                    .ok()?;
            }
            let key = OwnedHKey(raw_key);

            let alt_bytes = to_reg_sz_bytes(&self.config.altitude);
            let alt_name = HSTRING::from("Altitude");
            let flags_name = HSTRING::from("Flags");

            unsafe {
                RegSetValueExW(key.0, &alt_name, None, REG_SZ, Some(&alt_bytes)).ok()?;
                RegSetValueExW(
                    key.0,
                    &flags_name,
                    None,
                    REG_DWORD,
                    Some(&0u32.to_le_bytes()),
                )
                    .ok()?;
            }
        }

        Ok(())
    }
}