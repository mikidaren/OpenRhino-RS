# TOMO3D · 在 Web 试点中建独立墙

适用范围：[主线 #448](https://github.com/mikidaren/OpenRhino-RS/pull/448) 的统一内核 Web 试点（`VITE_CANONICAL_KERNEL=1`）。以下尺寸用米。默认构建未开启，本文不代表 Studio 已上线。用空白测试工程，下面两条路线任选一条。此流程覆盖一至三个精确实体，不支持混存普通模型或继续追加第四体。

## 从空白开始：先建一段，再点两个角

1. 输入 `ExactBox 4 0.25 3 Origin=2,0.125,0 Yaw=0`。等到显示 `Rust B-Rep`，执行 `Save`，用 `Open` 重开下载的 `.openrhino.json` 工程。
2. 保持第一段墙在当前图层，可见、未锁定且未选中。切到单视口 `Top`，执行 `ZoomExtents`，确认工作平面是 World XY，关闭 Planar。
3. 输入 `ExactExtrude 3 Rect Preview`。在第一段墙下方点矩形的两个对角，例如吸附到 (1, −1) 和 (3, −1.5)。两点都要在 Z=0。想用键盘精确建第二段，可改用 `ExactExtrude 3 Rect 6,0 10,0.25 Preview`，位置不同，体积相同。
4. 拾点或预览时，`Save` 只保存第一段。按 Esc 取消，或等预览就绪点 **Confirm**。确认后 `Undo` 回到一段，`Redo` 恢复两段。再次 `Save` 并重开，输入 `Volume`，示例合计应为 **6 m³**。

### 再建第三段（可选）

两段墙都可见、未选中，且当前图层可编辑时，输入 `ExactExtrude 3 Rect 1,0.5 3,1 Preview`，或在单视口 Top 按上面的方法点同一矩形的两对角。新墙必须与每一段已有墙在世界 XY 有明确间隔。 其他可见层的旧体可以保留对象锁或图层锁，新墙只落在当前可编辑层；本层旧体锁定或有隐藏旧体则拒绝。确认后 `Volume` 合计 **9 m³**；一次撤销回到两段，保存重开仍保持各自独立。

## 已有两个墙脚轮廓：一次拉伸

工程里只留同一可见、未锁定图层的两条闭合折线，均在世界 XY 平面 Z=0。例如两矩形分别从 (0, 0) 到 (4, 0.25)、从 (6, 0) 到 (10, 0.25)。逐行执行：

```text
SelClosedCrv
ExactExtrude 3 Pair
```

看到 `Pair: 2 independent solids` 即已提交，不用点 Confirm。两段墙替换原轮廓，互不合并。任一轮廓失败，或计算中按 Esc，都不应留下半段结果。提交后一次 `Undo` 恢复两条折线，`Redo` 恢复两段墙。

**被拒绝时**：先查选集、图层和 Z 值。Pair 不接受自交轮廓或任意自由曲线。两条路线都要求两段墙在 X 或 Y 上有明确间隔；贴边、微小缝隙，甚至斜放后两个方向的包围区间都重叠，都会被拒绝。

## 交换与复跑

`Save` 用于继续编辑。另行启用 STEP 的试点构建才能用 `ExactExportSTEP`。已有 AP214 证据是单个单窗或双窗实体下载后由 OCCT 独立读回，不是这两段墙的联合导出。三体场景可逐次单选导出，每个文件有稳定且不同的名称；不是组合体导出。普通 `ExportSTEP` 不代替精确导出，也未据此验证 Rhino、Revit 或 Windows 桌面端。

从源码启动时，先在 `apps/desktop` 运行 `node scripts/build-kernel.mjs` 生成绑定，再用 `VITE_CANONICAL_KERNEL=1` 启动试点。在仓库根目录对已启动的试点运行以下脚本（示例端口 5173）。见[浏览器入口](../tools/cad-smoke/exact-box.cjs)、[两角](../tools/cad-smoke/pick-rect.cjs)、[坐标](../tools/cad-smoke/rect-exact.cjs)、[成对拉伸](../tools/cad-smoke/pair-exact.cjs)和 [STEP 构建条件及读回](../tools/cad-smoke/README.md#explicit-exact-ap214-download)。

```sh
PICK_RECT_ONLY=1 node tools/cad-smoke/exact-box.cjs 5173
RECT_ONLY=1 node tools/cad-smoke/exact-box.cjs 5173
PAIR_ONLY=1 node tools/cad-smoke/exact-box.cjs 5173
```
