use crate::error::{DriverError, Result};
use crate::minifilter::{MinifilterConfig, MinifilterManager};
use crate::utils::{StartType, to_wide};
use std::ffi::c_void;
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::InstallableFileSystems::{
    FilterConnectCommunicationPort, FilterSendMessage,
};
use windows::core::{HRESULT, PCWSTR};

pub struct FilterPortClient {
    manager: MinifilterManager,
    port: HANDLE,
    uninstalled: bool,
}

impl FilterPortClient {
    pub fn new(
        service_name: &str,
        driver_path: impl AsRef<Path>,
        altitude: &str,
        port_name: &str,
    ) -> Result<Self> {
        let path = driver_path.as_ref();
        if !path.exists() {
            return Err(DriverError::DriverNotFound(path.display().to_string()));
        }

        let config =
            MinifilterConfig::new(service_name, path, altitude).with_start_type(StartType::Demand);
        let manager = MinifilterManager::new(config);

        // Install and start the driver, handling the "marked for deletion" case
        match manager.install_and_start() {
            Ok(()) => println!("[+] Driver installed and started"),
            Err(DriverError::MarkedForDeletion) => {
                println!("[!] Service marked for deletion (1072), trying again after cleanup...");
                
                manager.install_and_start()?;
                println!("[+] Driver installed and started after cleanup");
            }
            Err(e) => return Err(e),
        }

        // Connect to the port
        let port = match Self::connect_port(port_name) {
            Ok(p) => p,
            Err(e) => {
                let _ = manager.uninstall();
                return Err(e);
            }
        };
        println!("[+] Connected to {port_name}");

        Ok(Self {
            manager,
            port,
            uninstalled: false,
        })
    }

    fn connect_port(name: &str) -> Result<HANDLE> {
        let wide = to_wide(name);
        unsafe {
            FilterConnectCommunicationPort(
                PCWSTR(wide.as_ptr()),
                0u32, // dwOptions
                None, // lpContext
                0u16, // wSizeOfContext
                None, // lpSecurityAttributes
            )
                .map_err(|e| e.into())
        }
    }

    pub fn send_raw(&self, msg: &[u8]) -> Result<()> {
        if self.port.is_invalid() {
            return Err(DriverError::PortNotConnected);
        }

        let mut returned = 0u32;
        unsafe {
            FilterSendMessage(
                self.port,
                msg.as_ptr() as *const c_void,
                msg.len() as u32,
                None, // 无输出缓冲区
                0,
                &mut returned,
            )
                .map_err(DriverError::Windows)?;
        }
        Ok(())
    }

    pub fn send_raw_with_out(&self, msg: &[u8], capacity: usize) -> Result<Vec<u8>> {
        if self.port.is_invalid() {
            return Err(DriverError::PortNotConnected);
        }

        let mut buf = vec![0u8; capacity];
        let mut returned = 0u32;

        unsafe {
            FilterSendMessage(
                self.port,
                msg.as_ptr() as *const c_void,
                msg.len() as u32,
                Some(buf.as_mut_ptr() as *mut c_void),
                capacity as u32,
                &mut returned,
            )
            .map_err(DriverError::Windows)?;
        }


        buf.truncate(returned as usize);
        Ok(buf)
    }

    pub fn send_raw_with_out_hresult(&self, msg: &[u8], capacity: usize) -> (HRESULT, Vec<u8>) {
        match self.send_raw_with_out(msg, capacity) {
            Ok(data) => (HRESULT(0), data),
            Err(e) => {
                let hr = match e {
                    DriverError::Windows(err) => err.code(),
                    _ => HRESULT(-1),
                };
                (hr, Vec::new())
            }
        }
    }

    pub fn uninstall(&mut self) -> Result<()> {
        if self.uninstalled {
            return Ok(());
        }
        self.close_port();
        self.manager.uninstall()?;
        self.uninstalled = true;
        println!("[*] Driver uninstalled");
        Ok(())
    }

    fn close_port(&mut self) {
        if !self.port.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.port);
            }
            self.port = HANDLE::default();
            println!("[*] Port closed");
        }
    }
}

impl Drop for FilterPortClient {
    fn drop(&mut self) {
        self.close_port();
        if !self.uninstalled {
            self.uninstalled = true;
            let _ = self.manager.uninstall();
        }
    }
}