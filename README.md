# WebDAV Server

Windows 桌面版 WebDAV 服务器（Tauri 2 + Vue 3），支持多账号、多目录挂载、HTTP/HTTPS、文件规则、IP 过滤、实时日志与托盘常驻。

![应用首页](docs/home.png)

## 功能特性

- 多账号（HTTP Basic + Argon2id），只读/读写、按挂载点授权、登录失败锁定
- 多目录挂载，细粒度上传/新建/删除/移动/复制权限
- 文件规则：按文件名通配符执行 隐藏 / 禁止读 / 禁止写 / 全部禁止，可作用于全局、挂载点或账号
- 匿名访问、IP 黑白名单（支持 CIDR）、HTTPS 及自签名证书
- 实时访问日志、系统日志与诊断包导出
- 连接指南：局域网地址与二维码
- 便携分发：单 exe（MSVC 静态链接 WebView2Loader，无需附带 DLL）

## 使用

1. 从 [Releases](https://github.com/lkeme/webdav/releases) 下载 `webdav-server-gui_windows_x64.exe` 运行
2. 首次启动自动创建管理员 `admin` 并显示随机初始密码，请及时修改
3. 在「共享目录」添加挂载点（如 URL 路径 `/share` → 本地目录），点击「启动服务」
4. 从「连接指南」复制 `http://<本机IP>:9876/share` 或扫码连接

运行环境：Windows 10/11，已安装 Edge WebView2 Runtime。

## 从源码构建

需 Node `^20.19.0 || >=22.12.0`、Rust `>= 1.85`（MSVC 工具链）、MSVC 生成工具与 WebView2 Runtime。

```bash
npm install
npm run tauri dev                      # 开发模式
npm run tauri build -- --no-bundle     # 构建便携版 exe
```

## 数据与配置

配置：`%APPDATA%\WebDAVServer\config.json`（可用 `--config <路径>` 指定）；日志位于同目录 `logs\`，默认保留 7 天。

## 开发说明

- 开发版加载 `http://127.0.0.1:1420`；若残留旧 Vite 进程或 `.vite` 依赖缓存失效会导致白屏，结束残留 `vite` 进程、删除 `node_modules/.vite` 后重启 `npm run tauri dev` 即可。
- 仅调试前端可 `npm run dev` 并访问 `http://127.0.0.1:1420/?preview=1`（内置演示数据）。
- 仅文档类改动（`*.md`、`docs/**`、`LICENSE` 等）不触发 CI，CI 仅在源码或配置改动时运行。

## 许可证

[MIT](LICENSE)
