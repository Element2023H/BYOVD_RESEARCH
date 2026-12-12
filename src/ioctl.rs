// ioctl.rs
use std::io;
use std::path::{Path, PathBuf};

use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_SERVICE_EXISTS;
use windows::Win32::System::Services::{
    ChangeServiceConfigW, CreateServiceW, DeleteService, QueryServiceStatus,
    SERVICE_ALL_ACCESS, SERVICE_ERROR_NORMAL, SERVICE_KERNEL_DRIVER, SERVICE_RUNNING,
    SERVICE_START_PENDING, SERVICE_STATUS, SERVICE_STOP_PENDING,
};

use crate::error::{DriverError, Result};
use crate::utils::{
    open_sc_manager, open_service, start_service, stop_service, to_wide, ScHandleGuard,
    StartType,
};

const ERROR_MARKED_FOR_DELETE: u32 = 1072;

#[derive(Debug, Clone)]
pub struct IoctlDriverConfig {
    pub service_name: String,
    pub display_name: String,
    pub driver_path: PathBuf,
    pub start_type: StartType,
}

impl IoctlDriverConfig {
    pub fn new(service_name: impl Into<String>, driver_path: impl AsRef<Path>) -> Self {
        let svc = service_name.into();
        Self {
            display_name: svc.clone(),
            service_name: svc,
            driver_path: driver_path.as_ref().to_path_buf(),
            start_type: StartType::Demand,
        }
    }

    pub fn with_display_name(mut self, display_name: impl Into<String>) -> Self {
        self.display_name = display_name.into();
        self
    }

    pub fn with_start_type(mut self, start_type: StartType) -> Self {
        self.start_type = start_type;
        self
    }
}

pub struct IoctlDriverManager {
    config: IoctlDriverConfig,
}

impl IoctlDriverManager {
    pub fn new(config: IoctlDriverConfig) -> Self {
        Self { config }
    }

    #[allow(dead_code)]
    pub fn service_name(&self) -> &str {
        &self.config.service_name
    }

    pub fn install(&self) -> io::Result<()> {
        let svc_name_w = to_wide(&self.config.service_name);
        let disp_name_w = to_wide(&self.config.display_name);
        let bin_path_w = to_wide(&self.config.driver_path.to_string_lossy());

        let sc_manager = open_sc_manager()?;

        unsafe {
            let service = CreateServiceW(
                sc_manager.0,
                PCWSTR(svc_name_w.as_ptr()),
                PCWSTR(disp_name_w.as_ptr()),
                SERVICE_ALL_ACCESS,
                SERVICE_KERNEL_DRIVER,
                self.config.start_type.into(),
                SERVICE_ERROR_NORMAL,
                PCWSTR(bin_path_w.as_ptr()),
                PCWSTR::null(),
                None,
                PCWSTR::null(),
                PCWSTR::null(),
                PCWSTR::null(),
            );

            match service {
                Ok(handle) => {
                    let _guard = ScHandleGuard(handle);
                    Ok(())
                }
                Err(error) if error.code().0 as u32 == ERROR_SERVICE_EXISTS.0 as u32 => {
                    let existing = open_service(sc_manager.0, &self.config.service_name)?;
                    ChangeServiceConfigW(
                        existing.0,
                        SERVICE_KERNEL_DRIVER,
                        self.config.start_type.into(),
                        SERVICE_ERROR_NORMAL,
                        PCWSTR(bin_path_w.as_ptr()),
                        PCWSTR::null(),
                        None,
                        PCWSTR::null(),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        PCWSTR(disp_name_w.as_ptr()),
                    )
                        .map_err(io::Error::from)?;
                    Ok(())
                }
                Err(error) if error.code().0 as u32 == ERROR_MARKED_FOR_DELETE => {
                    Err(io::Error::from_raw_os_error(ERROR_MARKED_FOR_DELETE as i32))
                }
                Err(error) => Err(io::Error::from(error)),
            }
        }
    }

