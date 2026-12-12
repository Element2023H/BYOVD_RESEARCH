// ioctl_client.rs
use std::ffi::c_void;
use std::io;
use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_NONE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;

use crate::ioctl::{IoctlDriverConfig, IoctlDriverManager};
use crate::utils::{to_wide, StartType};

/// start
fn is_start_ignorable(err: &io::Error) -> bool {
    matches!(
        err.raw_os_error(),
        Some(1056 | 1058 | 1072 | 1073 | 1053)
    )
}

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
    ) -> io::Result<Self> {
        let path = driver_path.as_ref();
        if !path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Driver file not found: {:?}", path),
            ));
        }

        let config = IoctlDriverConfig::new(service_name, path)
            .with_display_name(display_name)
            .with_start_type(StartType::Demand);

        let manager = IoctlDriverManager::new(config);

        // ----- install -----
        match manager.install() {
            Ok(()) => println!("[+] Service installed"),
            Err(e) if e.raw_os_error() == Some(1073) => {
                println!("[*] Service already exists, reusing...");
            }
            Err(e) if e.raw_os_error() == Some(1072) => {
                println!("[!] Service marked for deletion, please reboot first.");
                return Err(e);
            }
            Err(e) => return Err(e),
        }

        // ----- start -----
        match manager.start() {
            Ok(()) => println!("[+] Service started"),
            Err(e) if is_start_ignorable(&e) => {
                println!(
                    "[*] Start ignored (code {:?}), continue...",
                    e.raw_os_error()
                );
            }
            Err(e) => {
                println!(
                    "[!] Start failed: {}, but continue to try open device",
                    e
                );
            }
        }

        // ----- open device -----
        let device_w = to_wide(device_path);
        let h_device = unsafe {
            CreateFileW(
                PCWSTR(device_w.as_ptr()),
                0x80000000 | 0x40000000, // GENERIC_READ | GENERIC_WRITE
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        }
            .map_err(|e| {
                let io_err = io::Error::from(e);
                println!("[-] Failed to open device. Error: {}", io_err);
                io_err
            })?;

        println!("[+] {} installed and started", log_name);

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

    pub fn uninstall(&mut self) -> io::Result<()> {
        if self.uninstalled {
            return Ok(());
        }
        self.close_handle();
        let _ = self.manager.stop();
        match self.manager.uninstall() {
            Ok(()) => {}
            Err(e) if e.raw_os_error() == Some(1072) => {
            }
            Err(e) => return Err(e),
        }
        self.uninstalled = true;
        Ok(())
    }

    pub fn device_io_control(&self, ioctl: u32, in_buf: &[u8]) -> io::Result<()> {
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
                    let io_err = io::Error::from(e);
                    println!("[-] Failed to kill process. Error: {}", io_err);
                    io_err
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