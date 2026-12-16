# TOMO3D（图谋）

面向建筑师的 Rust 建模与 AI 设计工作台，目标是让规划、建筑、景观和施工共用一套模型。

- **使用**：[在线建模](https://mikidaren.github.io/OpenRhino-RS/)：新建项目，保存 `.tomo3d.json`，再用「打开」继续编辑。另见 [CAD 导入](docs/CAD-IMPORT.md) · [功能索引](FEATURES.md) · [精确墙 Web 试点](docs/TOMO3D-EXACT-WALL-PILOT.md)。
- **开发**：[运行与测试](docs/DEVELOPMENT.md) · [按任务查源码](ARCHITECTURE.md#where-to-start) · [浏览器验收](tools/cad-smoke/README.md)
- **查进度**：[当前重点](strategy/README.md) · [GitHub 架构进度 #4](https://github.com/mikidaren/OpenRhino-RS/issues/4) · [历史更新](CHANGELOG.md)

[![查看里程碑达成进度](apps/desktop/public/progress.svg)](ROADMAP.md)

[里程碑](ROADMAP.md)表示已有可用路径，不是工时比例。实施以当前主线为准；[历史任务书](https://github.com/mikidaren/OpenRhino-RS/blob/722a33f1c6de2f13e42b9566fc66687615d73b39/strategy/handoff/README.md)供追溯，不是当前任务队列。合成图浏览器验收不代替建筑师独立操作验证。

## License

核心（`crates/*` 和 `apps/desktop`）采用 [AGPL-3.0-only](LICENSE)。[商业双授权、MIT 插件 SDK 例外和 CLA](LICENSE-COMMERCIAL.md)见许可说明，商业授权联系 [@mikidaren](https://github.com/mikidaren)。

The core is AGPL-3.0-only, with commercial dual licensing and an MIT plugin SDK exception for independent plugins.
