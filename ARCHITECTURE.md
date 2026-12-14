# TOMO3D 模块索引

- [建模工作台](apps/desktop/src)负责选择、视口、命令和撤销。手动操作和 AI 应走同一条命令路径。
- [浏览器 Blueprint](apps/desktop/src/core/blueprint)负责导入、编排和本地求值。[Rust Blueprint](crates/openrhino-blueprint)服务桌面和 CLI。两端的节点类型、输入输出和计算结果需要分别验证。
- [几何](crates/openrhino-geom) · [曲面](crates/openrhino-nurbs) · [细分](crates/openrhino-subd) · [CAD 交换](crates/tomo-cad)
- [桌面接口](apps/desktop/src-tauri) · [命令行与 MCP](crates/openrhino-cli)

[架构决策](strategy/architecture.md) · [历史记录](https://github.com/mikidaren/OpenRhino-RS/blob/c19a0c4/ARCHITECTURE.md)

## Blueprint 求值

工作台通过 [useBlueprintRuntime](apps/desktop/src/app/useBlueprintRuntime.ts) 提交蓝图修改。手动构建、自动预览、导入、撤销和动画共用一个[调度器](apps/desktop/src/core/blueprint/evaluationRuntime.ts)。新增编辑入口时，更新蓝图用 `changeGraph`，立即构建用 `compileGraph`，直接替换预览用 `replaceResult`。

- 每次编辑生成新快照。拖动节点时复用原有的参数对象和连线数组，只改位置就不会重新求值。修改参数或连线必须创建新对象，禁止原地写入。
- 普通编辑立即作废旧请求，停止编辑 220 毫秒后自动构建。运行中的计算可以结束，只有最新请求可以更新预览和诊断。排队时最多保留一份待算快照。
- 动画在运行时允许显示已采样的帧，停止后补算最后一次修改。切换工程、普通编辑或直接修改预览会使旧帧失效。
- [后端入口](apps/desktop/src/api/bridge.ts)在桌面端调用 Rust，在浏览器复用专属 [Worker](apps/desktop/src/core/blueprint/workerBackend.ts)。浏览器不支持 Worker 或通信失败时改用本地求值器。几何计算本身的错误直接返回工作台。

[调度与通信回归测试](apps/desktop/src/__tests__/evaluationRuntime.test.ts)

## DXF 折线圆弧

[CLI 几何读取器](crates/openrhino-geom/src/io/dxf.rs)与 [tomo-cad](crates/tomo-cad/src/dxf_import.rs)共用[圆弧采样函数](crates/tomo-dxf-arc/src/lib.rs)。CLI 对水平等高、法向为 +Z 的 `LWPOLYLINE` 按顶点的组码 42 采样，每段有效圆弧分 16 段；末点的弧度只用于闭合边。其他法向和变高折线沿用原来的直弦处理，旧式 `POLYLINE/VERTEX` 不在此范围内。CLI 的曲线对象仍不保存图层。

工作台文件导入使用 [TypeScript 读取器](apps/desktop/src/cad/tomoCad.ts)，默认分段数不同。[共享图样](crates/tomo-cad/tests/fixtures/landing.dxf)用于在相同分段数下核对正负小弧、半圆和大弧的端点、中点及标高。

## CLI 拉伸精度

`openrhino inspect profile.dxf --extrude-height -3` 只读预估一条闭合、水平且与坐标轴平行的矩形轮廓沿 Z 轴封口拉伸的结果。高度使用导入后的模型单位。新增的 `extrusion_preview` 给出原轮廓最小角点 `origin`、世界包围盒、体积、表面积和 `scene_v1_writable`；顶层统计仍对应原文件。该选项不写入网格。

[CLI 拉伸检查](crates/openrhino-cli/src/scene/extrusion.rs)先减去双精度原点，用局部网格测量。对上述矩形，预估和实际 `ExtrudeCrv` 共用写入检查：按原路径生成世界网格，逐点核对面和边；任一轴误差超过该轴跨度的十万分之一时拒绝提交。其他轮廓和拉伸方式仅检查空网格、非有限或退化三角形。场景 v1 和 STL 仍写世界坐标，不储存局部网格。
