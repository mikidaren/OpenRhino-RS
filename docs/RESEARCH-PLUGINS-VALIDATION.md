# TOMO3D 科研插件 P1–P2 验证归档

本报告记录 Plugin SDK v2、城市光热工作台及共享实例 BVH 的交付与复验方法。闭式解检查数值实现，跨端对照检查协议与计算一致性，场景计时记录特定运行条件。三者均不能替代实地气象观测或建筑日照审查。

## 交付谱系

| 包 | PR | main 提交 | 可验证的变化 |
|---|---|---|---|
| P1a | [#1332](https://github.com/mikidaren/OpenRhino-RS/pull/1332) | 1069a695 | 命令注册、参数 schema 与动态分派，保留旧命令入口 |
| P1b | [#1334](https://github.com/mikidaren/OpenRhino-RS/pull/1334) | 814533fc | 受控场景快照、结果图层和撤销 |
| P1c | [#1336](https://github.com/mikidaren/OpenRhino-RS/pull/1336) | 3c3a1aeb | 实验清单与来源追踪 |
| P1d | [#1338](https://github.com/mikidaren/OpenRhino-RS/pull/1338) | 6410758d | 懒加载面板、导出器与 BibTeX |
| P1e | [#1345](https://github.com/mikidaren/OpenRhino-RS/pull/1345) | 6ae451a6 | 插件中心与科研工作台 |
| P2a | [#1346](https://github.com/mikidaren/OpenRhino-RS/pull/1346) | 9bd54f26 | 共享实例 BVH、视因子和太阳直射 |
| P2b | [#1349](https://github.com/mikidaren/OpenRhino-RS/pull/1349) | e920c977 | ViewFactors 与浏览器 Worker |
| P2c | [#1357](https://github.com/mikidaren/OpenRhino-RS/pull/1357) | a14ba59a | TOMO Asset 实例、UV 透明裁切 |
| P2d | [#1366](https://github.com/mikidaren/OpenRhino-RS/pull/1366) | 26ad133c | TS01 原生多核批查询 |
| P2e | [#1368](https://github.com/mikidaren/OpenRhino-RS/pull/1368) | 2dd41e88 | TS02 SolarHours 与 NOAA 逐时积分 |
| P2f | [#1370](https://github.com/mikidaren/OpenRhino-RS/pull/1370) | 331b212d | TS03 RadiantComfort、一次反射、六向通量和 MRT |
| P2g | [#1378](https://github.com/mikidaren/OpenRhino-RS/pull/1378) | 057d60e8 | 沿用 RadiantComfort 的 UTCI 分级、热力图和导出 |

> P1a–P2g 已合入。P2g 的 UTCI 数据来自 [89812f51](https://github.com/mikidaren/OpenRhino-RS/commit/89812f51c7192d1fc6bcec8e0a287b6ce8e8c688)。[Windows CI](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52752457713) 成功，按前端变更范围未运行 Rust 工作区任务。本地在同一验证提交上使用 Rust 1.101.0 串行重跑工作区测试（排除 tomo-desktop），4394 项通过，0 项失败，41 项既有忽略。

## Plugin SDK v2 扩展契约

从 [SDK](../apps/desktop/src/plugins/sdk.ts) 和 [官方注册表](../apps/desktop/src/plugins/officialPlugins.ts) 开始。九个官方插件按需加载。外部 JSON 只提供声明信息，不执行脚本，也不能取代已有处理器。需要运行自定义算法时，在受信任的应用代码中注册模块。

1. **声明和启用**。manifest 给出唯一 id、名称、版本、种类和命令。solverBackend 可为 `analytic`、`rust-bvh`、`hybrid`，描述求解路径。注册后按 id 启用。用 onEnable / onDisable 管理资源，selfCheck 提供可重复的自检。
2. **分派**。[命令入口](../apps/desktop/src/app/commands/pluginCommands.ts) 按已启用的注册项分派。命令键去首尾空白、前置 `!` 和 `_` 并转小写。保持既有命令名与[蓝图清单](../crates/tomo-blueprint/src/plugins.rs)一致。用 [schema](../apps/desktop/src/plugins/parameters.ts) 校验参数，界面可补充字段描述。处理器返回命令执行结果，通过 report 提交数据行。
3. **读取**。[场景快照](../apps/desktop/src/plugins/scene.ts) 将可见普通网格、原生显示网格和共享资产与编辑状态隔离。坐标以米计，Z 向上。读取边界、图层、太阳、原生元数据与 archPropsMap。材料按对象、图层绑定及建筑语义解析。标定须记录来源，对象标定优先于材料标定。反照率、发射率和吸声系数在 [0,1]，温度高于绝对零度。未标定资产使用情景输入，不能当作实测值。
4. **求解**。[science.ts](../apps/desktop/src/plugins/science.ts) 将 solveScene 的网格与请求交给 [Worker](../apps/desktop/src/plugins/science.worker.ts) 或[原生桥](../apps/desktop/src/plugins/nativeScience.ts)。每个普通网格对应一个分类，探针是 `[x,y,z,nx,ny,nz]`。区分普通网格索引和资产所有者标记 `0xffffffff`。首交距离 −1 表示未命中。共享源几何与实例变换分离，带 UV 的裁切面按透明度决定是否继续追踪。
5. **发布和引用**。用 `host.publish(meshes, curves, label, layer)` 将热力网格、射线或曲线作为一次可撤销操作写入结果层。按命令键登记 panels 的 title 和 load，供[工作台](../apps/desktop/src/plugins/ui/Workbench.tsx)懒加载。exporters 返回 Blob 或对应 Promise。citations 登记 label、DOI 和 URL，供导出 BibTeX。

最小注册例，统计指定图层的普通网格。实例数量需另行统计。

```ts
pluginRegistry.register({
  manifest: {
    id: "lab-mesh-count", name: "Lab Mesh Count", version: "1.0.0",
    kind: "custom", commands: ["LabMeshCount"], solverBackend: "analytic",
  },
  commands: {
    LabMeshCount: {
      schema: { Layer: { type: "string", required: true } },
      handler({ parameters, host, report }) {
        const count = host.readScene().meshes.filter(m => m.layer === parameters.Layer).length
        report?.({ rows: [{ count }] })
        host.log("result", String(count))
        return true
      },
    },
  },
})
pluginRegistry.enable("lab-mesh-count")
```

[实验清单](../apps/desktop/src/plugins/experiment.ts) 使用 `tomo.experiment/1`，记录算法版本、参数快照、种子、时间戳、代码提交及场景修订等来源。保留原工程、贴图、逐时气象输入和材料标定，清单本身不含整个场景。[实验包](../apps/desktop/src/plugins/exporters.ts) 包含 ExperimentManifest.json、results.csv 和 results.json，按命令提供的数据附带 GeoJSON 或 JSON-LD。界面仅预览前 100 行，核对时读取完整导出文件。

## 物理与数值验证

下表给出绝对误差。0 表示该用例记录的数值一致，未保留单独差值时只列通过的上界。原生入口见[科学射线测试](../crates/tomo-render-gpu/src/trace/science/tests.rs)和[批协议](../crates/tomo-render-gpu/src/trace/science_packet.rs)。

### 天空、植被与直射

以 Fibonacci 中点采样，半球按投影权重 2 cosθ/N 积分，球面绿视率按 2N 条等权射线统计。天空、植被、建筑、地面分别归类，地面需真实建模。SVF 与 GVI 的分母和权重不同，不可直接相加。

| 基准 | N | 理论值 | 实测 | 绝对误差 | 容差 |
|---|---:|---:|---:|---:|---:|
| 无遮挡水平面 SVF | 4096 | 1 | 1 | 0 | 0.01 |
| 街谷 H=2 m | 16384 | 0.928476691 | 0.928472228 | 0.000004463 | 0.02 |
| 街谷 H=5 m | 16384 | 0.707106781 | 0.707193431 | 0.000086649 | 0.02 |
| 街谷 H=10 m | 16384 | 0.447213595 | 0.447287213 | 0.000073618 | 0.02 |
| 街谷 H=20 m | 16384 | 0.242535625 | 0.242657669 | 0.000122044 | 0.02 |
| 街谷 H=50 m | 16384 | 0.099503719 | 0.099492446 | 0.000011273 | 0.02 |
| 距 4 m × 4 m 绿墙中心 2 m，球面 GVI | 8192 | 1/6 | 0.166625977 | 0.000040690 | 0.002 |
| 四类占比守恒 | — | 1 | ≈1 | <1e−12 | 1e−12 |

街谷宽 W=10 m，长 10,000 m，探针置于地面中心。无限长极限为 cos(arctan(2H/W))。常引用的 0.000074 对应 H=W。绿墙占立体角 2π/3，除以 4π 得 1/6。首交用例检查 2 m 和 5 m，透明贴图两实例按顺序返回 `[-1,2,-1,2]` m。

### NOAA 与逐时日照

太阳位置按 [solar.ts](../apps/desktop/src/render/solar.ts) 的固定时差计算，不含大气折射。每小时取 1–60 个子区间中点，默认 4 个。直射通量为可见性 × DNI × max(0, n·s)，日照时数按太阳在地平线上且无遮挡的时段累积。水平散射用 DHI × SVF × 白昼时间占比。对 W/m² 乘小时再除 1000 得 kWh/m²。使用逐时 Hourly 输入或情景常量 DNI/DHI（示例 800/120 W/m²）。逐时结果不含 TS03 的一次反射。

| 检查 | 期望 | 实测或比较结果 | 绝对误差 |
|---|---|---|---:|
| 正午水平面，DNI=900 W/m² | 900 | 900 | 0 |
| 太阳向量 (4,0,3) 归一化 | 540 W/m² | 540.00002146 | 0.00002146，容差 0.0001 |
| 夜间、背面、遮蔽 | 0 W/m² | 0 | 0 |
| 四个半小时步 | 1.5 h，0.7 kWh/m² | 日照时数一致 | 0 h，能量差约 1.19e−8，容差 1e−7 |
| DNI 为零 | 几何日照判定保持 | 能量归零，时数保持 | 0 |
| 极昼 / 极夜，DHI=125 | 0.125 / 0 kWh/m² | 0.125 / 0 | 0 |
| 2026 大寒 300°、冬至 270° | UTC+8 为 1 月 20 日、12 月 22 日，UTC 冬至为 12 月 21 日 | 日期一致 | 0 天 |
| 2024 闰年 | 8784 小时 | 逐时和与年直射积分对照 | 1.93e−12 kWh/m² |
| 闰年跨端对照 | 17,568 值 | 原生与 Worker | 最大差 0 |

节气检查验证日期与时区。年度求和及跨端检查验证实现一致性，不能由此推断太阳角度的观测误差。2 h 门槛统计仅代表本次网格采样达标比例。

### 六向通量和 MRT

按 XP、XN、YP、YN、ZP、ZN 导出六个面。各面的 K 为直射、天空散射和 Lambert 一次反射短波之和，L 为长波通量，单位均为 W/m²。站姿四侧各占 0.22，上下各占 0.06。吸收率 0.70、人体发射率 0.97 时，

$$
T_{mrt}=\left[\frac{\sum_i w_i(L_i+0.70 K_i/0.97)}{5.670374419\times10^{-8}}\right]^{1/4}-273.15 .
$$

| 算例 | 理论值 | 实测绝对误差 | 测试门槛 |
|---|---|---:|---:|
| 等温黑体封闭腔，N=2048，壁温 −10、25、48 °C | MRT 等于壁温 | 最大 5.68434e−14 °C | <0.1 °C |
| 封闭腔六面三项短波 | 全为 0 | 0 | 严格相等 |
| 水平面上方 1 m，上向直射 / 散射 / 反射 | 800 / 100 / 0 | 0 | 严格相等 |
| 下向直射 / 散射 / 反射 | 0 / 0 / 225 | 0 | 严格相等 |
| 四侧直射 | 0 | 0 | 严格相等 |
| 四侧天空散射 | 50 | 最大约 0.012330 | <0.1 |
| 四侧一次反射 | 112.5 | 最大约 0.027742 | <0.2 |
| 六面长波 | σ × 298.15⁴ | 最大约 7.96e−13 | <1e−8 |

平面算例 N=4096，地面反照率 0.25，发射率 0.75，地面和天空均为 25 °C。下向接收 0.25 × (800 + 100) = 225 W/m²，垂直面各接收一半。测试还要求 8 线程八点结果与单点重复完全一致。材料温度与气象条件是输入，本算例未求解地表瞬态热平衡。

### UTCI 独立数值对照

P2g 以六向 MRT 为输入，按 [Bröde 等的 UTCI 近似](https://doi.org/10.1007/s00484-011-0454-1) 计算。以 Hardy 饱和蒸气压换算水汽压，使用气温、10 m 风速、MRT 与气温之差、蒸气压四个变量。210 个系数分别与 thermofeel 2.3.0 和 pythermalcomfort 4.9.1 核对。此项是参考实现对照，不是闭式物理解。

- 气温 −50 至 50 °C，风速 0.5 至 17 m/s，温差 −30 至 70 °C，RH 0–100%，水汽压至多 5 kPa。超域留空并记录原因。1.5 m 是探针高度，不能把该高度的风速直接当作 10 m 风速。
- 十级分界为 −40、−27、−13、0、9、26、32、38、46 °C，恰在边界取相邻较轻一级。气温与 MRT 均为 25 °C、风速 1 m/s、RH 50% 时约为 24.61212626 °C。
- NumPy `default_rng(715)` 按气温、风速、温差、RH 顺序在上述区间各抽取 2000 个均匀样本，剔除水汽压超域值。1882 个有效点与 thermofeel 的最大绝对差约 1.393e−12 °C。树冠 128 点最大差约 1.315e−13 °C，庭院 ZIP 的 320 点最大差约 1.279e−13 °C。

## 共享实例实测

固定种子 42，一份树冠含 13,107 个叶片四边形、26,214 个源三角形。16 × 8 个实例等效 3,355,392 面，水平间距 4 m 和 7 m，中心高度 3.5 m。128 个 1.5 m 探针，每点 N=512，球面共 131,072 条射线。数据来自程序生成的复杂几何场景。

| 记录 | 工作量 | 原生 8 线程 | Chromium Worker | 跨端最大差 |
|---|---|---:|---:|---|
| #1346 | 加 2652 面街区，建树与视因子分计 | 13.97 + 107.04 ms | — | — |
| #1357 | TOMO Asset 共享树冠视因子 | — | 807.7 ms | — |
| #1366 TS01 | 首交、视因子、直射 | 116.95 ms | 628.6 ms | 1848 值，0 |
| #1368 TS02 | 加 96 个太阳时步 | 183.04 ms | 937.5 ms | 8184 值，0 |
| #1370 TS03 | 六向通量和 MRT | 188.79 ms | 1330 ms | 5148 值，0 |
| #1378 | 视因子、辐射和 UTCI，后台同时编译 Rust | — | 6614.1 ms | 128 点，约 1.315e−13 °C |

协议对照总数包含配套小场景。TS03 大场景请求 4,130,058 B，响应 39,936 B。原生协议计时含解码、建树、查询和编码，不含桌面 IPC。Worker 端含打包、初始化与返回。没有实测 Windows WebView IPC 延迟。不同协议和负载下的单次计时不能直接推导加速比或承诺帧率。

并发编译期间另测街区建树 36.95 ms、查询 613.72 ms。等价树冠 TS03 复测为 856.81、671.39、586.37 ms，MRT 均在 33.280424–33.366535 °C。复测输入为天顶太阳、DNI 900、DHI 120、天空 14 °C、下半球 25 °C，人体吸收率 / 发射率 0.70 / 0.97，植被反照率 / 发射率 / 温度 0.20 / 0.95 / 30 °C。

## 一键复验与交互检查

在仓库根目录使用 PowerShell，先安装项目要求的 Rust、Node.js 和 npm。首次运行需联网获取锁定依赖。整块执行下面的脚本。任一命令失败即停止。原生测试会打印实际线程数、建树和查询时间，取决于运行机器。脚本重建[街区和树冠基准](../crates/tomo-render-gpu/tests/architecture.rs)，不回放历史 IPC 或浏览器计时。

```powershell
$ErrorActionPreference = 'Stop'
function Invoke-CheckedCommand {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program exited with $LASTEXITCODE" }
}
$gpu = @('test','--manifest-path','crates/tomo-render-gpu/Cargo.toml','--release','--locked')
Invoke-CheckedCommand cargo ($gpu + @('--lib','science','--','--nocapture'))
Invoke-CheckedCommand cargo ($gpu + @('--test','architecture','--','--nocapture','--test-threads=1',
    'science_uses_instanced_district_and_garden_cutouts','shared_canopies_at_pedestrian_height'))
Push-Location apps/desktop
try {
    Invoke-CheckedCommand npm @('ci')
    Invoke-CheckedCommand npm @('test','--','--minWorkers=1','--maxWorkers=6',
        'src/plugins','src/__tests__/microclimatePlugin236.test.ts')
} finally {
    Pop-Location
}
```

P2g 提交 89812f51 的运行记录为原生 science 12 项、复杂场景 2 项、前端专项 14 个文件 168 项通过。前端全量使用 `npm test -- --minWorkers=1 --maxWorkers=6`，8170 项通过，3 项既有跳过。全工作区另用 `cargo test --workspace --exclude tomo-desktop --locked -j 1`。以上专项测试不替代全工作区测试。

### 从工作台复核导出和撤销

1. 准备 wasm32-unknown-unknown 目标和与锁文件一致的 wasm-bindgen CLI（验证时 0.2.130）。在 apps/desktop 运行 `npm run dev`，用 Chromium 打开本地地址。执行 PlugInManager，启用 Urban Microclimate & Solar，运行自检。
2. 在空工程执行 SolarCourtyard。运行 ViewFactors，使用 100 m × 80 m 区域、20 × 16 网格、绝对高度 1.5 m 和 1024 样本。确认结果层和 320 个采样点。
3. 运行 SolarHours，日期 2026-12-21，纬度 39.9°，经度 116.4°，UTC+8，北向偏转 0°。逐时表应有 320 × 24 = 7680 行。记录中 98/320 点至少有 2 h 日照。
4. 在同一基准场景运行 RadiantComfort，时间取当地第 720 分钟。记录中 MRT 为 29.81–56.33 °C。P2g 气温 30 °C、10 m 风速 2 m/s、RH 60% 时 UTCI 为 30.43031–36.81930 °C，覆盖中等和强热应激。
5. 导出 ZIP，核对清单提交哈希、参数、单位和结果行数。按上式逐行复算 MRT，再以未四舍五入的 MRT 对照 UTCI。撤销和重做各一次，记录中对象计数为 3 → 2 → 3。各轮比较使用同一原始场景，避免把上一轮结果当作遮挡几何。
