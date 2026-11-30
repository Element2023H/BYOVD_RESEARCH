// filterport.rs
use crate::minifilter::{MinifilterConfig, MinifilterManager};
use crate::utils::{to_wide_chars, StartType};
use std::io;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, S_OK};
use windows_sys::Win32::Storage::InstallableFileSystems::{
    FilterConnectCommunicationPort, FilterSendMessage,
};

pub struct FilterPortClient {
    pub driver_manager: MinifilterManager,
    pub h_port: HANDLE,
    pub uninstalled: bool,
}

impl FilterPortClient {
    /// register and start the minifilter driver, then connect to the filter port
    pub fn new(
        service_name: &str,
        driver_path: impl AsRef<Path>,
        altitude: &str,
        port_name: &str,
    ) -> io::Result<Self> {
        let path = driver_path.as_ref();
        if !path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Driver file not found: {:?}", path),
            ));
        }

        let config = MinifilterConfig::new(service_name, path, altitude)
            .with_start_type(StartType::Demand);
        let driver_manager = MinifilterManager::new(config);

        driver_manager.install_and_start()?;
        println!("[+] Driver installed and started");

        let h_port = Self::connect_port(port_name)?;
        println!("[+] Connected to {}", port_name);

        Ok(Self {
            driver_manager,
            h_port,
            uninstalled: false,
        })
    }

    fn connect_port(port_name: &str) -> io::Result<HANDLE> {
        unsafe {
            let port_name_wide = to_wide_chars(port_name);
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

    /// send a message (no return data)
    pub fn send_raw(&self, msg: &[u8]) -> io::Result<()> {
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

    /// send a message and receive return data (unsafe usage)
    pub fn send_raw_with_out(&self, msg: &[u8], out_cap: usize) -> (i32, Vec<u8>) {
        let mut out_buf = vec![0u8; out_cap];
        let mut bytes_returned: u32 = 0;

        unsafe {
            let status = FilterSendMessage(
                self.h_port,
                msg.as_ptr() as *const _,
                msg.len() as u32,
                out_buf.as_mut_ptr() as *mut _,
                out_cap as u32,
                &mut bytes_returned,
            );

            if status == S_OK {
                out_buf.truncate(bytes_returned as usize);
                (status, out_buf)
            } else {
                (status, Vec::new())
            }
        }
    }

    pub fn close_handle(&mut self) {
        unsafe {
            if !self.h_port.is_null() {
                CloseHandle(self.h_port);
                self.h_port = null_mut();
                println!("[*] Port closed");
            }
        }
    }

    pub fn uninstall(&mut self) -> io::Result<()> {
        if self.uninstalled {
            return Ok(());
        }
        self.close_handle();
        self.driver_manager.uninstall()?;
        self.uninstalled = true;
        println!("[*] Driver uninstalled");
        Ok(())
    }
}

impl Drop for FilterPortClient {
    fn drop(&mut self) {
        self.close_handle();
        if !self.uninstalled {
            if let Err(e) = self.uninstall() {
                eprintln!("[!] Warning: failed to uninstall: {}", e);
            }
        }
    }
}