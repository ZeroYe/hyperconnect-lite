<p align="center">
  <img src="docs/images/logo.svg" width="96" alt="HyperDrop">
</p>

<h1 align="center">HyperDrop · 澎湃快传 (Rust)</h1>

<p align="center">
  <b>Same drop, standalone &amp; ultra-light — native HyperOS / Xiaomi file transfer (50–60 MB/s) &amp; cross-device clipboard sync on macOS &amp; Windows with zero official binaries.</b><br>
  <b>同样的互传，彻底独立更轻盈 —— 纯 Rust 原生驱动多设备同时在线、双向高速互传（实测最快 50–60 MB/s）与跨端剪贴板同步，GPUI + <code>gpui-kit</code> 浅/深色原生界面，零原厂依赖、后台常驻仅 ~22 MB。</b>
</p>

<p align="center">
  <a href="https://github.com/ZeroYe/hyperconnect-lite/releases/latest">下载最新版</a> ·
  <a href="#界面预览">界面预览</a> ·
  <a href="#核心亮点">核心亮点</a> ·
  <a href="#架构与性能基准">性能基准</a> ·
  <a href="#快速安装推荐">快速安装</a> ·
  <a href="#常见问题排查">常见问题</a> ·
  <a href="CHANGELOG.md">更新日志</a>
</p>

<p align="center">
  <img alt="Platform macOS and Windows" src="https://img.shields.io/badge/Platform-macOS%20%7C%20Windows-0078D4">
  <img alt="UI GPUI + gpui-kit" src="https://img.shields.io/badge/UI-GPUI%20%2B%20gpui--kit-8B5CF6">
  <img alt="Peak Speed 50-60 MB/s" src="https://img.shields.io/badge/Peak%20Speed-50--60%20MB%2Fs-F59E0B">
  <img alt="Daemon RAM 20MB" src="https://img.shields.io/badge/RAM-~20%20MB%20(Private%20~2.7%20MB)-16A34A">
  <img alt="Zero Official Dependencies" src="https://img.shields.io/badge/Dependencies-Zero%20(Pure%20Rust)-2563EB">
  <img alt="License MIT" src="https://img.shields.io/badge/License-MIT-0EA5E9">
</p>

