# BYOVD_RESEARCH

[English](ReadMe.md) | [简体中文](ReadMe_CN.md)

BYOVD_RESEARCH 是一个面向 Windows 的 Rust 研究项目，用于研究与特定内核驱动的通信。项目包含驱动服务管理，以及通过 Minifilter 通信端口和设备 I/O 控制进行交互的客户端代码。

## 项目范围

源码展示了用户态 Rust 程序如何管理内核驱动服务、连接驱动接口、交换消息，并清理句柄和服务。仓库的 `drivers/` 目录包含 `FileLock`、`MonProcessEX`、`kvcore` 和 `usafe` 的示例驱动二进制文件。

这是一份研究代码，并非通用驱动管理工具。当前实现包含通过内核驱动请求终止进程的操作，可能造成数据丢失或系统不稳定。

## 源码结构

| 路径 | 说明 |
| --- | --- |
| `src/main.rs` | 命令行入口和客户端选择 |
| `src/minifilter.rs`、`src/filterport.rs` | Minifilter 服务生命周期管理与通信端口客户端 |
| `src/ioctl.rs` | 设备 I/O 客户端使用的内核驱动服务管理 |
| `src/filelock.rs`、`src/usafe.rs`、`src/kvcore.rs` | Minifilter 通信客户端 |
| `src/monprocessex.rs` | 设备 I/O 客户端 |
| `src/utils.rs` | Windows 服务及字符串转换辅助函数 |
| `drivers/` | 仓库附带的驱动二进制文件 |

## 平台与依赖

- Windows
- Rust 2024 edition
- 依赖声明见 [`Cargo.toml`](Cargo.toml)，锁定版本见 [`Cargo.lock`](Cargo.lock)。

安装 Rust 和 Cargo 后，可使用以下命令构建项目：

```powershell
cargo build --release
```

代码使用 Windows 服务控制、注册表配置、Minifilter 通信和设备 I/O API。安装驱动和控制服务需要提升权限。

## 安全提示

- 仅在你拥有或获明确授权评估的隔离测试环境中使用。
- 请勿在生产系统上运行本项目或加载其中的驱动。
- 测试前应检查源码，并验证每个驱动二进制文件的来源和行为。
- 对于因损坏、数据丢失或未经授权使用而产生的后果，作者和贡献者不承担责任。

## 友情链接

- [UsingBYOVD](https://github.com/The-Sword-of-Constantine/UsingBYOVD)

## 许可证

本项目采用 GNU Affero 通用公共许可证第 3 版（AGPL-3.0）。完整许可证文本请参阅 [`LICENSE`](LICENSE)。
