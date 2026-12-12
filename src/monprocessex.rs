// monprocessex.rs
use std::io;
use std::path::Path;

use crate::ioctl_client::DriverClient;

const IOCTL_KILL_PROCESS: u32 = 0x22400C;

pub struct MonProcessEXClient {
    inner: DriverClient,
}

impl MonProcessEXClient {
    pub fn new(driver_path: impl AsRef<Path>) -> io::Result<Self> {
        Ok(Self {
            inner: DriverClient::open(
                "MonProcessEX",
                "MonProcessEX",
                r"\\.\MonProcessEX",
                driver_path,
                "MonProcessEX",
            )?,
        })
    }

    #[allow(dead_code)]
    pub fn uninstall(&mut self) -> io::Result<()> {
        self.inner.uninstall()
    }

    pub fn try_kill_process(&self, target_pid: u32) -> io::Result<()> {
        self.inner
            .device_io_control(IOCTL_KILL_PROCESS, &target_pid.to_le_bytes())
    }
    
    pub fn kill_process(&self, target_pid: u32) -> io::Result<()> {
        self.try_kill_process(target_pid)
    }
}