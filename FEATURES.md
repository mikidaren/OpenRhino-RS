# TOMO3D 功能索引

[在线建模](https://mikidaren.github.io/OpenRhino-RS/) · [产品进度](ROADMAP.md) · [模块索引](ARCHITECTURE.md)

<a id="gh"></a>
## 核心功能模块（`v0.3.8-Beta`）

- **精确 B-Rep 实体与空间曲线（`crates/tomo-nurbs/src/brep/v2/`）**：覆盖基本体、多体精确布尔与预览（`BooleanUnion` / `BooleanDifference` / `BooleanIntersection` / `BooleanSplit`）、多边倒圆/倒角（`FilletEdge` / `ChamferEdge`）、开口抽壳与偏移（`Shell` / `OffsetSolid`）、平面洞口封口（`Cap`）、空间曲线与有理样条分割/连角编辑。
- **TOMO Render 实时渲染与路径追踪（`crates/tomo-render-gpu/`、`apps/desktop/src/render/`）**：`wgpu`（WebGPU / WebGL2）实时 PBR + 3D 体素 AO、HDRI、黏土推敲模式、`Material ID / Depth / AO` 后期通道导出、多比例安全框、4-Worker BVH 渐进路径追踪静帧与降噪、参与漫游多机位可取消批量导出、建筑天光预设、白平衡与大气雾效（调色随 `Scenes` 保存）。
- **TOMO Asset 共享资产库（`apps/desktop/src/tomoAsset/`）**：支持 GLB / STEP / SKP 本机转换、SHA-256 去重与 IndexedDB 持久化、中英双语管理（删除/重命名/超面数预警/资源释放）、`FinishEditor` 分区换材、`CellBatches` 批渲染与 `TSA1` 单文件便携归档。
- **嵌入式 TOMOAI 桌面侧边栏（[`mikidaren/TOMOAI`](https://github.com/mikidaren/TOMOAI)）**：支持 Quick 单 Agent 与 Professional 建模+评审双 Agent、PDF / DWG / DXF 原生图纸证据与渐进楼层审查；所有选区改图提案统一走幽灵预览 → 显式 Apply → 单步原生 Undo/Redo，取消或失败零写入。
- **Windows 安装包冷重开验证（`.github/workflows/release-windows-tauri.yml`）**：`v*` 标签自动构建 NSIS `.exe` 与 MSI `.msi`，并在发布前完成自动安装、启动与冷重开冒烟门禁（`#1017`）。

## Grasshopper 对齐

以 **Rhino 9 的 Grasshopper 原生组件**为准，另测 Rhino 8 的 .gh 和 .ghx 文件。第三方插件单列。当前只支持部分组件。本机 Rhino 9 附带的 8 个二进制 .gh 教程文件已通过解码测试，其中有 57 个未映射节点和 5 条跳过的连线，仍需进一步验证。

用[清单工具](tools/grasshopper/export_inventory.py)从已加载的 Grasshopper 导出组件，按库和组件 GUID 区分版本与插件。只有下列四项全部通过才计入覆盖率。完成原生清单核对前不报百分比。

| 验收项 | 通过条件 |
|---|---|
| 找得到 | 对应分类和子组中可找到组件，可按名称搜索 |
| 接得上 | 读入原始文件后，端口顺序、默认值、连线和数据树保留 |
| 算得对 | 相同输入与 Grasshopper 对照，核对几何误差、列表分支、空值和错误 |
| 能继续改 | 改参数、撤销、保存重开后能继续计算 |

[导入映射](apps/desktop/src/core/blueprint/ghImport.ts) · [组件目录](apps/desktop/src/core/blueprint/catalog.ts) · [浏览器求值](apps/desktop/src/core/blueprint/localEval.ts)

<a id="cli"></a>
## CLI 与 MCP

按[源码运行说明](docs/DEVELOPMENT.md#cli-与-mcp)编译。在仓库根目录运行，输入文件路径换成自己的工程。

```powershell
.\target\release\tomo3d.exe help
.\target\release\tomo3d.exe catalog --category Curve
.\target\release\tomo3d.exe eval model.blueprint.json --json
.\target\release\tomo3d.exe cmd "Box 10 20 30" --json
.\target\release\tomo3d.exe mcp
```

CLI 的 `cmd` 和 MCP 的 `tomo3d_cmd` 执行 `BooleanSplit` 时，须明确指定两个不同网格的 ID、名称或从零开始的索引（例如 `BooleanSplit 0 1`）。仅在可验证的轴对齐盒体贯穿切割中输出两个闭合部分。无法同步的 BRep/SubD、无法保留的外观或其他未证实的切割均会拒绝，不修改工程或已有输出。

Web 和桌面界面的文件能力见 [CAD 导入指引](docs/CAD-IMPORT.md)。CLI 的 `--out-3dm` 和相应读入使用 TOMO 私有交换格式，虽也用 `.3dm` 扩展名，但不能替代 Rhino 原生 3DM；CLI 也不是 DWG 导入入口。

[旧版功能清单](https://github.com/mikidaren/OpenRhino-RS/blob/c19a0c4/FEATURES.md)
