# BYOVD_RESEARCH

[English](ReadMe.md) | [简体中文](ReadMe_CN.md)

BYOVD_RESEARCH is a Windows-focused Rust research project for studying communication with selected kernel drivers. It includes driver-service management and client-side interfaces for both minifilter communication ports and device I/O control.

## Project scope

The source demonstrates how a user-mode Rust program manages kernel-driver services, connects to driver interfaces, exchanges messages, and cleans up handles and services. The repository includes sample driver binaries for `FileLock`, `MonProcessEX`, `kvcore`, and `usafe` in `drivers/`.

This is research code, not a general-purpose driver management tool. Its current implementation includes operations that can request termination of a process through a kernel driver. Such operations can cause data loss or system instability.

## Source layout

| Path | Description |
| --- | --- |
| `src/main.rs` | Command-line entry point and client selection |
| `src/minifilter.rs`, `src/filterport.rs` | Minifilter service lifecycle and communication-port client |
| `src/ioctl.rs` | Kernel-driver service management for device I/O clients |
| `src/filelock.rs`, `src/usafe.rs`, `src/kvcore.rs` | Minifilter communication clients |
| `src/monprocessex.rs` | Device I/O client |
| `src/utils.rs` | Windows service and string-conversion helpers |
| `drivers/` | Driver binaries included with the repository |

## Platform and dependencies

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

## License

This project is licensed under the GNU Affero General Public License v3.0 (AGPL-3.0). See [`LICENSE`](LICENSE) for the full license text.
