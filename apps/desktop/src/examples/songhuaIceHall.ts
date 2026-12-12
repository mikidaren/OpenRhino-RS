/**
 * 雪汀 / Songhua Ice Hall. Original schematic study. Metres, Z up.
 * Each layer and assembly is native project data. No assets, renderer or
 * persistent state are loaded until the File menu requests this example.
 */
import type { OpenRhinoProjectFile } from "../core/projectIO";
import type { CurveData, TriMeshData } from "../types/blueprint";

type P = [number, number, number];
type Mesh = TriMeshData;
const rgb = (hex: number): P => [hex >> 16, hex >> 8 & 255, hex & 255];
const plus = (a: P, b: P): P => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const diff = (a: P, b: P): P => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const scale = (v: P, n: number): P => [v[0] * n, v[1] * n, v[2] * n];
const cross = ([a, b, c]: P, [x, y, z]: P): P => [b*z-c*y, c*x-a*z, a*y-b*x];
const unit = (v: P) => scale(v, 1 / Math.hypot(...v));
const snap = (v: P): P => v.map(x => Math.round(x * 100000) / 100000) as P;
const date = "2026-12-13T00:00:00+08:00";
const name = "雪汀 · 松花江冰上运动馆";
const bay = 6;
const span = 48;
const half = span / 2;
const crown = (y: number) => 9.2 + 5.1 * (1 - (y / half) ** 2);
const monitor = (y: number) => 0.38 + 1.05 * (1 - (y / half) ** 2);
const axes = Array.from({ length: 13 }, (_, i) => (i - 6) * bay);
const stations = Array.from({ length: 17 }, (_, i) => (i - 8) * 3);

const palette = {
  "A01 · 南门导向": 0xea4c26, "A02 · 入口雨棚": 0xb86638,
  "A03 · 西段屋面": 0xd4e1e4, "A04 · 东段屋面": 0xd4e1e4,
  "A05 · 西段幕墙": 0x6097a5, "A06 · 东段幕墙": 0x6097a5,
  "S01 · 西段木拱": 0xd09351, "S02 · 东段木拱": 0xd09351,
  "S03 · 钢柱与支撑": 0x304958, "A07 · 看台": 0x296779,
  "A08 · 冰场": 0xc5e2eb, "A09 · 场边与球门": 0xc13a30,
  "M01 · 风管与照明": 0x527e88, "A10 · 附属用房": 0xa75135,
  "M02 · 待协调": 0xf34e22,
  "L01 · 场地": 0xb6bfbc, "G01 · 轴网与轮廓": 0x6998ae,
};
type Layer = keyof typeof palette;
const layers = Object.entries(palette).map(([name, color]) => ({ name, color: rgb(color) }));
const steel = 0x243f4b, oak = 0xf0ac65, bronze = 0x99512f, snow = 0xf3f5ef;

// Split face vertices to preserve hard edges and authored normals when opening in a viewport.
function face(m: Mesh, a: P, b: P, c: P, d?: P) {
  const i = m.positions.length;
  const n = snap(unit(cross(diff(b, a), diff(c, a))));
  m.positions.push(snap(a), snap(b), snap(c));
  m.normals.push(n, n, n);
  m.indices.push(i, i + 1, i + 2);
  if (d) {
    m.positions.push(snap(d));
    m.normals.push(n);
    m.indices.push(i, i + 2, i + 3);
  }
}

// Extrude a CCW quadrilateral along a vector pointing out of its visible side.
function panel(m: Mesh, a: P, b: P, c: P, d: P, rise: P) {
  const e = plus(a, rise), f = plus(b, rise), g = plus(c, rise), h = plus(d, rise);
  face(m, d, c, b, a); face(m, e, f, g, h);
  face(m, a, b, f, e); face(m, b, c, g, f);
  face(m, c, d, h, g); face(m, d, a, e, h);
}

function box(m: Mesh, x: number, y: number, z: number, w: number, d: number, height: number) {
  const l = x - w/2, r = x + w/2, s = y - d/2, n = y + d/2;
  panel(m, [l,s,z], [r,s,z], [r,n,z], [l,n,z], [0,0,height]);
}

