// kvcore.rs
use crate::minifilter::{MinifilterConfig, MinifilterManager};
use crate::utils::{StartType, to_wide_chars};
use std::io;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, S_OK};
use windows_sys::Win32::Storage::InstallableFileSystems::{
    FilterConnectCommunicationPort, FilterSendMessage,
};

const PORT_NAME: &str = "\\KvCorePortX0";

const CMD_KILL_PROCESS: u32 = 0x1D;

/// Fixed-size request buffer for KvCore (must be 0x68 bytes)
/// Layout:
///   +0x00 : u32  command (0x1D)
///   +0x18 : u32  target pid
///   rest  : zero
const MSG_SIZE: usize = 0x68;

pub struct KvCoreClient {
    driver_manager: MinifilterManager,
    h_port: HANDLE,
    uninstalled: bool,
}

impl KvCoreClient {
    /// Install and start the driver
    /// then connect to the communication port.
    pub fn new(service_name: &str, driver_path: impl AsRef<Path>) -> io::Result<Self> {
        let path = driver_path.as_ref();
        if !path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Driver file not found: {:?}", path),
            ));
        }

        let config =
            MinifilterConfig::new(service_name, path, "320000").with_start_type(StartType::Demand);
        let driver_manager = MinifilterManager::new(config);

        match driver_manager.install_and_start() {
            Ok(_) => println!("[+] Driver installed and started"),
            Err(error) => return Err(error),
        }

        // Connect to the communication port
        let h_port = match Self::connect_port() {
            Ok(h) => {
                println!("[+] Connected to {}", PORT_NAME);
                h
            }
            Err(e) => {
                return Err(io::Error::new(
                    e.kind(),
                    format!(
                        "Failed to connect to driver port: {}. Driver may not be running.",
                        e
                    ),
                ));
            }
        };

        Ok(Self {
            driver_manager,
            h_port,
            uninstalled: false,
        })
    }

    fn connect_port() -> io::Result<HANDLE> {
        unsafe {
            let port_name_wide = to_wide_chars(PORT_NAME);
            let mut h_port: HANDLE = null_mut();
            let status = FilterConnectCommunicationPort(
                port_name_wide.as_ptr(),
                0,
                null(),
                0,
                null(),
                &mut h_port,
            );
            if status != S_OK {
                return Err(io::Error::other(format!(
                    "FilterConnectCommunicationPort failed: 0x{:08X}",
                    status as u32
                )));
            }
            Ok(h_port)
        }
    }

    /// Send raw message (exactly MSG_SIZE bytes)
    fn send_raw(&self, msg: &[u8]) -> io::Result<()> {
        debug_assert_eq!(msg.len(), MSG_SIZE);

        let mut bytes_returned: u32 = 0;
        unsafe {
            let status = FilterSendMessage(
                self.h_port,
                msg.as_ptr() as *const _,
                msg.len() as u32,
                null_mut(),
                0,
                &mut bytes_returned,
            );
            if status == S_OK {
                Ok(())
            } else {
                Err(io::Error::other(format!(
                    "FilterSendMessage failed: 0x{:08X}",
                    status as u32
                )))
            }
        }
    }

    /// Kill the specified process.
    ///
    /// Request buffer layout (size must be 0x68):
    ///   +0x00 : u32  CMD_KILL_PROCESS (0x1D)
    ///   +0x18 : u32  target pid
    ///   rest  : 0
    pub fn kill_process(&self, target_pid: u32) -> io::Result<()> {
        let mut buf = [0u8; MSG_SIZE];

        // command at offset 0
        buf[0..4].copy_from_slice(&CMD_KILL_PROCESS.to_le_bytes());

        // pid at offset 0x18
        buf[0x18..0x1C].copy_from_slice(&target_pid.to_le_bytes());

        self.send_raw(&buf)?;
        println!("[+] Process {} terminated", target_pid);
        Ok(())
    }

    pub fn uninstall(&mut self) -> io::Result<()> {
        if self.uninstalled {
            return Ok(());
        }

        self.close_handle();

        self.driver_manager.uninstall()?;
        self.uninstalled = true;
        println!("[*] KvCore driver uninstalled");
        Ok(())
    }

    fn close_handle(&mut self) {
        unsafe {
            if !self.h_port.is_null() {
                CloseHandle(self.h_port);
                self.h_port = null_mut();
                println!("[*] Port closed");
            }
        }
    }
}

impl Drop for KvCoreClient {
    fn drop(&mut self) {
        // Close the communication port handle first
        self.close_handle();

        // Only uninstall automatically if it hasn't been manually uninstalled
        if !self.uninstalled {
            if let Err(e) = self.uninstall() {
                eprintln!("[!] Warning: failed to uninstall KvCore: {}", e);
            } else {
                println!("[*] KvCore uninstalled automatically");
            }
        }
    }
}
