# TOMO3D 功能索引

[在线建模](https://mikidaren.github.io/OpenRhino-RS/) · [产品进度](ROADMAP.md) · [模块索引](ARCHITECTURE.md)

<a id="gh"></a>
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

按 [README](README.md) 编译。在仓库根目录运行，输入文件路径换成自己的工程。

```powershell
.\target\release\openrhino.exe help
.\target\release\openrhino.exe catalog --category Curve
.\target\release\openrhino.exe eval model.blueprint.json --json
.\target\release\openrhino.exe cmd "Box 10 20 30" --json
.\target\release\openrhino.exe mcp
```

CLI `cmd` 和 MCP `openrhino_cmd` 的 `BooleanSplit A B`（或 `BooleanSplit a=A b=B`）要求明确给出两个不同的网格 ID、唯一名称或从零开始的索引，不会自动取最后两个物件。它只支持可核验的普通轴对齐网格盒：刀具须完整贯穿目标的一个截面，且交集只占目标的一端。成功时两个输入被两个闭合片替换。仅接触、无交叠、整体包含、会产生多块、含逐顶点颜色/热图数据或无法验证时，拒绝且不改模型、不写输出文件。带有 B-Rep 或 SubD 权威记录的工程（包括 CLI `Box` 同时生成 B-Rep 的工程）目前拒绝此文本操作，避免网格与 STEP 源实体不一致。此限制不改变 Blueprint 节点或其他布尔命令。

Web 和桌面界面的文件能力见 [CAD 导入指引](docs/CAD-IMPORT.md)。CLI 的 `--out-3dm` 和相应读入使用 TOMO 私有交换格式，虽也用 `.3dm` 扩展名，但不能替代 Rhino 原生 3DM；CLI 也不是 DWG 导入入口。

[旧版功能清单](https://github.com/mikidaren/OpenRhino-RS/blob/c19a0c4/FEATURES.md)
