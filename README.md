# WebDAV Server

[![CI](https://github.com/lkeme/webdav/actions/workflows/ci.yml/badge.svg)](https://github.com/lkeme/webdav/actions/workflows/ci.yml)
[![Release](https://github.com/lkeme/webdav/actions/workflows/release.yml/badge.svg)](https://github.com/lkeme/webdav/actions/workflows/release.yml)
[![License](https://img.shields.io/github/license/lkeme/webdav)](LICENSE)

Windows 桌面版 WebDAV 服务器：基于 **Tauri 2**（Rust + Vue 3）的图形界面，支持多账号、多目录挂载、HTTP/HTTPS、基于文件名的访问规则、IP 过滤、实时活动日志与系统托盘常驻。

## 功能特性

- **服务管理**：图形界面一键启动 / 停止 / 重启 WebDAV 服务，默认监听 `0.0.0.0:9876`；支持应用启动时自动启动服务、关闭窗口最小化到托盘、托盘菜单快捷启停。
- **多账号**：HTTP Basic 认证，密码使用 Argon2id 哈希存储；支持只读 / 读写、启用 / 禁用、按账号分配可访问的挂载点；可配置登录失败锁定策略与密码强度要求。
- **多目录挂载**：将本地磁盘或文件夹映射为独立 URL 路径（如 `/design`），支持只读模式，以及上传 / 新建目录 / 删除 / 移动 / 复制等细粒度权限开关。
- **文件规则**：按文件名通配模式（`*.tmp`、`~$*`、`Thumbs.db` 等）对文件执行 隐藏（Hide）/ 禁止读取（DenyRead）/ 禁止写入（DenyWrite）/ 全部禁止（DenyAll），可作用于全局、指定挂载点或指定账号；内置临时文件、系统文件、备份文件、可执行文件等模板。
- **访问控制**：匿名访问（可限定挂载点）、IP 黑 / 白名单（支持单 IP 与 CIDR 网段）、隐藏点文件。
- **HTTPS**：可导入已有证书 / 私钥并校验匹配性，也可一键生成自签名证书（支持多主机名）。
- **观测与日志**：实时访问日志与系统日志、延迟统计、按策略自动清理；支持日志导出与一键打包诊断包。
- **连接向导**：展示本机 / 局域网可用的 WebDAV 地址与二维码，方便手机、NAS 等设备扫码或复制地址后直接挂载。
- **便携分发**：单个 `.exe` 即可运行，WebView2Loader 采用静态链接，无需附带 DLL。

支持的 WebDAV 方法：`OPTIONS`、`GET`、`HEAD`、`PROPFIND`、`PUT`、`DELETE`、`MKCOL`、`MOVE`、`COPY`、`PROPPATCH`、`LOCK`、`UNLOCK`。

## 快速开始

### 使用发布版（推荐）

1. 前往 [Releases](https://github.com/lkeme/webdav/releases) 下载最新的 `webdav-server-gui_windows_x64.exe`。
2. 双击运行。首次启动会**自动生成 `admin` 管理员账号和随机初始密码**，密码会通过首次启动提示显示，请及时在「访问账号」中修改。
3. 在「共享目录」中添加要共享的本地文件夹，例如 URL 路径 `/share` → 本地路径 `D:\Share`。
4. 在「偏好设置」中确认监听地址（局域网访问需 `0.0.0.0`）和端口，点击「启动服务」。
5. 在「连接指南」或首屏复制 `http://<本机IP>:9876/share`（或扫描二维码）即可从其他设备挂载。

> 运行环境：Windows 10/11，系统需已安装 Microsoft Edge WebView2 Runtime（Windows 11 及新版 Windows 10 默认自带）。

### 从源码运行

环境要求：

| 工具 | 版本 |
| --- | --- |
| Node.js | `^20.19.0` 或 `>=22.12.0` |
| Rust | `>= 1.85`（stable，**MSVC** 工具链 `x86_64-pc-windows-msvc`） |
| MSVC 生成工具 | Visual Studio Build Tools（含 C++ 生成工具与 Windows SDK） |
| WebView2 | Edge WebView2 Runtime |

```bash
npm install
npm run tauri dev      # 开发模式（启动 Vite + Tauri 桌面窗口）
npm run build          # 仅构建前端到 dist/
npm run tauri build -- --no-bundle   # 构建便携版 exe（MSVC 静态链接 WebView2Loader）
```

仅调试前端界面时也可以直接运行 `npm run dev`，在浏览器打开 `http://127.0.0.1:1420/?preview=1` 使用内置演示数据预览界面（不连接本地后台）。

> 开发模式白屏排查：开发版（debug exe）从 `http://127.0.0.1:1420` 加载前端。如果之前残留了旧的 Vite 进程，或 `node_modules` 重装后 `.vite` 依赖缓存失效，页面模块会返回 `504 Outdated Optimize Dep` 而白屏。结束残留的 `vite` 进程、删除 `node_modules/.vite` 后重新执行 `npm run tauri dev` 即可。

## 配置与数据目录

所有账号、共享目录、文件规则与服务设置保存在：

```
%APPDATA%\WebDAVServer\config.json
```

以原子写入方式保存；若 JSON 损坏会自动备份并回退到默认配置。可通过启动参数 `--config <路径>`（或 `--config=<路径>`）指定其他配置文件。

日志文件位于配置所在目录下的 `logs\access-YYYY-MM-DD.log`，默认保留 7 天（可在偏好设置中调整，范围 1–365 天）。

## 文件规则说明

规则仅匹配**文件名**（不含路径），不区分大小写，支持 `*`（任意字符序列）与 `?`（单个字符）：

| 模式写法 | 匹配方式 | 示例 |
| --- | --- | --- |
| `*.ext` | 后缀匹配 | `*.tmp`、`*.bak` |
| `prefix*` | 前缀匹配 | `~$*` |
| 含 `*` / `?` | 通配符匹配 | `*.tar.gz`、`file?.log` |
| 无通配符 | 完整文件名精确匹配 | `Thumbs.db`、`.DS_Store` |

四种动作：`Hide`（列表中隐藏，直接访问返回 404 且拒绝写入）、`DenyRead`（可见但读取返回 403）、`DenyWrite`（禁止写入类操作）、`DenyAll`（读写均禁止）。作用范围可为全局、指定挂载点或指定账号。

## 项目结构

```
├─ .github/workflows/        # CI 与 Release 工作流（Windows MSVC）
├─ src/                      # Vue 3 前端（视图、组件、状态、API 封装）
│  ├─ views/                 # 共享工作台 / 共享目录 / 访问账号 / 文件规则 / 活动日志 / 偏好设置
│  ├─ components/            # 标题栏、命令搜索、连接指南、二维码、图表等
│  └─ lib/                   # 工具函数、格式化与浏览器预览 mock
├─ src-tauri/                # Rust 后端（Tauri 2）
│  ├─ src/server.rs          # WebDAV HTTP 服务与请求处理
│  ├─ src/filesystem.rs      # 挂载目录与权限/规则过滤文件系统
│  ├─ src/commands.rs        # 前端调用的 Tauri 命令
│  ├─ src/config.rs          # 配置模型与原子持久化
│  ├─ src/rules.rs           # 文件名规则、IP 过滤与权限判断
│  ├─ src/auth.rs            # Basic 认证与 Argon2id
│  ├─ src/lifecycle.rs       # 服务生命周期（HTTP / HTTPS）
│  ├─ src/tls.rs             # 自签名证书与 TLS 校验
│  └─ src/logstore.rs        # 日志存储、导出与清理
├─ public/                   # 前端静态资源
└─ package.json / vite.config.js
```

## CI / 发布

- **CI**（`.github/workflows/ci.yml`）：推送或 PR 到 `master` 时，在 `windows-latest` 上使用 stable MSVC 工具链执行 `npm ci`、前端构建、`cargo check --locked`、便携版 `tauri build -- --no-bundle`，并上传 `webdav-server-gui.exe` 构建产物。
- **Release**（`.github/workflows/release.yml`）：推送 `v*` 标签（如 `v1.0.0`）时自动构建并创建正式 GitHub Release，附带单文件便携版 exe；也可在 Actions 页面手动触发。

发版步骤：

```bash
git tag -a v1.0.0 -m "v1.0.0"
git push origin v1.0.0
```

## 许可证

[MIT](LICENSE)
