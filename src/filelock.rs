// filelock.rs
use crate::minifilter::{MinifilterConfig, MinifilterManager};
use crate::utils::{to_wide_chars, StartType};
use std::io;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, S_OK};
use windows_sys::Win32::Storage::InstallableFileSystems::{
    FilterConnectCommunicationPort, FilterSendMessage,
};

const PORT_NAME: &str = "\\eFileLockPort";

const CMD_START_RELATE: i32 = 0x0A;
const CMD_STOP_RELATE: i32 = 0x0B;
const CMD_KILL_PROCESS: i32 = 0x16;

/// calculate the password needed for StartRelate (reverse-engineered from driver sub_3D720)
fn relate_password(pid: u32) -> u32 {
    let r13 = pid;
    let mut ebp = 0x450e;
    let mut esi = ((r13.wrapping_add(0x450e)) ^ 0xfffff6fd) | 0x56b4;
    esi = esi.wrapping_add(0x1221);
    let mut ebx = r13 & ebp;
    let edi = 0x122u32 << (r13 & 31);
    let r12 = 0x123u32.wrapping_sub(((esi.wrapping_sub(0x50)) & 0x202) | 0xe90f4);
    ebx = (ebx ^ r12) | 0x13bb;
    ebp = ebp.wrapping_sub(ebx);
    let ecx = ebp.wrapping_sub(r13);
    let mut r8 = ebp.wrapping_mul(18);
    let mut edx = (((r8 as i64) * 0x2aaaaaab_i64) >> 32) as i32;
    edx >>= 2;
    edx += ((edx as u32) >> 31) as i32;
    r8 = r8.wrapping_sub((edx as u32).wrapping_mul(24));
    let eax = (ebp.wrapping_add(r13).wrapping_add(0xb9)) & 0x122;
    r8 = ((r8 & 0x110) ^ eax) & esi;
    r8 ^= ebp.wrapping_add(0x119);
    r8 |= (ecx.wrapping_add(0x122)) & (ebp.wrapping_sub(0x1165));
    r8 |= (ebp.wrapping_add(0x1055)) & edi & r12;
    r8
}

#[repr(C, packed)]
struct RelateMsg {
    cmd: i32,
    pad: i32,
    pid: u32,
    password: u32,
}

#[repr(C, packed)]
struct KillMsg {
    cmd: i32,
    pad: i32,
    pid: u32,
}

pub struct FileLockClient {
    driver_manager: MinifilterManager,
    h_port: HANDLE,
    uninstalled: bool,
}

impl FileLockClient {
    /// Insall and start the driver, then connect to the communication port.
    pub fn new(service_name: &str, driver_path: impl AsRef<Path>) -> io::Result<Self> {
        let path = driver_path.as_ref();
        if !path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Driver file not found: {:?}", path),
            ));
        }

        let config = MinifilterConfig::new(service_name, path, "320000")
            .with_start_type(StartType::Demand);
        let driver_manager = MinifilterManager::new(config);

        // Install (ignore if already exists)
        match driver_manager.install() {
            Ok(_) => println!("[+] Driver installed"),
            Err(e) if e.raw_os_error() == Some(1073) => {
                println!("[*] Service already exists, reusing...");
            }

            Err(e) if e.raw_os_error() == Some(1072) => {
                // ERROR_SERVICE_MARKED_FOR_DELETE
                println!("[!] Service is marked for deletion (1072). Trying to use currently running instance...");
            }
            
            Err(e) => return Err(e),
        }

        // Start (ignore if already running)
        match driver_manager.start() {
            Ok(_) => println!("[+] Driver started"),
            Err(e) if e.raw_os_error() == Some(1056) => {
                println!("[*] Driver already running");
            }
            Err(e) => {
                println!("[!] Start failed: {} (will try to connect anyway)", e);
            }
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
                    format!("Failed to connect to driver port: {}. Driver may not be running.", e),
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

    /// Send raw message
    fn send_raw(&self, msg: &[u8]) -> io::Result<()> {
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

    /// Register the current process as a trusted process (bypass PID gate)
    pub fn start_relate(&self) -> io::Result<()> {
        let pid = std::process::id();
        let password = relate_password(pid);

        let msg = RelateMsg {
            cmd: CMD_START_RELATE,
            pad: 0,
            pid,
            password,
        };

        let bytes = unsafe {
            std::slice::from_raw_parts(
                &msg as *const _ as *const u8,
                std::mem::size_of::<RelateMsg>(),
            )
        };

        self.send_raw(bytes)?;

        
        println!(
            "[+] StartRelate success (pid={}, password=0x{:x})",
            pid, password
        );
        Ok(())
    }

    /// Clear the trusted process
    pub fn stop_relate(&self) -> io::Result<()> {
        let msg = RelateMsg {
            cmd: CMD_STOP_RELATE,
            pad: 0,
            pid: 0,
            password: 0,
        };

        let bytes = unsafe {
            std::slice::from_raw_parts(
                &msg as *const _ as *const u8,
                std::mem::size_of::<RelateMsg>(),
            )
        };

        self.send_raw(bytes)?;
        println!("[+] StopRelate success");
        Ok(())
    }

    /// End the specified process (automatically handle the PID gate)
    pub fn kill_process(&self, target_pid: u32) -> io::Result<()> {
        // First, try to kill directly
        if self.kill_process_raw(target_pid).is_ok() {
            println!("[+] Process {} terminated (direct)", target_pid);
            return Ok(());
        }

        // If that fails, register ourselves as a trusted process and then kill
        println!("[*] Direct kill failed, trying StartRelate...");
        self.start_relate()?;

        let result = self.kill_process_raw(target_pid);

        // Regardless of success or failure, try to clear the association (keep the environment clean)
        let _ = self.stop_relate();

        result?;
        println!("[+] Process {} terminated (via relate)", target_pid);
        Ok(())
    }

    /// Raw kill process command (without handling the gate)
    fn kill_process_raw(&self, target_pid: u32) -> io::Result<()> {
        let msg = KillMsg {
            cmd: CMD_KILL_PROCESS,
            pad: 0,
            pid: target_pid,
        };

        let bytes = unsafe {
            std::slice::from_raw_parts(
                &msg as *const _ as *const u8,
                std::mem::size_of::<KillMsg>(),
            )
        };

        self.send_raw(bytes)
    }

    pub fn uninstall(&mut self) -> io::Result<()> {
        if self.uninstalled {
            return Ok(());
        }

        self.close_handle();

        self.driver_manager.uninstall()?;
        self.uninstalled = true;
        println!("[*] FileLock driver uninstalled");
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

impl Drop for FileLockClient {
    fn drop(&mut self) {
        // Close the communication port handle first
        self.close_handle();

        // Only uninstall automatically if it hasn't been manually uninstalled
        if !self.uninstalled {
            if let Err(e) = self.uninstall() {
                eprintln!("[!] Warning: failed to uninstall FileLock: {}", e);
            } else {
                println!("[*] FileLock uninstalled automatically");
            }
        }
    }
}