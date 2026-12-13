/** Original procedural study inspired by Harbin Opera House. Metres, Z up. */
import type { OpenRhinoProjectFile } from "../core/projectIO";
import type { CurveData, TriMeshData } from "../types/blueprint";

type P = [number, number, number];
type Surface = (u: number, v: number) => P;
const DATE = "2026-12-13T12:00:00+08:00";
const NAME = "冰原回声 · 哈尔滨大剧院意向";
const palette = {
  "A01 · 主剧场雪壳": 0xf4f3ed,
  "A02 · 小剧场雪壳": 0xe5ecee,
  "A03 · 冰河峡谷幕墙": 0x294752,
  "A04 · 壳面拼缝与竖梃": 0x8b9da3,
  "L01 · 湿地与场地": 0x869b91,
  "L02 · 入口广场与栈桥": 0xc9c4b6,
  "L03 · 水面与草洲": 0x668b93,
  "L04 · 冬季植栽": 0x365b53,
  "G01 · 壳面控制轮廓": 0xb8c8cb,
} as const;
type Layer = keyof typeof palette;
const rgb = (x: number): P => [x >> 16, (x >> 8) & 255, x & 255];
const TAU = 2 * Math.PI;

function patch(mesh: TriMeshData, nu: number, nv: number, f: Surface, flipped = false) {
  const base = mesh.positions.length;
  for (let i = 0; i <= nu; ++i) {
    for (let j = 0; j <= nv; ++j) {
      mesh.positions.push(f(i / nu, j / nv));
      mesh.normals.push([0, 0, 0]);
    }
  }
  function tri(a: number, b: number, c: number) {
    if (flipped) [b, c] = [c, b];
    const [p, q, r] = [mesh.positions[a]!, mesh.positions[b]!, mesh.positions[c]!];
    const x = q[0] - p[0], y = q[1] - p[1], z = q[2] - p[2];
    const d = r[0] - p[0], e = r[1] - p[1], f = r[2] - p[2];
    const n: P = [y * f - z * e, z * d - x * f, x * e - y * d];
    if (Math.hypot(...n) < 1e-9) return;
    mesh.indices.push(a, b, c);
    for (const k of [a, b, c]) {
      const t = mesh.normals[k]!;
      t[0] += n[0]; t[1] += n[1]; t[2] += n[2];
    }
  }
  for (let i = 0; i < nu; ++i) {
    for (let j = 0; j < nv; ++j) {
      const a = base + i * (nv + 1) + j, b = a + nv + 1;
      tri(a, b, b + 1); tri(a, b + 1, a + 1);
    }
  }
  for (let i = base; i < mesh.normals.length; ++i) {
    const n = mesh.normals[i]!, l = Math.hypot(...n);
    mesh.normals[i] = l > 0 ? [n[0] / l, n[1] / l, n[2] / l] : [0, 0, 1];
  }
}

function shell(main: boolean): Surface {
  return (u, v) => {
    const t = 2 * u - 1;
    const envelope = Math.pow(Math.max(0, Math.sin(Math.PI * u)), 0.77);
    const cross = 2 * v - 1;
    const signed = main ? 1 : -1;
    const halfWidth = 1.2 + (main ? 38 : 29) * envelope;
    const spine = (main ? 38 : 31) + 10 * Math.sin(Math.PI * t * 0.84)
      + (main ? 8 : 5) * (1 - t * t);
    const crest = Math.pow(Math.max(0, Math.sin(Math.PI * v)), 0.8);
    const summit = (main ? 51 : 20) * envelope * (1 - 0.24 * t);
    const rim = (0.2 + (main ? 13 : 10) * envelope * (1 + 0.30 * t))
      * (1 - Math.pow(v, 0.65));
    return [
      (main ? -88 + 162 * u : -51 + 136 * u) + 10 * cross * envelope,
      signed * (spine + halfWidth * cross),
      0.12 + rim + summit * crest * (1 + 0.16 * Math.sin(TAU * u) * cross),
    ];
  };
}

