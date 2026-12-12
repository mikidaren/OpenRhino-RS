# TOMO3D 模块索引

- [建模工作台](apps/desktop/src)负责选择、视口、命令和撤销。手动操作和 AI 应走同一条命令路径。
- [浏览器 Blueprint](apps/desktop/src/core/blueprint)负责导入、编排和本地求值。[Rust Blueprint](crates/openrhino-blueprint)服务桌面和 CLI。两端的节点类型、输入输出和计算结果需要分别验证。
- [几何](crates/openrhino-geom) · [曲面](crates/openrhino-nurbs) · [细分](crates/openrhino-subd) · [CAD 交换](crates/tomo-cad)
- [桌面接口](apps/desktop/src-tauri) · [命令行与 MCP](crates/openrhino-cli)

[架构决策](strategy/architecture.md) · [历史记录](https://github.com/mikidaren/OpenRhino-RS/blob/c19a0c4/ARCHITECTURE.md)
