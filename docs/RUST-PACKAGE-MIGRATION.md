# TOMO3D Rust 包名迁移计划

**现在不用改依赖。** 产品和商业授权使用 TOMO3D。GitHub 仓库、Pages 地址、文件格式、已有项目和命令行入口不随品牌改名。下表右列是下一次主版本迁移的候选名称，不是已提供的别名或安装指令。

| 模块 | 当前 Cargo 包 | 目标包名 |
| --- | --- | --- |
| 几何 | [`openrhino-geom`](../crates/openrhino-geom/Cargo.toml) | `tomo-geom` |
| 曲面与实体 | [`openrhino-nurbs`](../crates/openrhino-nurbs/Cargo.toml) | `tomo-nurbs` |
| 细分曲面 | [`openrhino-subd`](../crates/openrhino-subd/Cargo.toml) | `tomo-subd` |
| 参数图 | [`openrhino-blueprint`](../crates/openrhino-blueprint/Cargo.toml) | `tomo-blueprint` |
| 命令行 | [`openrhino-cli`](../crates/openrhino-cli/Cargo.toml) | `tomo-cli` |

[根工作区](../Cargo.toml)的这五个包当前继承版本 `0.1.7`。工作区通过路径引用四个库，CLI 的二进制目标名为 `openrhino`。桌面包 `openrhino-desktop`、已有的 `tomo-cad` 和 `tomo-dxf-arc` 不在本次改名范围内。独立的 [WASM 包](../crates/tomo-kernel-wasm/Cargo.toml) 设置了 `publish = false`。上述五个包未显式设置该字段，这不能证明它们已发布或新名称可用。

## 主版本切换

1. **先验证调用方。** 在迁移分支用 Cargo 依赖键试用新名称，例如在仓库根目录的工作区依赖中将几何库声明为 `tomo-geom = { package = "openrhino-geom", path = "crates/openrhino-geom" }`。试点成员只继承新键，源码使用 `tomo_geom`。这只改变该调用方的导入名，不会创建可下载的新包，也不会改变 `cargo -p` 所需的包名。
2. **再切换实现。** 确认目标分发渠道的名称可用、发布权限和依赖版本后，将四个库的实现迁至新包。旧包名和旧路径保留薄兼容库，单向重导出同一份实现，逐项转发特性并验证宏和公开类型。禁止新库反向依赖旧库。已有 Git 固定提交不变，旧版本不会自动获得兼容层。
3. **单独迁移 CLI。** 包名与可执行文件名分开处理。旧包和新包共用命令实现，保留 `openrhino` 入口和原有 MCP 配置，避免两个包安装同名二进制。待新入口验证通过，再更新快速入门并公告旧入口支持期限。

## 验收与回退

- 分别构建旧、新和混合依赖的最小调用方。用 `cargo metadata` 和 `cargo tree -d` 核对实际解析结果；让旧入口创建的几何直接传给新入口，验证类型一致。核对默认及非默认特性、桌面端和 WASM 构建。
- 对比旧脚本的退出码、JSON 输出与 MCP 握手；打开旧项目、编辑、保存并重开，核对几何、单位和拓扑标识。包名不能成为项目格式的版本号。
- 任一项失败就保留旧包和旧入口为默认，撤回迁移分支的依赖切换并恢复已验证的版本锁定。若已发布，提供修复版本和回退指引，不覆盖已发版本。迁移不改变[开源许可](../LICENSE)或[商业授权条款](../LICENSE-COMMERCIAL.md)。