    #[allow(dead_code)]
    pub fn start(&self) -> io::Result<()> {
        start_service(&self.config.service_name)
    }

    pub fn stop(&self) -> io::Result<()> {
        stop_service(&self.config.service_name)
    }

    pub fn uninstall(&self) -> io::Result<()> {
        let _ = self.stop();

        let sc_manager = open_sc_manager()?;
        let service = open_service(sc_manager.0, &self.config.service_name)?;

        unsafe {
            match DeleteService(service.0) {
                Ok(()) => Ok(()),
                Err(e) if e.code().0 as u32 == ERROR_MARKED_FOR_DELETE => {
                    Err(io::Error::from_raw_os_error(ERROR_MARKED_FOR_DELETE as i32))
                }
                Err(e) => Err(io::Error::from(e)),
            }
        }
    }

    fn try_update_config(
        &self,
        sc_manager: windows::Win32::System::Services::SC_HANDLE,
    ) -> io::Result<()> {
        let bin_path_w = to_wide(&self.config.driver_path.to_string_lossy());
        let disp_name_w = to_wide(&self.config.display_name);
        let existing = open_service(sc_manager, &self.config.service_name)?;

        unsafe {
            ChangeServiceConfigW(
                existing.0,
                SERVICE_KERNEL_DRIVER,
                self.config.start_type.into(),
                SERVICE_ERROR_NORMAL,
                PCWSTR(bin_path_w.as_ptr()),
                PCWSTR::null(),
                None,
                PCWSTR::null(),
                PCWSTR::null(),
                PCWSTR::null(),
                PCWSTR(disp_name_w.as_ptr()),
            )
                .map_err(io::Error::from)?;
        }
        Ok(())
    }
    
    pub fn install_and_start(&self) -> Result<()> {
        let mgr = open_sc_manager().map_err(DriverError::from_io)?;

        match open_service(mgr.0, &self.config.service_name) {
            Ok(svc) => {
                println!("[*] Service already exists, checking status...");

                let mut status = SERVICE_STATUS::default();
                let query_ok =
                    unsafe { QueryServiceStatus(svc.0, &mut status).is_ok() };

                if query_ok {
                    match status.dwCurrentState {
                        SERVICE_RUNNING => {
                            println!("[*] Service is already RUNNING, skip start");
                        }
                        SERVICE_STOP_PENDING | SERVICE_START_PENDING => {
                            println!("[*] Service is pending, wait a moment...");
                            std::thread::sleep(std::time::Duration::from_millis(500));
                        }
                        _ => match start_service(&self.config.service_name) {
                            Ok(()) => println!("[+] Service started"),
                            Err(e)
                            if matches!(
                                    e.raw_os_error(),
                                    Some(1056 | 1058 | 1072 | 1073 | 1053)
                                ) =>
                                {
                                    println!(
                                        "[*] Start ignored (code {:?}), continue...",
                                        e.raw_os_error()
                                    );
                                }
                            Err(e) => {
                                println!(
                                    "[!] Start failed: {}, continue to open device...",
                                    e
                                );
                            }
                        },
                    }
                } else {
                    let _ = start_service(&self.config.service_name);
                }

                let _ = self.try_update_config(mgr.0);
            }
            Err(_) => {
                println!("[*] Service not found or not openable, installing...");
                match self.install() {
                    Ok(()) => println!("[+] Service installed"),
                    Err(e) if e.raw_os_error() == Some(1073) => {
                        println!("[*] Service already exists (race), continue...");
                    }
                    Err(e) if e.raw_os_error() == Some(1072) => {
                        println!(
                            "[*] Install got 1072 (marked for deletion), continue to open device..."
                        );
                    }
                    Err(e) => {
                        println!(
                            "[!] Install failed: {}, continue to open device...",
                            e
                        );
                    }
                }

                match start_service(&self.config.service_name) {
                    Ok(()) => println!("[+] Service started"),
                    Err(e) => {
                        println!(
                            "[!] Start after install failed: {}, continue...",
                            e
                        );
                    }
                }
            }
        }

        Ok(())
    }
}