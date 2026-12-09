# 哈尔滨大剧院 Round 2 — 与 Round 1 对比差距报告

构建产物：`build_harbin.py`（Round 2）、`harbin_r2.blueprint.json`、
`harbin_r2.obj` / `.mtl` / `.step`、`harbin_r2_render.png`（4view/dark）、
`harbin_r2_hero.png`（perspective/light）、本文件 `gap_report_r2.md`。

## 实测规模（Round 2）

| 指标 | Round 1 | Round 2 |
|---|---|---|
| Blueprint 节点 | 805 | 63 |
| Wire | 824 | 58 |
| 三角面 | 7 680 | 21592 |
| Mesh / 输出对象 | 7 | 6（StonePlinth / ReflectionPools / SnowShells / AtriumFrames / AtriumGlass / WoodCore）|
| 总 bbox (m) | 160 × 108 × 56.36 | 165 × 105 × 45.4（中心 [0.0, -1.5, 22.55]）|
| 大剧院峰高 | 56 m（陡峭帐篷感）| 44 m（低伏雪丘带，截面脊点 x=-34）|
| 小剧院峰高 | 34 m | 29 m（x=+46 波峰）|
| 中庭 | 31 m 玻璃山丘 + 手工 beam 网格 | 26 m diagrid 穿晶玻璃拱（x=-18..30）|

节点类型分布（R2）：{"arch.stair_flight": 1, "curve.nurbs_points": 27, "list.collect_curves": 4, "list.collect_geometry": 3, "output.viewport": 6, "panel.diagrid": 1, "panel.shell": 3, "solid.box": 4, "solid.cylinder": 3, "solid.sweep_rect": 3, "subd.sphere": 1, "transform.scale_xyz": 1, "transform.set_color": 6}

MTL 中命中的目标 Kd 颜色（共 6 条 Kd 行）：[[204, 206, 210], [62, 96, 128], [240, 242, 246], [52, 62, 74], [142, 198, 232], [192, 134, 78]]
目标色命中：[(52, 62, 74), (62, 96, 128), (142, 198, 232), (192, 134, 78), (204, 206, 210), (240, 242, 246)]
（雪白 [240,242,246] / 钢框 [52,62,74] / 冰蓝玻璃 [142,198,232] /
曼彻斯特白蜡木 [192,134,78] / 石材 [204,206,210] / 水面 [62,96,128]）

## Round 2 相对 Round 1 的改进

1. **真连续 NURBS 增厚壳**：12 条不对称拱截面 `curve.nurbs_points`
   （南坡占宽 57.5%、北坡 42.5%，半椭圆 (1-s²)^0.5 雪丘剖面）经
   `list.collect_curves` 汇入 `panel.shell`（thickness=1.6、u=44、v=28），
   取代 R1 的链式 `solid.loft_sections` 分段放样——无段间接缝、无折面感，
   壳体为带裙边的闭合增厚实体。西壳（7 截面，峰 44 m 于 x=-34）与东壳
   （5 截面，波峰 29 m 于 x=+46）在中央 21 m 鞍部以玻璃拱桥接。
2. **雨篷式卷曲入口翼带**：新增第三条 `panel.shell` 飘带（x -66..-18，
   峰 11 m）沿西南脚卷曲，抱住大剧院正立面入口广场，形成前景层叠。
3. **参数化网格玻璃中庭**：7 条 NURBS 截面 → `panel.diagrid`
   （18×12、strut 0.28×0.42、inset_glass），取代 R1 约 300 根 Python
   采样 beam；框架与玻璃分输出上色。
4. **颜色真回路**：全部 6 个输出桶用 `transform.set_color` 上色后接
   r=g=b=0 的 `output.viewport`（不覆盖 mesh.color），OBJ/MTL 保留
   精确 Kd——修复 R1「渲染成鼠尾草绿」问题。
5. **木核雕塑体**：`subd.sphere` 经 `transform.scale_xyz`
   (1.26, 0.966, 0.672) 非均匀拉伸为流线型木质大厅体量，取代 R1 的
   `transform.scale` 链。R2.1 起 ×0.84 收紧并北移下沉（见下「R2.1」节）。
6. **节点经济性**：`list.collect_geometry`（merge=true）分块收集取代
   R1 的 transform.merge 二叉树与整体 scale slider 链；节点 805 → 63，
   wire 824 → 58，蓝图可读性大幅提升。
7. **地景与坡道**：165×105 m 石基、中央 `arch.stair_flight` 大台阶、
   东西两处反射水池；沿东-南壳脚等高线的低伏坡道为 9 站连续缓弧
   `solid.sweep_rect` 扫掠带（宽 4.4 m、厚 0.45 m、56 采样）加双侧
   白色玻璃栏杆 curb 与细落地柱，不再中悬挑出。

## 仍存的差距 / 边角案例

- **无布尔/修剪**：壳与玻璃拱仍靠互相嵌入衔接（玻璃端部没入西/东壳
  鞍口），交线为非流形相交；STEP 为镶嵌实体拼合而非单一修剪 B-Rep。
  R2.1 后木核已整体收于玻璃拱内，不再穿出南坡面。
- **玻璃不透明**：`transform.set_color` 无 alpha/折射，render 中玻璃
  面板为不透明冰蓝，木核在玻璃后为遮挡而非透视可见。
- **放样参数化**：`NurbsSurface::loft` 按截面序号等距插值而非弧长，
  截面间距不均处（东端 x 60→74）曲面参数速度变化，仍可接受；
  `panel.shell` 的 degree_v 输入实际被忽略（内部按截面数定次）。
- **壳脚收口**：增厚壳裙边在坡脚没入广场板 0.9 m 处，属视觉收口；
  入口翼带北缘钻入西壳南坡下部（设计意图为卷曲交叠），近景可见
  相交线。
- **坡道栏杆**：R2.1 已加双侧低矮白色栏杆 curb（连续扫掠、无竖杆），
  细柱 r=0.30 隔站支撑；如需通透玻璃栏板可把 curb 改为带 alpha 的
  独立玻璃桶。
- **阴影/材质**：render 仍为 Studio Crease-Edge 着色，金属度/粗糙度
  无输入；铝板与钢材仅靠 Kd 区分。

## R2.1 Visual QA Note

Round 2 hero 渲染（`harbin_r2_hero.png`）目检后两处手术式修正：

1. **木核收紧入庭**：暖色曼彻斯特白蜡木核不再刺穿南侧蓝色 diagrid
   玻璃面——`transform.scale_xyz` ×0.84（1.5/1.15/0.8 → 1.26/0.966/0.672），
   中心北移下沉 Y+3.5 m、Z−1.8 m（(2,−21,8.8) → (2,−17.5,7.0)），
   完整收于高耸的中庭拱内。
2. **南向坡道精修**：9 站连续缓弧 NURBS 扫掠（56 采样）窄薄甲板
   （宽 4.4 m、厚 0.45 m）；双侧新增低矮白色玻璃栏杆 curb（沿甲板
   边缘连续扫掠条、随雪白壳桶上色），原粗灰柱（r=0.55、每站一根）
   改为细柱（r=0.30、隔站支撑），与 MAD 雪丘语言衔接。
3. 重跑 `py examples/harbin-opera/build_harbin.py`（退出码 0），
   更新 `harbin_r2_render.png` 与 `harbin_r2_hero.png`。

## 复现

```
py examples/harbin-opera/build_harbin.py
```
脚本内依次调用 `target\debug\openrhino.exe eval / inspect / render`
并自检产物、OBJ bbox/面数与 MTL 颜色，退出码 0 为成功。
