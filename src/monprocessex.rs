// monprocessex.rs
use std::path::Path;

use crate::ioctl_client::DriverClient;
use crate::error::Result;

const IOCTL_KILL_PROCESS: u32 = 0x22400C;

pub struct MonProcessEXClient {
    inner: DriverClient,
}

impl MonProcessEXClient {
    pub fn new(driver_path: impl AsRef<Path>) -> Result<Self> {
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
    pub fn uninstall(&mut self) -> Result<()> {
        self.inner.uninstall()
    }

    pub fn try_kill_process(&self, target_pid: u32) -> Result<()> {
        self.inner
            .device_io_control(IOCTL_KILL_PROCESS, &target_pid.to_le_bytes())
    }

    pub fn kill_process(&self, target_pid: u32) -> Result<()> {
        self.try_kill_process(target_pid)
    }
}