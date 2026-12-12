# BYOVD_RESEARCH

[English](ReadMe.md) | [简体中文](ReadMe_CN.md)

**BYOVD_RESEARCH** is a Windows-focused Rust research project for studying communication with selected kernel drivers (Bring Your Own Vulnerable Driver techniques).

It provides driver service management and client-side interfaces for both **Minifilter communication ports** and **Device I/O Control (IOCTL)**.

> ⚠️ **Research only** 
> — This is not a general-purpose tool. The current implementation can request process termination through kernel drivers, which may cause data loss or system instability.




## Features

- Driver service installation, start, stop and cleanup
- Minifilter communication port clients
- Device I/O Control (IOCTL) clients
- Process termination via selected drivers
- Written in pure Rust (edition 2024)

## Supported Drivers

| Driver              | Type                | Description                      | CVE |
|:---:|:---:|:---:| :---: |
| `FileLock.sys`      | Minifilter          | Process termination via port     | N/A|
| `usafe.sys`         | Minifilter          | Process termination via port     | CVE-2026-142711 |
| `kvcore.sys`        | Minifilter          | Process termination via port     | CVE-2026-19193|
| `MonProcessEX.sys`  | Device I/O (IOCTL)  | Process termination via IOCTL    | N/A |

Driver binaries are located in the `drivers/` directory.

**USAFE POC**
![usafe](./pics/usafe.jpg)

## Usage

```powershell
# Run as Administrator
BYOVD_RESEARCH.exe <driver-name> <PID>

# Examples
BYOVD_RESEARCH.exe usafe.sys 1234
BYOVD_RESEARCH.exe FileLock.sys 5678
BYOVD_RESEARCH.exe MonProcessEX.sys 9012
```

**Show**

- Kill Pre
![Kill pre](./pics/Kill%20Pre.png)

- Kill Post
![Kill Post](./pics/Kill%20Post.png)



The tool will automatically:
1.Locate the driver next to the executable
2.Install and start the corresponding service
3.Communicate with the driver
4.Request termination of the specified process


## Build

**Requirements:**

- Windows
- Rust 2024 edition
- Dependencies are declared in [`Cargo.toml`](Cargo.toml) and locked in [`Cargo.lock`](Cargo.lock).

Build the project with Rust and Cargo installed:

```powershell
cargo build --release
```

The code uses Windows APIs for service control, registry configuration, minifilter communication, and device I/O. Driver installation and service control require elevated privileges.

## Safety notice

- Use only in an isolated test environment that you own or are explicitly authorized to assess.
- Do not run this project or load its drivers on production systems.
- Inspect the source and verify each driver binary's origin and behavior before any testing.
- The authors and contributors accept no responsibility for damage, data loss, or unauthorized use.

## Related project

- [UsingBYOVD](https://github.com/The-Sword-of-Constantine/UsingBYOVD)
- [CVE-2026-142711](https://www.cve.org/CVERecord?id=CVE-2026-142711)
- [CVE-2026-142711 POC](https://github.com/Element2023H/USafe-CVE-2026-142711)


## License

This project is licensed under the GNU Affero General Public License v3.0 (AGPL-3.0). See [`LICENSE`](LICENSE) for the full license text.
