use crate::ioctl::{IoctlDriverConfig, IoctlDriverManager};
use crate::utils::StartType;
use std::ffi::c_void;
use std::io;
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_NONE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::w;

pub struct MonProcessEXClient {
    manager: IoctlDriverManager,
    uninstalled: bool,
    h_device: HANDLE,
}

const IOCTL_KILL_PROCESS: u32 = 0x22400C;

impl MonProcessEXClient {
    pub fn new(driver_path: impl AsRef<Path>) -> io::Result<Self> {
        let path = driver_path.as_ref();
        if !path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Driver file not found: {:?}", path),
            ));
        }

        let config = IoctlDriverConfig::new("MonProcessEX", path)
            .with_display_name("MonProcessEX")
            .with_start_type(StartType::Demand);

        let manager = IoctlDriverManager::new(config);

        match manager.install() {
            Ok(_) => println!("[+] Service installed"),
            Err(e) => {
                if e.raw_os_error() != Some(1073) {
                    return Err(e);
                }
                println!("[*] Service already exists, reusing...");
            }
        }

        match manager.start() {
            Ok(_) => println!("[+] Service started"),
            Err(e) => {
                if e.raw_os_error() != Some(1056) {
                    let _ = manager.uninstall();
                    return Err(e);
                }
                println!("[*] Service already running...");
            }
        }

        // 
        let h_device = unsafe {
            CreateFileW(
                w!(r"\\.\MonProcessEX"),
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

        println!("[+] MonProcessEX installed and started");
        Ok(Self {
            manager,
            uninstalled: false,
            h_device,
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
        self.manager.uninstall()?;
        self.uninstalled = true;
        Ok(())
    }

    pub fn kill_process(&self, target_pid: u32) -> io::Result<()> {
        unsafe {
            let mut bytes_returned: u32 = 0;
            DeviceIoControl(
                self.h_device,
                IOCTL_KILL_PROCESS,
                Some(&target_pid as *const u32 as *const c_void),
                std::mem::size_of::<u32>() as u32,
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

            Ok(())
        }
    }
}

impl Drop for MonProcessEXClient {
    fn drop(&mut self) {
        if !self.uninstalled {
            if let Err(e) = self.uninstall() {
                eprintln!("[!] Warning: failed to uninstall MonProcessEX: {}", e);
            } else {
                println!("[*] MonProcessEX uninstalled automatically");
            }
        }
        self.close_handle();
    }
}
