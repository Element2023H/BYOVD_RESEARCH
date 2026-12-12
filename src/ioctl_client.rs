// ioctl_client.rs
use std::ffi::c_void;
use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_NONE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;

use crate::error::{DriverError, Result};
use crate::ioctl::{IoctlDriverConfig, IoctlDriverManager};
use crate::utils::{to_wide, StartType};

pub struct DriverClient {
    manager: IoctlDriverManager,
    uninstalled: bool,
    h_device: HANDLE,
    log_name: &'static str,
}

impl DriverClient {
    pub fn open(
        service_name: &str,
        display_name: &str,
        device_path: &str,
        driver_path: impl AsRef<Path>,
        log_name: &'static str,
    ) -> Result<Self> {
        let path = driver_path.as_ref();
        if !path.exists() {
            return Err(DriverError::DriverNotFound(format!("{:?}", path)));
        }

        let config = IoctlDriverConfig::new(service_name, path)
            .with_display_name(display_name)
            .with_start_type(StartType::Demand);

        let manager = IoctlDriverManager::new(config);
        
        manager.install_and_start()?;

        let device_w = to_wide(device_path);
        let h_device = unsafe {
            CreateFileW(
                PCWSTR(device_w.as_ptr()),
                0x80000000 | 0x40000000,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        }
            .map_err(|e| {
                let io_err = std::io::Error::from(e);
                println!("[-] Failed to open device. Error: {}", io_err);
                DriverError::from_io(io_err)
            })?;

        println!("[+] {} ready (device opened)", log_name);

        Ok(Self {
            manager,
            uninstalled: false,
            h_device,
            log_name,
        })
    }

    fn close_handle(&mut self) {
        if !self.h_device.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.h_device);
            }
            self.h_device = INVALID_HANDLE_VALUE;
        }
    }

    pub fn uninstall(&mut self) -> Result<()> {
        if self.uninstalled {
            return Ok(());
        }
        self.close_handle();
        let _ = self.manager.stop();
        match self.manager.uninstall() {
            Ok(()) => {}
            Err(e) if e.raw_os_error() == Some(1072) => {
               
            }
            Err(e) => return Err(DriverError::from_io(e)),
        }
        self.uninstalled = true;
        Ok(())
    }

    pub fn device_io_control(&self, ioctl: u32, in_buf: &[u8]) -> Result<()> {
        let mut bytes_returned = 0u32;
        unsafe {
            DeviceIoControl(
                self.h_device,
                ioctl,
                Some(in_buf.as_ptr() as *const c_void),
                in_buf.len() as u32,
                None,
                0,
                Some(&mut bytes_returned),
                None,
            )
                .map_err(|e| {
                    let io_err = std::io::Error::from(e);
                    println!("[-] Failed to kill process. Error: {}", io_err);
                    DriverError::from_io(io_err)
                })?;
        }
        Ok(())
    }
}

impl Drop for DriverClient {
    fn drop(&mut self) {
        if !self.uninstalled {
       
            if let Err(e) = self.uninstall() {
                eprintln!(
                    "[!] Warning: failed to uninstall {}: {}",
                    self.log_name, e
                );
            } else {
                println!("[*] {} uninstalled automatically", self.log_name);
            }
        }
        self.close_handle();
    }
}