function member(m: Mesh, a: P, b: P, width: number, depth = width) {
  const span = diff(b, a), axis = unit(span);
  const side = unit(cross(Math.abs(axis[2]) > 0.99 ? [0,1,0] : [0,0,1], axis));
  const u = scale(side, width/2), v = scale(cross(axis, side), depth/2);
  panel(m, diff(diff(a,u),v), diff(plus(a,u),v), plus(plus(a,u),v), plus(diff(a,u),v), span);
}

function loop(m: Mesh, path: P[], width: number, height: number) {
  path.forEach((a,i) => member(m, a, path[(i+1)%path.length], width, height));
}

function circle(x: number, y: number, z: number, r: number, count = 36): P[] {
  return Array.from({ length: count }, (_, i) => {
    const t = i * Math.PI*2 / count;
    return [x + r*Math.cos(t), y + r*Math.sin(t), z] as P;
  });
}

export function createIceHall(): OpenRhinoProjectFile {
  const meshes: Mesh[] = [], curves: CurveData[] = [];
  const blocks: NonNullable<OpenRhinoProjectFile["blocks"]> = [];
  const blockInstances: NonNullable<OpenRhinoProjectFile["blockInstances"]> = [];
  function part(layer: Layer, id: string, name: string, color = palette[layer], opacity = 1): Mesh {
    // The viewport expects linear RGB triplets on meshes. Layer swatches use sRGB.
    const linear = rgb(color).map(c => Math.round(157 * (c / 255) ** 2.2)) as P;
    const m = { id, name, layer, color: linear, positions: [], normals: [], indices: [], edges: [],
      opacity, metalness: color === steel ? 0.42 : 0.04, roughness: opacity < 1 ? 0.2 : 0.62 };
    meshes.push(m);
    return m;
  }
  function guide(id: string, name: string, points: P[], closed = false) {
    curves.push({ id, name, layer: "G01 · 轴网与轮廓", kind: closed ? "Polyline" : "Line", closed,
      points: points.map(([x,y,z]) => ({x,y,z})), color: rgb(0x427593) });
  }

  // Forecourt, low plinth, long paving joints and access aisles. Ice datum is +0.000.
  const ground = part("L01 · 场地", "L-plaza", "南广场与后勤通道", 0xa2adae);
  const base = part("L01 · 场地", "L-base", "场馆基座", 0x87979a);
  const paving = part("L01 · 场地", "L-pavers", "广场分缝与入口铺装", 0x5a747c);
  box(ground, 0,-2,-0.8,94,70,0.68);
  box(base, 0,0,-0.68,73,49,0.65);
  for (const x of axes) {
    box(paving,x,-30.75,-0.12,0.055,12.5,0.012);
    guide("axis-"+x, "轴 "+(x / bay + 7), [[x,-26,0.018],[x,26,0.018]]);
  }
  for (const y of [-24, 0, 24]) guide("datum-"+y, "横轴 Y "+y, [[-39,y,0.018],[39,y,0.018]]);
  for (let y = -36; y <= -27; y += 3) box(paving,0,y,-0.12,94,0.045,0.012);
  box(paving,0,-28,-0.12,24,7,0.09);
  guide("profile", "南广场 · 雨棚扩建轮廓 6 × 3 m", [[12,-34.5,0],[18,-34.5,0],[18,-31.5,0],[12,-31.5,0]], true);
  const beds = part("L01 · 场地", "L-beds", "下沉树池与长椅", 0x476555);
  const benches = part("L01 · 场地", "L-benches", "木坐凳", oak);
  for (const s of [-1,1]) {
    for (const x of [19, 29, 39]) {
      box(beds,s*x,-30.6,-0.12,7.2,2.6,0.42);
      box(benches,s*x,-32,0.1,7.2,0.55,0.21);
    }
    box(beds,s*42,4,-0.12,2.6,40,0.36);
  }
  // Three folded tiers per spruce. Keep the planting in two objects instead of hundreds of leaves.
  const trees = part("L01 · 场地","L-spruce","云杉 · 入口及两翼",0x31605c);
  const trunks = part("L01 · 场地","L-trunks","树干与庭院灯柱",steel);
  function spruce(x: number, y: number, h: number) {
    box(trunks,x,y,0.23,0.2,0.2,h*0.44);
    for (const tier of [0,1,2]) {
      const ring = circle(x,y,h*(0.23+0.19*tier),h*(0.23-0.043*tier),8);
      ring.forEach((p,i) => face(trees,p,ring[(i+1)%ring.length],[x,y,h*(0.72+0.14*tier)]));
    }
  }
  for (const s of [-1,1]) {
    for (const x of [19,29,39]) {
      spruce(s*(x-1.5),-30.6,4.4);
      spruce(s*(x+1.3),-30.6,3.2);
    }
    for (let j=0; j<8; j++) spruce(s*42,-13+j*4.8,4.2+j%3);
  }
  // Deliberately separate objects. Use the centre fin for Move / Copy / Undo.
  for (const [i,x] of [0,3.6,7.2].entries()) {
    const id = "P0"+(i+1);
    const fin = part("A01 · 南门导向",id,id+" · 南门导向板");
    box(fin,x,-30,-0.03,0.16,1.05,2.7);
  }
  const entry = part("A02 · 入口雨棚","A-entry","南门 · 折边雨棚",bronze);
  const ribs = part("A02 · 入口雨棚","A-ribs","南门 · 木格栅",oak);
  box(entry,0,-26.55,4.33,25.2,5.7,0.28);
  for (let x = -12; x <= 12; x += 0.5) box(ribs,x,-26.55,4.08,0.12,5.7,0.25);
  for (const x of [-12,-6,6,12]) box(entry,x,-28,-0.03,0.26,0.26,4.36);
  // Interior frames share a pair of V piers. The two gables have straight end posts.
  const support = part("S03 · 钢柱与支撑","S-pier-definition","标准 V 柱",steel);
  for (const s of [-1,1]) {
    box(support,0,s*23.45,-0.03,0.82,0.88,0.8);
    for (const foot of [-1,1])
      member(support,[0,s*23.45,0.74],[foot*1.5,s*23.45,7.05],0.26,0.36);
    box(support,0,s*23.45,6.94,3.45,0.5,0.64);
  }
  const frameName = "S-01 · 双侧 V 柱";
  blocks.push({ name: frameName, basePoint: [0,0,0], meshes: [support], curves: [] });
  meshes.pop(); // only placed instances belong in the scene
  for (const [i,x] of axes.entries()) {
    const number = String(i+1).padStart(2,"0");
    const id = "S-pier-"+number;
    if (Math.abs(x) < 36) {
      meshes.push({ ...support, id, name: "V 柱 · "+number+" 轴",
        positions: support.positions.map(p => snap(plus(p,[x,0,0]))) });
      blockInstances.push({ id: "pier-pair-"+number, blockName: frameName,
        insertion: [x,0,0], scale: 1, angleDeg: 0, objectIds: [id] });
    } else {
      const end = part("S03 · 钢柱与支撑",id,"山墙端柱 · "+number+" 轴",steel);
      for (const side of [-1,1]) box(end,x,side*23.45,-0.03,0.46,0.62,7.61);
    }

    const structural = x <= 0 ? "S01 · 西段木拱" : "S02 · 东段木拱";
    const timber = part(structural,"S-arch-"+number,"弧形胶合木弦杆 · "+number+" 轴",oak);
    const web = part(structural,"S-web-"+number,"钢腹杆与节点 · "+number+" 轴",steel);
    const top = (y: number): P => [x,y,crown(y)];
    const bottom = (y: number): P => [x,y,7.55+3.9*(1-(y/half)**2)];
    for (let j=0; j<stations.length-1; j++) {
      const a = stations[j], b = stations[j+1];
      member(timber,top(a),top(b),0.44,0.66);
      member(timber,bottom(a),bottom(b),0.36,0.41);
      member(web,j%2 ? bottom(a) : top(a),j%2 ? top(b) : bottom(b),0.14);
      box(web,x,a,crown(a)-0.38,0.48,0.16,0.76);
    }
    for (const s of [-1,1]) member(web,bottom(s*half),top(s*half),0.32);
  }

  // Twelve independent roof cassettes. The high edge of each meets vertical glazing.
  for (let i=0; i<axes.length-1; i++) {
    const x = axes[i], next = x+bay, n = String(i+1).padStart(2,"0");
    const roof = x < 0 ? "A03 · 西段屋面" : "A04 · 东段屋面";
    const facade = x < 0 ? "A05 · 西段幕墙" : "A06 · 东段幕墙";
    const skin = part(roof,"R-"+n,"折面金属屋面 · "+n);
    const seams = part(roof,"R-purlin-"+n,"檩条与压边 · "+n,0x648189);
    const daylight = part(roof,"R-monitor-"+n,"高侧采光带 · "+n,0x37778b,0.8);
    const low = (y: number): P => [x, y, crown(y)+0.53];
    const high = (y: number): P => [next, y, crown(y)+0.53+monitor(y)];
    for (let j=0; j<stations.length-1; j++) {
      const a = stations[j], b = stations[j+1];
      panel(skin,low(a),high(a),high(b),low(b),[0,0,0.18]);
      panel(daylight,plus(low(a),[bay,0,0]),plus(low(b),[bay,0,0]),high(b),high(a),[0.06,0,0]);
      member(seams,plus(high(a),[0,0,0.18]),plus(high(b),[0,0,0.18]),0.11);
    }
    for (const y of stations) {
      member(seams,plus(low(y),[0,0,-0.1]),plus(high(y),[0,0,-0.1]),0.11,0.2);
      member(seams,plus(low(y),[bay,0,-0.18]),high(y),0.095);
    }

    const glazing = part(facade,"F-glass-"+n,"长边单元玻璃 · "+n,0x5b96a6,0.42);
    const mullion = part(facade,"F-post-"+n,"幕墙横梃与竖梃 · "+n,steel);
    const fins = part(facade,"F-screen-"+n,"檐下遮阳木肋 · "+n,0xce874d);
    for (const s of [-1,1]) {
      const y = s*24.2, lobby = s<0 && x>=-12 && x<12;
      box(glazing,x+3,y,0,bay,0.045,9.7);
      for (const z of [0.08,3.55,7.25,9.6]) box(mullion,x+3,y,z,bay,0.17,0.14);
      for (let k = 0; k < 4; k++) {
        box(mullion,x+k*1.5,y,0,0.085,0.21,9.73);
        if (!lobby) box(fins,x+0.75+k*1.5,y+s*0.24,0.24,0.15,0.43,9.42);
      }
      if (lobby) {
        for (const dx of [1.58,2.92,3.08,4.42]) box(mullion,x+dx,y-0.12,0,0.09,0.12,2.88);
        box(mullion,x+3,y-0.12,2.82,3,0.12,0.12);
      }
      member(mullion,[x,y,9.68],[next,y,10.06],0.55,0.36);
    }
  }

  for (const s of [-1,1]) {
    const facade = s < 0 ? "A05 · 西段幕墙" : "A06 · 东段幕墙";
    const screen = part(facade,"F-end-"+s,"山墙竖肋",bronze);
    const glass = part(facade,"F-window-"+s,"弧顶山墙玻璃",0x527988,0.45);
    const x = s*36.25;
    for (let y=-24; y<24; y+=1.5) {
      const a = crown(y)+0.54, b = crown(y+1.5)+0.54;
      panel(glass,[x,y,0],[x,y+1.5,0],[x,y+1.5,b],[x,y,a],[0.04,0,0]);
      box(screen,x+s*0.15,y,0,0.35,0.14,a);
      member(screen,[x,y,a],[x,y+1.5,b],0.45,0.22);
    }
    for (const z of [3.55,7.25]) box(screen,x,0,z,0.24,48,0.12);
    const stores = part("A10 · 附属用房","A-plant-"+s,s < 0 ? "西侧 · 更衣及器材" : "东侧 · 制冰机房",0xa15c42);
    const doors = part("A10 · 附属用房","A-door-"+s,"设备门与通风百叶",steel);
    for (const side of [-1,1]) {
      box(stores,s*34,side*10,0,3.2,11,4.2);
      for (const k of [-1,0,1]) box(doors,s*32.36,side*10+3.4*k,0,0.09,2.1,2.7);
      for (let i=0; i<6; i++) box(doors,s*32.34,side*10,3.1+i*0.13,0.13,10.2,0.07);
    }
    const duct = part("M01 · 风管与照明","M-air-"+s,"纵向送风干管",0x467b86);
    const lamps = part("M01 · 风管与照明","M-light-"+s,"灯桥与吊杆",0xf6d795);
    box(duct,0,s*16,6.3,66,0.85,0.68);
    for (let x=-30; x<=30; x+=6) {
      member(duct,[x,s*16,6.98],[x,s*16,9.72],0.08);
      box(lamps,x,s*10,8.5,0.29,10,0.15);
      for (const y of [6,14]) member(lamps,[x,s*y,8.65],[x,s*y,7.55+3.9*(1-(y/half)**2)],0.045);
    }
  }
  // Coordination exercise only. The proposed run deliberately crosses the lower
  // chord at grid 07. Lowering M03 by 600 mm clears the chord by about 139 mm.
  const trial = part("M02 · 待协调","M03","M03 · 送风样段 · 待协调");
  box(trial,0,18,8.8,6,0.8,0.6);

  // Six rows per bank. Nine seats plus a 1.5 m aisle in each structural bay.
  for (const s of [-1,1]) {
    const risers = part("A07 · 看台","A-risers-"+s,"看台踏步与纵向通道",0xa3aba9);
    const rails = part("A07 · 看台","A-rail-"+s,"栏杆及扶手",steel);
    for (let block=0; block<8; block++) {
      const x = (block-4)*bay;
      const seats = part("A07 · 看台","A-seats-"+s+"-"+block,
        (s<0 ? "南" : "北")+"看台 "+(block+1)+" 区 · 54 席",block%3===1 ? 0x43858e : 0x165064);
      for (let row=0; row<6; row++) {
        const y = s*(17.45+row*0.86), z = (row+1)*0.36;
        box(risers,x+2.25,y,0,4.5,0.86,z);
        for (const k of [0,1]) box(risers,x+5.25,y+s*(k-0.5)*0.43,0,1.5,0.43,z-(1-k)*0.18);
        for (let j=0; j<9; j++) {
          const seat = x+0.25+j*0.5;
          box(seats,seat,y,z+0.35,0.46,0.44,0.1);
          box(seats,seat,y+s*0.21,z+0.45,0.46,0.075,0.36);
        }
        box(rails,x+2.25,y,z+0.31,4.46,0.12,0.05);
        for (const dx of [0.45,2.25,4.05]) box(rails,x+dx,y,z,0.08,0.08,0.31);
      }
      member(rails,[x+5.25,s*17,1.03],[x+5.25,s*22.1,3.19],0.06);
      for (const dy of [0.3,2.5,4.7]) box(rails,x+5.25,s*(17+dy),0,0.065,0.065,1.06+dy*0.42);
    }
    for (let x=-24; x<=24; x+=2) box(rails,x,s*22.16,0,0.065,0.065,3.26);
    box(rails,0,s*22.16,3.23,48,0.08,0.08);
  }

  // The rink is a rounded 60 x 30 m footprint. The ice loop is also a selectable CAD curve.
  const sheet = part("A08 · 冰场","I-ice","冰面 · 60 × 30 m · R8.5");
  const red = part("A08 · 冰场","I-red","中线与争球点",0xe53025);
  const blue = part("A08 · 冰场","I-blue","蓝线与中圈",0x12679c);
  const boards = part("A09 · 场边与球门","I-boards","界墙",snow);
  const cap = part("A09 · 场边与球门","I-cap","防撞带与压顶",0xe1a139);
  const shield = part("A09 · 场边与球门","I-shield","防护玻璃",0x97c5d1,0.23);
  const goals = part("A09 · 场边与球门","I-goals","双端球门框");
  const outline: P[] = [];
  for (let i=0; i<4; i++) {
    const x = i===0 || i===3 ? 21.5 : -21.5, y = i<2 ? 6.5 : -6.5;
    for (let k=0; k<=12; k++) {
      const t = (i+k/12)*Math.PI/2;
      outline.push(snap([x+8.5*Math.cos(t),y+8.5*Math.sin(t),0]));
    }
  }
  guide("ice-outline","冰面定位线",outline,true);
  outline.forEach((a,i) => {
    const b = outline[(i+1)%outline.length];
    face(sheet,[0,0,0],a,b);
    const band = (m: Mesh, z: number, width: number, height: number) =>
      member(m,plus(a,[0,0,z]),plus(b,[0,0,z]),width,height);
    band(boards,0.55,0.16,1.1);
    band(cap,0.1,0.18,0.2);
    band(cap,1.1,0.2,0.07);
    band(shield,1.92,0.06,1.6);
  });
  box(red,0,0,0.005,0.3,29.8,0.009);
  loop(blue,circle(0,0,0.018,4.5),0.12,0.009);
  for (const s of [-1,1]) {
    box(blue,7.5*s,0,0.005,0.3,29.8,0.009);
    box(red,26*s,0,0.005,0.09,27.1,0.009);
    for (const side of [-1,1]) {
      loop(red,circle(20*s,7*side,0.012,4.5),0.1,0.01);
      box(red,20*s,7*side,0.005,0.56,0.56,0.01);
      box(red,6*s,7*side,0.005,0.52,0.52,0.01);
      box(goals,s*26,side*0.93,0,0.09,0.09,1.22);
      member(goals,[s*26,side*0.93,1.22],[s*27,side*0.93,0.05],0.075);
    }
    box(goals,s*26,0,1.18,0.09,1.94,0.09);
    box(goals,s*27,0,0.02,0.08,1.94,0.08);
  }

  // State names are short command arguments: RestoreLayerState Cutaway.
  function state(name: string, visible: string[]) {
    return { name, createdAt: Date.parse(date), layers: layers.map(layer => ({
      name: layer.name, visible: visible.includes(layer.name.slice(0,3)), locked: false,
      color: "#"+layer.color.map(c => c.toString(16).padStart(2,"0")).join(""),
    })) };
  }
  const views: [string, P, P][] = [
    ["01 · 南门鸟瞰", [54,-90,62], [0,-3,-2.5]],
    ["02 · 冰面望向木拱", [26,-5,1.65], [-4,0,5.6]],
    ["03 · 北看台视线", [-8,21,3.35], [1,-4,1.35]],
    ["04 · 南门改图", [7,-40,4.2], [3.6,-29.8,1.5]],
    ["05 · 东端山墙", [82,-49,21], [5,0,5]],
    ["06 · 07 轴风管碰撞", [4,10,7.6], [0,18,9.1]],
  ];
  return {
    app: "OpenRhino-RS", schemaVersion: 2, name, savedAt: date,
    layers, activeLayer: "A01 · 南门导向", meshes, curves, blocks, blockInstances,
    blueprint: { name, version: "1.0", description: "72 × 48 m · 12 跨 · 864 席 · 概念设计 · M03 为待协调样段", nodes: [], wires: [] },
    displayMode: "shaded",
    namedViews: views.map(([name,position,target], i) => ({
      id: "songhua-"+i, name, position, target, createdAt: Date.parse(date)+i,
    })),
    layerStates: [
      state("Full", layers.map(l => l.name.slice(0,3)).filter(code => code !== "G01" && code !== "M02")),
      state("Cutaway", ["A01","A02","A03","A05","S01","S03","A07","A08","A09","A10","L01"]),
      state("Frame", ["S01","S02","S03","M01"]),
      state("Bowl", ["A07","A08","A09","A10","L01"]),
      state("Entry", ["A01","A02","A05","A06","L01","G01"]),
      state("Grid", ["G01"]),
      state("Coord", ["S01","S02","S03","M01","M02"]),
    ],
    layoutSheet: { paperSize: "A1", project: name, date: date.slice(0,10), drawingNo: "A-101",
      scale: "1:200", details: [{ id:"plan", name:"场地总图", view:"top", scale:200 }] },
  };
}