> [!WARNING]
> **非官方 / 合规与定位说明**
> - **HyperDrop（澎湃快传）** 为**个人开源、非商业**的独立协议兼容实现，与小米公司无任何隶属、授权或合作关系。
> - 仓库与 Release **不包含**任何小米官方闭源二进制、DLL、驱动或官方 Logo 商标资产；使用本项目自绘双向箭头图标（`docs/images/logo.svg`）。
> - 若电脑仍安装原版小米互联服务，建议先停用/卸载原版，避免双服务端口与会话冲突。
> - **隐私与最小权限**：账号凭证与证书仅保存在本机私有目录（Windows：`%LOCALAPPDATA%\zeroye\hyperdrop\`；macOS：`~/Library/Application Support/io.zeroye.hyperdrop/`，首次启动自动无损迁移旧版 `mi-hyperconnect-lite` 登录凭证与配置），不上传任何第三方服务器；仅绑定本地局域网 IPv4 接口用于 mDNS 发现与加密传输。反馈报告会自动脱敏用户名、令牌与剪贴板内容。

> [!IMPORTANT]
> 本项目底层协议与 framing 定义基于 MIT 开源项目 [ZeroFormStudio/HyperClix](https://github.com/ZeroFormStudio/HyperClix)、[Aurum807/mi-hyperconnect-lite](https://github.com/Aurum807/mi-hyperconnect-lite) 与 `skywind3000/kcp`（详见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)）。

---

## 界面预览

全新 **GPUI + `gpui-kit`** 跨平台原生 GPU 渲染界面，支持 **浅色 / 深色 / 跟随系统** 三态切换、三步引导向导 + 可滚动功能中心 + 独立「发送文件」窗口（支持拖拽高亮、多设备球状直发与完成反馈动效）。

<sub>*使用内置 <code>hyperdrop --preview-step 1|2|3|4|5|6</code> 可在无需登录的情况下离线预览全部 6 个界面状态（<code>4</code> 为日志诊断弹窗，<code>6</code> 为右键紧凑发送模式）。*</sub>

---

## 核心亮点

- **GPUI + `gpui-kit` 现代原生界面（macOS + Windows）**：原生 Metal / DirectX GPU 渲染，事件驱动零空载轮询，支持标题栏一键切换浅色 / 深色 / 跟随系统主题，自动优先使用 `MiSans` / `PingFang SC` / `Microsoft YaHei UI`；macOS 原生红绿灯标题栏 + 菜单栏常驻 + LaunchAgent 自启，Windows 原生标题栏与托盘/资源管理器深度集成。
- **多设备同时在线 & 极轻常驻（实测 ~20 MB 内存 / 专用 ~2.7 MB）**：后台采用 `--daemon` 纯 Rust 多设备并行会话池，手机、平板等多台设备可同时建立 Lyra 会话；关闭 GUI 窗口后 GPU 与字体内存立即归零，空载平均 CPU 低至 **0.00%–0.16%**。
- **开代理 / TUN 也能走物理网卡直连（Windows）**：通过 Windows `GetIpAddrTable` / `GetIfEntry` 过滤 TUN/PPP/虚拟网卡，并在全部 LAN UDP/KCP 与 MiExpress TCP 出站套接字上设置 `IP_UNICAST_IF`，让局域网互传流量绕过 Clash / Mihomo / sing-box 等代理或 TUN 路由直连物理网卡。
- **双模式「发送文件」窗口 + 球状设备排列**：支持拖拽文件/文件夹高亮落区、Windows 资源管理器「发送到 → HyperDrop 发送」及经典菜单「显示更多选项 → 用 HyperDrop 发送」、系统托盘/macOS 菜单栏一键唤起。
- **真双向高速互传（实测最快 `50–60 MB/s`）**：Windows 端通过原生 `wlanapi.dll` 临时接入手机 5 GHz SoftAP（`DIRECT-...`），搭配 `AES-128-GCM` `opt-level=3`、原地加解密与 8 通道异步写入管线，传完自动恢复原 Wi-Fi，全程不断有线网；macOS 与无无线网卡台式机自动走局域网加密直连。
- **旧版无损平滑迁移**：从旧版 `mi-hyperconnect-lite` 升级时，首次运行自动复制原有 `config.json`、小米账号证书与头像缓存至新目录，并自动清理旧自启/右键菜单项，无需重新扫码。
- **设置页内置「解析日志 / 日志诊断与反馈」**：手动扫描本地 `daemon.log`，一键识别 `36018`、TCP 超时、mDNS 异常、证书错误与防火墙状态，生成**自动脱敏**的 Markdown 诊断报告。
- **零侵入与纯 Rust**：全部 OpenSSL 调用由 RustCrypto（`p256` / `ecdsa` / `x509-cert` / `aes-gcm`）实现，零原厂二进制与外部运行库依赖。

---

## 架构与性能基准

### 实测基准（Windows 可复现脚本）

```powershell
powershell -ExecutionPolicy Bypass -File scripts\bench-memory.ps1 -SampleSeconds 10
```

| 版本 / 模式 | 分发体积 | Working Set | Private WS | Commit | 空载平均 CPU | 外部依赖 |
| :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| 官方原版 `hyperConnect.exe` | ~1,026 MB | ~670 MB | — | — | — | Electron + 闭源 DLL |
| 旧版 C# 壳 `v1.4.2` + `MiPcContinuity.exe` | 225 KB + 193.3 MB 引擎 | 104.7 MB | 58.3 MB | — | — | .NET 4.x + 原版安装 |
| **HyperDrop Rust 后台 (`--daemon`)** | **单二进制** | **~20–22 MB** | **~2.7–3.8 MB** | **~3.5–4.8 MB** | **0.00%–0.31%** | **零原厂 / 零 OpenSSL** |

### 分层架构

| 分层 | Crate / 组件 | 职责 |
| :--- | :--- | :--- |
| **线协议层** | `crates/proto` (`hyperdrop-proto`) | `prost` 0.14 编译的 Lyra / Auth / Mirror / MiExpress TLV 与纯 Rust AES-128-GCM |
| **独立协议核** | `crates/core` (`hyperdrop-core`) | 常驻 `MdnsWatcher`、KCP/LAN 传输、P-256 ECDH/ECDSA 双向认证、扫码登录、MiShare 双向传输、Universal Clipboard、旧版配置自动迁移、5 MB 轮转日志 |
| **桌面端与守护进程** | `crates/app` (`hyperdrop`) | `--daemon` 守护 + 认证 loopback IPC + Win32 托盘 / macOS 菜单栏 + 原生悬浮窗 + GPUI + `gpui-kit` 浅/深色自适应界面 + 日志诊断器 |

---

## 快速安装（推荐）

### 方式一：下载 Release 安装包

前往 [**GitHub Releases**](https://github.com/ZeroYe/hyperconnect-lite/releases/latest) 或 Actions 产物下载对应平台包：
- **macOS (Apple Silicon / Intel)**：下载 `hyperdrop-macos-arm64.tar.gz` 或 `hyperdrop-macos-x64.tar.gz`，解压后将 **`HyperDrop.app`** 拖入「应用程序」文件夹即可运行。
- **Windows (x64)**：下载 `hyperdrop-win64.zip`，右键属性勾选「解除锁定」并解压至固定目录，运行 `hyperdrop.exe`（或 `启动 HyperDrop.bat`）；如手机向电脑发文件超时，可运行 `配置防火墙放行(可选).bat`。

### 方式二：从源码自行编译（macOS / Windows）

需要 Rust 工具链、`protoc`（Protobuf 编译器）与 C 编译器（编译内置 `ikcp.c`）：

```sh
git clone https://github.com/ZeroYe/hyperconnect-lite.git
cd hyperconnect-lite
cargo test --workspace
cargo build --release
```

macOS 用户可通过 `brew install protobuf` 安装 `protoc` 并确保已安装 Xcode Command Line Tools。

---

## 常用启动参数

- `hyperdrop`：启动/连接后台服务并打开向导与功能设置窗口
- `hyperdrop --daemon`：纯后台单实例守护模式（含 Windows 托盘 / macOS 菜单栏常驻、原生悬浮窗）
- `hyperdrop --settings`：直接唤起设置中心（关闭即释放全部 GUI 内存）
- `hyperdrop --send-ui [文件或文件夹...]`：打开「发送文件」窗口（支持拖拽、多选合并与多设备直发）
- `hyperdrop --status`：打印配置、账号与局域网发现设备
- `hyperdrop --send <文件...>`：直发文件到局域网首个设备（无界面 CLI）
- `hyperdrop --preview-step 1|2|3|4|5|6`：示例数据离线预览全部 6 个界面状态

---

## 一键卸载与还原

- **Windows**：退出后台进程或运行 `一键卸载还原.bat`（自动清理 `HKCU\...\Run\HyperDrop`、右键菜单与「发送到」快捷方式）。如需彻底删除凭证、配置与日志，手动删除 `%LOCALAPPDATA%\zeroye\hyperdrop` 与 `%APPDATA%\zeroye\hyperdrop`。
- **macOS**：从菜单栏退出 HyperDrop，移除 `~/Library/LaunchAgents/io.zeroye.hyperdrop.plist` 与 `HyperDrop.app`；如需清除本地凭证与日志，删除 `~/Library/Application Support/io.zeroye.hyperdrop`。

---

## 常见问题排查

- **传输失败时如何快速定位？** 打开 **「功能与设置」** → 点击底部 **「解析日志」** → 查看自动诊断结果，点击 **「复制反馈报告」** 提交 Issue。
- **平板/手机 → 电脑发文件失败并提示 `36018`**：Windows 端请确保电脑 **Wi-Fi 无线开关保持开启**（无需断开有线网），且已停用/卸载原版 `micont_service` / `MiPcContinuityService`。
- **连接超时 / 无法发现设备**：确认电脑与手机/平板同一局域网、无 AP 隔离；如路由器或软件防火墙仍拦截组播，可在代理软件中开启 **绕过局域网（`192.168.0.0/16`）**。
- **诊断日志位置**：
  - Windows：`%LOCALAPPDATA%\zeroye\hyperdrop\data\logs\daemon.log`
  - macOS：`~/Library/Application Support/io.zeroye.hyperdrop/logs/daemon.log`

---

## 免责声明

- 本项目为个人开源、非商业的独立实现，与小米科技有限责任公司无任何隶属或授权关系。
- 「小米」「小米互联」「HyperOS」等相关商标与版权归小米科技有限责任公司所有。
- 本项目不包含任何小米官方专有二进制文件、DLL 或商标 Logo，不收集或上传任何用户数据或账号凭据。

## License

[MIT](LICENSE)
