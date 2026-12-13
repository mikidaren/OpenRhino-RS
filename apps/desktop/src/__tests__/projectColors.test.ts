import { expect, it } from "vitest";
import { makeBox } from "../core/geometry/meshBuilders";
import { deserializeOpenRhinoProject, serializeOpenRhinoProjectStrict } from "../core/projectIO";

const panel = {...makeBox(2,1,3,{x:0,y:0,z:0}), id:"panel", opacity:.81, roughness:.24, metalness:.21};
const colors = panel.positions.map((_,i):[number,number,number]=>[i%256,2.5,255]);
const legend = {title:"表面温度",unit:"℃",minValue:-30,maxValue:40,palette:"viridis"};
const roundtrip = (fields:object) => {
  const raw = serializeOpenRhinoProjectStrict({meshes:[{...panel,...fields}]});
  const read = deserializeOpenRhinoProject(raw);
  if (!read.ok) throw Error(read.error);
  return read.project.meshes[0];
};

it("preserves authored RGB independently of legends, viewport state, material and project ID reuse",()=>{
  const a = roundtrip({vertexColors:colors, analysisOverlays:{dir:true}});
  expect(a).toMatchObject({vertexColors:colors, opacity:.81, roughness:.24, metalness:.21});
  expect(a.heatmapMeta).toBeUndefined();
  expect(a).not.toHaveProperty("analysisOverlays");
  const b = roundtrip({});
  expect(b.vertexColors).toBeUndefined();
  expect(b.heatmapMeta).toBeUndefined();
});
it("keeps formal heatmaps, normalizes Rust aliases and excludes renderer caches",()=>{
  for (const fields of [
    {vertexColors:colors,heatmapMeta:{...legend,cache:42}},
    {vertex_colors:colors,heatmap_meta:{title:legend.title,unit:legend.unit,min_value:-30,max_value:40,palette:"viridis"}},
  ]) {
    const mesh = roundtrip(fields);
    expect(mesh.heatmapMeta).toEqual(legend);
    expect(mesh.vertexColors).toEqual(colors);
  }
});
it("never silently writes corrupted formal colors",()=>{
  for (const vertexColors of [colors.slice(1),colors.map(()=>[0,NaN,0]),colors.map(()=>[0,-1,256])])
    expect(()=>roundtrip({vertexColors})).toThrow(/vertexColors/);
  expect(()=>roundtrip({heatmapMeta:{...legend,minValue:Infinity}})).toThrow(/heatmapMeta/);
});

it("keeps block-definition colors, rejects a broken v2 table, and still reads legacy files",()=>{
  const raw = JSON.parse(serializeOpenRhinoProjectStrict({blocks:[{name:"B",basePoint:[0,0,0],curves:[],meshes:[{...panel,vertexColors:colors}]}]}));
  expect(raw.blocks[0].meshes[0].vertexColors).toEqual(colors);
  raw.blocks[0].meshes[0].vertexColors.pop();
  expect(deserializeOpenRhinoProject(JSON.stringify(raw)).ok).toBe(false);
  raw.schemaVersion = 1;
  expect(deserializeOpenRhinoProject(JSON.stringify(raw)).ok).toBe(true);
});
