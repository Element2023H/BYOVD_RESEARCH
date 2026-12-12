// rcflctrl
use std::io;
use std::path::Path;

use crate::ioctl_client::DriverClient;
use crate::error::Result;

const IOCTL_KILL_PROCESS: u32 = 0x85000158;

pub struct RCFlCtrlClient {
    inner: DriverClient,
}

impl RCFlCtrlClient {
    pub fn new(driver_path: impl AsRef<Path>) -> io::Result<Self> {
        Ok(Self {
            inner: DriverClient::open(
                "RCFlCtrl",
                "RCFlCtrl",
                r"\\.\RCFlCtrl", 
                driver_path,
                "RCFlCtrl",
            )?,
        })
    }

    #[allow(dead_code)]
    pub fn uninstall(&mut self) -> Result<()> {
        self.inner.uninstall()
    }

    pub fn try_kill_process(&self, target_pid: u32) -> Result<()> {
        
        let mut buf = [0u8; 8];
        buf[0..4].copy_from_slice(&target_pid.to_le_bytes());
        self.inner.device_io_control(IOCTL_KILL_PROCESS, &buf)
    }

    pub fn kill_process(&self, target_pid: u32) -> Result<()> {
        self.try_kill_process(target_pid)
    }
}