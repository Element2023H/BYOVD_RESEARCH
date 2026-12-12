# BYOVD_RESEARCH

[English](ReadMe.md) | [简体中文](ReadMe_CN.md)

**BYOVD_RESEARCH** 是一个面向 Windows 的 Rust 研究项目，用于研究与特定内核驱动的通信（Bring Your Own Vulnerable Driver 技术）。

项目提供了驱动服务管理功能，以及基于 **Minifilter 通信端口** 和 **设备 I/O 控制（IOCTL）** 的客户端接口。

⚠️ **仅供研究使用** 
— 本项目不是通用工具。当前实现支持通过内核驱动请求终止进程，可能导致数据丢失或系统不稳定。
**严禁用于违法用途，违者自行承担法律责任**。

## 功能特性

- 驱动服务的安装、启动、停止与清理
- Minifilter 通信端口客户端
- 设备 I/O 控制（IOCTL）客户端
- 通过指定驱动实现进程终止
- 纯 Rust 实现（2024 edition）

## 支持的驱动

| Driver              | Type                | Description                      | CVE |
|:---:|:---:|:---:| :---: |
| `FileLock.sys`      | Minifilter          | Process termination via port     | N/A|
| `usafe.sys`         | Minifilter          | Process termination via port     | CVE-2026-142711 |
| `kvcore.sys`        | Minifilter          | Process termination via port     | CVE-2026-19193|
| `MonProcessEX.sys`  | Device I/O (IOCTL)  | Process termination via IOCTL    | N/A |

驱动二进制文件位于 `drivers/` 目录下。

**USAFE POC**
![usafe](./pics/usafe.jpg)

## 使用方法

```powershell
# 需要以管理员权限运行
BYOVD_RESEARCH.exe <驱动名称> <PID>

# 示例
BYOVD_RESEARCH.exe usafe.sys 1234
BYOVD_RESEARCH.exe FileLock.sys 5678
BYOVD_RESEARCH.exe MonProcessEX.sys 9012
```

**Show**

- Kill Pre
![Kill pre](./pics/Kill%20Pre.png)

- Kill Post
![Kill Post](./pics/Kill%20Post.png)


程序会自动完成以下操作：
1.在可执行文件同目录查找对应驱动
2.安装并启动驱动服务
3.与驱动建立通信
4.请求终止指定进程

## 编译构建

**环境要求：**
- Windows
- Rust（2024 edition）
- 驱动相关操作需要管理员权限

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
- [CVE-2026-142711](https://www.cve.org/CVERecord?id=CVE-2026-142711)
- [CVE-2026-142711 POC](https://github.com/Element2023H/USafe-CVE-2026-142711)

## 许可证

本项目采用 GNU Affero 通用公共许可证第 3 版（AGPL-3.0）。完整许可证文本请参阅 [`LICENSE`](LICENSE)。
