import { it, expect, vi } from "vitest";
import * as THREE from "three";
import { buildSceneMesh, buildSceneCurve, selectionUpdater } from "./materials";
import { SELECTION_YELLOW } from "./constants";
import { applySceneLodAndCulling, QUALITY_PRESETS } from "./graphicsQuality";
import type { DisplayMode, TriMeshData } from "../types/blueprint";
import { defaultArchProps } from "../rhino/arch";

const mesh: TriMeshData = {
  id:"one",name:"Panel",layer:"Default",color:[65,95,140],
  positions:[[0,0,0],[2,0,0],[0,2,0]], normals:[], indices:[0,1,2], edges:[],
};
function make(mode: DisplayMode, modified: Partial<TriMeshData> = {}, locked = false, dimmed = false) {
  const model = new THREE.Group();
  const item = {...mesh,...modified};
  const record = buildSceneMesh({model, mesh:item,meshIndex:0,displayMode:mode,isLocked:locked,
    isSelected:false,dimmed,archProps:defaultArchProps(item),
    displayOverrides:{showEdges:true,showIsocurves:false,edgeOpacity:0.4,arcticAmbientStrength:1,penPaperColor:"#fff",technicalBgColor:"#fff"}});
  const edge = model.children.find(x=>x instanceof THREE.LineSegments) as THREE.LineSegments;
  const edgeMat = edge.material as THREE.LineBasicMaterial;
  const mat = record.object.material as THREE.MeshStandardMaterial;
  return {record,edge,edgeMat,mat,model};
}

it("visits only the symmetric difference, including duplicate IDs and absent hidden parents",()=>{
  const a = vi.fn(), b = vi.fn(), c = vi.fn();
  const update = selectionUpdater([{id:"a",setSelected:a},{id:"a",setSelected:c},{id:"b",setSelected:b}]);
  update(["a","hidden"]);update(["a","a","b"]);update(["b"]);update(["b"]);update([]);
  for (const fn of [a,b,c]) expect(fn.mock.calls).toEqual([[true],[false]]);
});

it.each(["shaded","wireframe","xray","ghosted","rendered","arctic","technical","pen","artistic","monochrome","concept"] as DisplayMode[])(
  "restores %s without touching geometry, clips or vertex buffers", mode=>{
    const {record,edge,edgeMat,mat,model} = make(mode,{name:"Timber",layer:"Timber"});
    const update = selectionUpdater([record]);
    const clips=[new THREE.Plane()]; mat.clippingPlanes=clips;
    const base = [mat.color.getHex(),mat.emissiveIntensity,edgeMat.color.getHex(),edgeMat.opacity,edge.geometry.drawRange.count,mat.customProgramCacheKey()];
    const geo = record.object.geometry;
    const buf = geo.attributes.position;
    const dispose = vi.spyOn(geo,"dispose");
    for(let i=0;i<10;i++) {
      update(["one"]);
      expect(edgeMat.color.getHex()).toBe(SELECTION_YELLOW);
      expect(edge.geometry.drawRange.count).toBeGreaterThan(0);
      expect(mat.emissiveIntensity).toBeCloseTo(0.22);
      update([]);
      expect([mat.color.getHex(),mat.emissiveIntensity,edgeMat.color.getHex(),edgeMat.opacity,edge.geometry.drawRange.count,mat.customProgramCacheKey()]).toEqual(base);
    }
    expect(mat.clippingPlanes).toBe(clips);
    expect(record.object.geometry.attributes.position).toBe(buf);
    expect(dispose).not.toHaveBeenCalled();
    expect(model.children).toHaveLength(2);
  });

it("respects locks, group dimming and heatmap RGB",()=>{
  const lock = make("shaded",{},true);
  const original = lock.mat.color.clone();
  selectionUpdater([lock.record])(["one"]);
  expect(lock.mat.color.equals(original)).toBe(true);
  const dim = make("shaded",{},false,true);
  const update = selectionUpdater([dim.record]);
  for(const ids of [["one"],[]]){
    update(ids);expect(dim.edgeMat.opacity).toBe(0.22);expect(dim.mat.opacity).toBe(0.22);
  }
  const heat=make("shaded",{vertexColors:[[255,0,0],[0,255,0],[0,0,255]]});
  selectionUpdater([heat.record])(["one"]);
  expect(heat.mat.color.getHex()).toBe(0xffffff);expect(heat.mat.emissiveIntensity).toBe(0);
  expect(heat.edgeMat.color.getHex()).toBe(SELECTION_YELLOW);
});

it("toggles curve color, opacity and draw order in place",()=>{
  const model = new THREE.Group();
  const record=buildSceneCurve({model,curve:{kind:"Line",id:"c",points:[{x:0,y:0,z:0},{x:1,y:1,z:0}],closed:false},
    curveIndex:0,isSelectedCurve:false,isLockedCurve:false})!;
  const line=record.object as THREE.Line;
  const mat=line.material as THREE.LineBasicMaterial;
  const base=mat.color.getHex();
  const update=selectionUpdater([record]);
  update(["c"]);expect([mat.color.getHex(),mat.opacity,line.renderOrder]).toEqual([SELECTION_YELLOW,1,6]);
  update([]);expect([mat.color.getHex(),mat.opacity,line.renderOrder]).toEqual([base,0.95,1]);
});

it("reuses the mesh box for culling while matching Three's packed position sphere", () => {
  const scans = vi.spyOn(THREE.Box3.prototype, "setFromBufferAttribute");
  try {
    const {record} = make("shaded", { positions: [
      [3000000.11, -1, 3], [3000002.13, 2, 1], [3000001, 4, -2], [3000009, 9, 8],
    ] });
    const geo = record.object.geometry;
    expect(scans.mock.calls.filter(([attr]) => attr === geo.attributes.position)).toHaveLength(1);
    const sphere = geo.boundingSphere!.clone();
    geo.computeBoundingSphere();
    expect(sphere).toEqual(geo.boundingSphere);
  } finally {
    scans.mockRestore();
  }
});

it.each(["rendered", "arctic", "zebra"] as DisplayMode[])(
  "keeps %s selection-only edges out of the renderer until selected", mode => {
    const { edge, record, model } = make(mode);
    const camera = new THREE.PerspectiveCamera();
    camera.position.set(0, 0, 10);
    const lod = () => applySceneLodAndCulling(model, camera, 600, { ...QUALITY_PRESETS.high, lodEnabled: false });
    const buffer = edge.geometry;
    expect(edge.visible).toBe(false);
    for (const selected of [true, false, true]) {
      record.setSelected(selected);
      lod();
      expect(edge.visible).toBe(selected);
      expect(edge.geometry).toBe(buffer);
      expect(edge.geometry.drawRange.count).toBe(selected ? Infinity : 0);
    }
    const locked = make(mode, {}, true);
    locked.record.setSelected(true);
    expect(locked.edge.visible).toBe(false);
  },
);
