# 鸟巢式椭圆体育场 · 蓝图能力验证

这是原创的椭圆交织杆系概念样例，不复刻任何已建场馆，也不是施工图或结构验算。文件只有蓝图
节点、标量、公式和连线，不包含烘焙坐标、曲面、杆件或场景网格。

1. 在 TOMO3D 用 **打开** 读取 [parametric-nest.orbp](parametric-nest.orbp)，切到 **Split** 并用 **Fit View** 确认整张蓝图。
2. 左边参数栏提供长/短半轴、圈梁层高、圈梁层数、周向分格数、屋盖开口比例、方截面边长和屋盖升高。
   默认 4 层、16 格，输出 4 道外圈梁、双向交织立面、双向开口屋盖和内环，共 208 根杆件。
3. 改长半轴 76→88 m、周向分格 16→18，观察预览随之变化为 234 根；按 **Arrange → Export（导出 .orbp）**，
   新开应用进程再次打开。在蓝图支持原生杆件预览的版本，两个进程应呈现相同的杆件与尺寸。
   预览不改动已打开的 CAD 文档；需保存为可继续建模的实体时，应显式 Bake。
4. 输入改变引起的模型差异可通过原生数值验收复核，不靠截图判断正确性。

使用真实本地构建执行：

```sh
python apps/desktop/proofs/make-parametric-nest.py --check
cargo test --locked -p tomo-blueprint --test parametric_nest_witness -- --nocapture
python apps/desktop/proofs/blueprint-parametric-nest.py http://127.0.0.1:4173 \
  --chromium /path/to/chromium --evidence /tmp/tomo-nest-evidence
```

浏览器验证需要有实际 Rust WASM 的 TOMO3D 构建，以及 Python Playwright、Pillow。
默认/调参/冷开的节点计算、完整原生视口体数和包围盒都需通过，截图仅作为显示证据。
样例分格和层数有意控制在最多 247 杆，便于单次预览/烘焙覆盖全图，不改变产品资源限制。

## 可选：用形找求解器松弛内环

另开 [parametric-nest-relaxed.orbp](parametric-nest-relaxed.orbp)。尺寸与默认拓扑仍由相同的蓝图方法产生。
内环四处分界节点固定，相邻节点接上初长弹簧，全部节点接同一个方向荷载。将「内环向下荷载（形找）」从 0 改为 -0.25，
内环自由节点下垂，双向屋盖杆跟随已求解的新节点，外圈梁与立面不变。荷载与刚度均为相对形找参数，不能作为承载验证。

```sh
python apps/desktop/proofs/make-parametric-nest.py --relaxed --check
python apps/desktop/proofs/blueprint-parametric-nest.py http://127.0.0.1:4173 \
  --chromium /path/to/chromium --evidence /tmp/tomo-nest-relaxed-evidence --physics
```
