# TOMO3D 源码运行与测试

[项目首页](../README.md) · [按任务查源码](../ARCHITECTURE.md#where-to-start)

## 浏览器开发

安装 Node.js（Windows CI 使用 22）；在仓库根目录运行：

```sh
npm --prefix apps/desktop ci
npm --prefix apps/desktop run dev
```

按终端显示的本地地址打开，或使用[在线版](https://mikidaren.github.io/OpenRhino-RS/)。

## Windows 桌面开发

按 [Tauri 前置要求](https://v2.tauri.app/zh-cn/start/prerequisites/)准备 Rust MSVC、C++ Build Tools 和 Edge WebView2。在上一步安装依赖后，停止浏览器开发服务器，再从根目录执行：

```powershell
npm --prefix apps/desktop run tauri dev
```

这是开发启动，不是 Windows 安装包。

## CLI 与 MCP

在仓库根目录运行。CLI 为 `tomo3d`，MCP 工具前缀为 `tomo3d_*`；旧项目和脚本见[迁移说明](RUST-PACKAGE-MIGRATION.md)。涉及文件的命令使用自己的工程副本。

```powershell
cargo build -p tomo-cli --release
.\target\release\tomo3d.exe cmd "Box 10 20 30" --json
.\target\release\tomo3d.exe mcp
```

更多调用见 [CLI 与 MCP 参考](../FEATURES.md#cli)。

## 按改动验收

```sh
# 前端定向测试；将路径换成要改动的测试
npm --prefix apps/desktop test -- src/rhino/commandLookup.test.ts
npm --prefix apps/desktop run build
cargo test --workspace --exclude tomo-desktop
```

交互改动另从[浏览器验收入口](../tools/cad-smoke/README.md)选择对应流程。按实际入口验收；目录里有条目或解析成功，不代表可用。默认模式、试点开关和真实工程结果分开记录。
