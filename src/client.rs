use crate::error::{DriverError, Result};
use crate::filelock::FileLockClient;
use crate::kvcore::KvCoreClient;
use crate::monprocessex::MonProcessEXClient;
use crate::usafe::UsafeClient;
use crate::rcflctrl::RCFlCtrlClient;
use std::path::Path;

pub trait DriverOperations {
    fn driver_name(&self) -> &'static str;
    fn kill_process(&self, target_pid: u32) -> Result<()>;

    fn execute_kill(&self, target_pid: u32) {
        self.execute_kill_with_name(target_pid, None);
    }

    fn execute_kill_all(&self, target_pid: u32, process_name: String) {
        self.execute_kill_with_name(target_pid, Some(process_name));
    }

    fn execute_kill_with_name(&self, target_pid: u32, process_name: Option<String>) {
        match self.kill_process(target_pid) {
            Ok(()) => {
                if let Some(name) = process_name {
                    println!(
                        "[+] [{}] Successfully killed PID {} Process Name: {}",
                        self.driver_name(),
                        target_pid,
                        name
                    );
                } else {
                    println!(
                        "[+] [{}] Successfully killed PID {}",
                        self.driver_name(),
                        target_pid
                    );
                }
            }
            Err(DriverError::MarkedForDeletion) => {
                println!("[!] Service marked for deletion, please reboot first.");
            }
            Err(e) => {
                if let Some(name) = process_name {
                    println!(
                        "[!] [{}] Failed to kill process {}: {} process name: {}",
                        self.driver_name(),
                        target_pid,
                        name,
                        e
                    );
                } else {
                    println!(
                        "[!] [{}] Failed to kill process {}: {}",
                        self.driver_name(),
                        target_pid,
                        e
                    );
                }
            }
        }
    }
}

macro_rules! impl_driver_ops {
    ($client_type:ty, $name:expr) => {
        impl DriverOperations for $client_type {
            fn driver_name(&self) -> &'static str {
                $name
            }

            fn kill_process(&self, target_pid: u32) -> Result<()> {
                self.kill_process(target_pid).map_err(Into::into)
            }
        }
    };
}

impl_driver_ops!(MonProcessEXClient, "MonProcessEX");
impl_driver_ops!(RCFlCtrlClient, "RCFlCtrl");
impl_driver_ops!(FileLockClient, "FileLockClient");
impl_driver_ops!(KvCoreClient, "KvCoreClient");
impl_driver_ops!(UsafeClient, "UsafeClient");


pub fn create_driver_client<P: AsRef<Path>>(
    driver_file_name: &str,
    service_name: &str,
    driver_path: P,
) -> Result<Box<dyn DriverOperations>> {
    match driver_file_name.to_ascii_lowercase().as_str() {
        "monprocessex.sys" => Ok(Box::new(MonProcessEXClient::new(driver_path)?)),
        "rcflctrl.sys" => Ok(Box::new(RCFlCtrlClient::new(driver_path)?)),
        "filelock.sys" => Ok(Box::new(FileLockClient::new(service_name, driver_path)?)),
        "kvcore.sys" => Ok(Box::new(KvCoreClient::new(service_name, driver_path)?)),
        "usafe.sys" => Ok(Box::new(UsafeClient::new(service_name, driver_path)?)),
        _ => Err(DriverError::UnsupportedDriver(driver_file_name.to_string())),
    }
}