export function createHarbinOperaHouse(includeGuides = false): OpenRhinoProjectFile {
  const layers = Object.entries(palette).map(([name, color]) => ({ name, color: rgb(color) }));
  const meshes: TriMeshData[] = [], curves: CurveData[] = [];
  function mesh(layer: Layer, id: string, name: string, color: number = palette[layer], opacity = 1) {
    const m: TriMeshData = {
      id, name, layer, color: rgb(color).map((c) => Math.round(181 * (c / 255) ** 2.2)) as P,
      positions: [], normals: [], indices: [], edges: [], opacity,
      roughness: opacity === 1 ? 0.53 : 0.24, metalness: opacity === 1 ? 0.07 : 0.18,
    };
    meshes.push(m);
    return m;
  }
  function guide(id: string, name: string, f: (u: number) => P) {
    const points = Array.from({ length: 65 }, (_, i) => {
      const [x, y, z] = f(i / 64);
      return { x, y, z };
    });
    curves.push({ id, name, layer: "G01 · 壳面控制轮廓", kind: "Polyline", closed: false, points });
  }
  const ground = mesh("L01 · 湿地与场地", "opera-site", "湿地基底");
  patch(ground, 1, 1, (u, v) => [-161 + 322 * u, -120 + 240 * v, -0.65]);
  const lagoon = mesh("L03 · 水面与草洲", "opera-water", "湿地水面", 0x587d89);
  const islands = mesh("L03 · 水面与草洲", "opera-islands", "退水草洲", 0x9da995);
  function oval(m: TriMeshData, x: number, y: number, a: number, b: number, z: number, phase: number) {
    patch(m, 3, 72, (u, v) => {
      const t = TAU * v;
      const wave = 1 + 0.08 * Math.sin(3 * t + phase) + 0.05 * Math.cos(5 * t);
      return [x + a * u * wave * Math.cos(t), y + b * u * wave * Math.sin(t), z + (1 - u) * 0.03];
    });
  }
  oval(lagoon, -107, 60, 49, 39, -0.48, 0.4);
  oval(lagoon, 97, -78, 57, 38, -0.47, 0.2);
  oval(islands, -115, 66, 20, 12, -0.40, 2);
  oval(islands, 116, -79, 21, 11, -0.40, 0.5);
  const plaza = mesh("L02 · 入口广场与栈桥", "opera-plaza", "冰河峡谷步行广场");
  patch(plaza, 54, 12, (u, v) => {
    const t = 2 * u - 1;
    const width = 5 + 14 * t * t;
    return [-140 + 275 * u, -5 + 11 * Math.sin(Math.PI * t * 0.92) + (2 * v - 1) * width, -0.14];
  });
  const walks = mesh("L02 · 入口广场与栈桥", "opera-walks", "滨水弧形栈桥", 0xa4a79d);
  for (const [cx, cy, radius, phase] of [[-91, 38, 43, 0.3], [89, -51, 41, 3.5]] as const) {
    patch(walks, 62, 2, (u, v) => {
      const t = phase + 3.1 * u, r = radius + 2.2 * v;
      return [cx + r * Math.cos(t), cy + 0.8 * r * Math.sin(t), -0.11];
    }, true);
  }
  const trees = mesh("L04 · 冬季植栽", "opera-trees", "边缘疏植 · 雪松");
  for (let i = 0; i < 29; ++i) {
    const side = i % 2 ? 1 : -1;
    const x = -127 + 9 * i, y = side * (91 + 9 * Math.sin(i * 1.6));
    const h = 3.8 + 0.7 * (i % 5);
    for (let j = 0; j < 3; ++j) {
      patch(trees, 1, 7, (u, v) => {
        const a = v * TAU, r = h * (0.19 - j * 0.037) * (1 - u);
        return [x + r * Math.cos(a), y + r * Math.sin(a), h * (0.22 + 0.21 * j + 0.37 * u)];
      }, true);
    }
  }

  for (const main of [true, false]) {
    const f = shell(main), key = main ? "grand" : "studio";
    const layer = main ? "A01 · 主剧场雪壳" : "A02 · 小剧场雪壳";
    const panel = mesh(layer, "opera-" + key, main ? "主剧场 · 流动覆雪壳面" : "小剧场 · 低伏覆雪壳面");
    patch(panel, 100, 34, f, !main);
    const seams = mesh("A04 · 壳面拼缝与竖梃", "opera-seam-" + key, "折线金属屋面拼缝", 0xa1aeb0);
    for (let j = 1; j < 18; ++j) {
      const middle = j / 18;
      patch(seams, 100, 1, (u, v) => {
        const [x, y, z] = f(u * 0.96 + 0.02, middle + (v - 0.5) * 0.0017);
        return [x, y, z + 0.085];
      }, !main);
    }
    const glazing = mesh("A03 · 冰河峡谷幕墙", "opera-glass-" + key, "峡谷侧玻璃与后退门厅", 0x294752, 0.92);
    function glass(u: number, v: number): P {
      const [x, y, z] = f(u * 0.91 + 0.045, 0);
      return [x, y + (main ? 1 : -1) * (1.1 - v) * 1.7, 0.04 + v * (z - 0.13)];
    }
    patch(glazing, 84, 7, glass, !main);
    const mullions = mesh("A04 · 壳面拼缝与竖梃", "opera-mullion-" + key, "峡谷幕墙竖梃", 0x4e656d);
    for (let i = 1; i < 42; ++i) {
      const mid = i / 42;
      patch(mullions, 1, 5, (u, v) => {
        const [x, y, z] = glass(mid + (u - 0.5) * 0.0015, v);
        return [x, y + (main ? -0.085 : 0.085), z];
      }, !main);
    }
    for (const [j, v] of [0, 0.3, 0.5, 0.7, 1].entries()) {
      if (includeGuides) guide("opera-control-" + key + "-" + j, "参数化横向分带 " + (j + 1), (u) => f(u, v));
    }
  }
  const views: [string, P, P][] = [
    ["01 · 冰原鸟瞰", [117, -176, 112], [0, 0, 10]],
    ["02 · 峡谷入口", [-131, -18, 12], [-22, 1, 18]],
    ["03 · 主剧场金属拼缝", [-70, 108, 71], [1, 35, 21]],
    ["04 · 湿地回望", [146, 92, 42], [5, 4, 12]],
  ];
  const layerStates = [
    { name: "Full", omit: "G01" },
    { name: "Shells", omit: "L" },
  ].map(({ name, omit }) => ({
    name, createdAt: Date.parse(DATE), layers: layers.map((layer) => ({
      name: layer.name, visible: !layer.name.startsWith(omit), locked: false,
      color: "#" + layer.color.map((c) => c.toString(16).padStart(2, "0")).join(""),
    })),
  }));
  return {
    app: "OpenRhino-RS", schemaVersion: 2, name: NAME, savedAt: DATE,
    meshes, curves, layers, activeLayer: "A01 · 主剧场雪壳", layerStates,
    blueprint: {
      name: NAME, version: "1.0",
      description: "原创参数化意向 · 非测绘或施工模型 · 双剧场曲面、峡谷幕墙及湿地景观",
      nodes: [], wires: [],
    },
    namedViews: views.map(([name, position, target], i) => ({
      id: "opera-view-" + i, name, position, target, createdAt: Date.parse(DATE) + i,
    })),
    displayMode: "shaded",
  };
}
