# TOMO3D 命名迁移与回退

本分支切换源码、可执行文件和 MCP 标识，不发布软件包，不改动 GitHub 仓库名、Pages 路径或[许可](../LICENSE)。Rhino、SketchUp、Grasshopper 等名称仍用于标明实际兼容对象。下面的命令面向从本仓库构建的版本，不代表同名软件包已在任何公共注册表发布。

## 构建与依赖

旧的五个 Rust 包和路径使用 `openrhino-` 前缀。将 Cargo 路径、包名和 Rust 导入一起更新：

| 模块 | 现在的包与路径 | Rust 导入或入口 |
| --- | --- | --- |
| 几何 | [tomo-geom](../crates/tomo-geom/Cargo.toml) | `tomo_geom` |
| 曲面与实体 | [tomo-nurbs](../crates/tomo-nurbs/Cargo.toml) | `tomo_nurbs` |
| 细分曲面 | [tomo-subd](../crates/tomo-subd/Cargo.toml) | `tomo_subd` |
| 参数图 | [tomo-blueprint](../crates/tomo-blueprint/Cargo.toml) | `tomo_blueprint` |
| 命令行 | [tomo-cli](../crates/tomo-cli/Cargo.toml) | `tomo3d` |
| 桌面端 | [tomo-desktop](../apps/desktop/src-tauri/Cargo.toml) | `tomo_desktop_lib` |

脚本中的旧二进制名 `openrhino` 改为 `tomo3d`，不再生成旧可执行文件。请确保 PATH 和编辑器没有指向旧构建目录。示例（在仓库根目录）：

```powershell
cargo build -p tomo-cli --release
.\target\release\tomo3d.exe cmd "Box 2 3 4" --json
cargo test --workspace --exclude tomo-desktop
```

## MCP 客户端

停止旧服务，替换客户端配置中的启动路径、服务别名和工具白名单，再重新发现工具。示例路径须替换为实际的绝对路径：

```json
{
  "mcpServers": {
    "tomo3d": {
      "command": "C:\\TOMO3D\\target\\release\\tomo3d.exe",
      "args": ["mcp"]
    }
  }
}
```

`initialize` 返回的服务名为 `tomo3d`。将 `openrhino_*` 调用替换为 `tomo3d_catalog`、`tomo3d_eval`、`tomo3d_cmd`、`tomo3d_inspect`、`tomo3d_convert`、`tomo3d_render`、`tomo3d_animate`。工具参数不变；旧工具名不再分发。服务端不会改写客户端配置。

## 文件与设置

- 打开旧 `.openrhino.json`、旧工程头或独立 `.blueprint.json` 后，另存为 `.tomo3d.json`；新工程头的 `app` 为 `TOMO3D`。模式版本仍由文档内容决定。保留原件，旧客户端可能拒绝新工程头。不要靠手改后缀或版本号降级。
- 同一浏览器来源下，视图、工作平面、图层、插件等偏好优先读新键，缺少时读旧键；保存只写新键。AI 提供方仅迁移已校验的非会话偏好。桌面应用标识改为 `dev.mikidaren.tomo3d`，不同 WebView 数据目录不会自动合并，请先导出项目并备份设置。
- TypeScript 工程 API 使用 `Tomo3DProjectFile`、`deserializeTomo3DProject` 和 `serializeTomo3DProjectStrict`。插件类型使用 `Tomo3DPlugin`。AI 命令改为 `TomoAI`，原有命令宏仍可读取。
- 回退时恢复旧构建、旧 MCP 配置和原件。新版本另存的编辑不会自动回写旧档。几何、单位、工程对象 ID 和底层几何协议不因产品改名而重写。
