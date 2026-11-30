// ioctl.rs
use std::io;
use std::path::{Path, PathBuf};
use crate::utils::{
    ScHandleGuard, StartType, open_sc_manager, open_service, start_service, stop_service, to_wide,
};
use windows::Win32::Foundation::{ERROR_SERVICE_EXISTS};
use windows::core::PCWSTR;
use windows::Win32::System::Services::{
    ChangeServiceConfigW, CreateServiceW, DeleteService, SERVICE_ALL_ACCESS, SERVICE_ERROR_NORMAL,
    SERVICE_KERNEL_DRIVER,
};

/// Configuration for a legacy IOCTL kernel driver.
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
                    let _service_guard = ScHandleGuard(handle);
                }
                Err(error) if error.code().0 as u32 == ERROR_SERVICE_EXISTS.0 as u32 => {
                    let existing_service = open_service(sc_manager.0, &self.config.service_name)?;

                    let ok = ChangeServiceConfigW(
                        existing_service.0,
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
                    );
                    ok.map_err(io::Error::from)?;
                }
                Err(error) => return Err(io::Error::from(error)),
            }
        }
        Ok(())
    }

    pub fn start(&self) -> io::Result<()> {
        start_service(&self.config.service_name)
    }

    // pub fn install_and_start(&self) -> io::Result<()> {
    //     self.install()?;
    //     self.start()
    // }

    pub fn stop(&self) -> io::Result<()> {
        stop_service(&self.config.service_name)
    }

    pub fn uninstall(&self) -> io::Result<()> {
        let _ = self.stop();

        let sc_manager = open_sc_manager()?;
        let service = open_service(sc_manager.0, &self.config.service_name)?;

        unsafe {
            DeleteService(service.0).map_err(io::Error::from)?;
        }
        Ok(())
    }
}
