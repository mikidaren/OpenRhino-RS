import { expect, it } from "vitest";
import { DoubleSide, MeshStandardMaterial } from "three";
import { defaultArchProps } from "../rhino/arch";
import type { EvaluationResult } from "../types/blueprint";
import { resolveBlueprintBake, withPreviewSource } from "../core/blueprint/bakeOwnership";
import { createPreviewOrbitPass } from "./previewOrbitPass";

// This tests the render policy and ownership, not any geometry evaluator.
const mesh = withPreviewSource({
  id:"orbit-preview",name:"preview",layer:"Default",color:[214,92,92],
  positions:[[0,0,0],[1,0,0],[0,1,0]],indices:[0,1,2],edges:[],normals:[[0,0,1],[0,0,1],[0,0,1]],
  opacity:0.84,roughness:0.55,metalness:0.05,
}, {nodeId:"A",portId:"geometry",itemIndex:0,automaticCoral:true});
const result:EvaluationResult = {meshes:[mesh],curves:[],timings:[],diagnostics:[],
  total_duration_ms:0,freecad_sync_requested:false};
function material() {
  return new MeshStandardMaterial({transparent:true,opacity:0.84,side:DoubleSide});
}
it("reduces only unselected preview passes; exit restores the original shader variant", () => {
  const pass = createPreviewOrbitPass(), m = material();
  pass.track(mesh,m,defaultArchProps(mesh));
  pass.update(true,[]);
  expect(m.forceSinglePass).toBe(true);
  const version = m.version;
  pass.update(true,[]);
  expect(m.version).toBe(version);
  pass.update(true,[mesh.id]);
  expect(m.forceSinglePass).toBe(false);
  pass.update(true,[]);
  pass.update(false,[]);
  expect(m.forceSinglePass).toBe(false);
  expect(m.version).toBe(version+3);
  expect(m.opacity).toBe(0.84);
  expect(m.side).toBe(DoubleSide);
});
it("does not opt in by id/color alone or carry the flag through bake", () => {
  const bake = resolveBlueprintBake({result,revision:1},result,{kind:"all",revision:1});
  if (!bake.ok) throw Error(bake.reason);
  for (const other of [bake.meshes[0],{...mesh,previewSource:undefined},{...mesh,opacity:0.5},
    {...mesh,roughness:0.9},{...mesh,color:[1,2,3] as [number,number,number]}]) {
    const m = material(), pass = createPreviewOrbitPass();
    pass.track(other,m);
    pass.update(true,[]);
    expect(m.forceSinglePass).toBe(false);
  }
});
it("leaves an overridden material and prior single-pass preference untouched", () => {
  const pass = createPreviewOrbitPass(), m = material(), prior = material();
  m.opacity = 0.4;
  prior.forceSinglePass = true;
  pass.track(mesh,m);
  pass.track(mesh,prior);
  pass.update(true,[]);
  expect(m.forceSinglePass).toBe(false);
  pass.update(false,[]);
  expect(prior.forceSinglePass).toBe(true);
});
it("rejects explicit overrides even when the value happens to equal the preview", () => {
  for (const props of [{customOpacity:0.84},{customMetalness:0.05},{customColor:"#d65c5c"},{materialId:"glass" as const}]) {
    const pass = createPreviewOrbitPass(), m = material();
    pass.track(mesh,m,{...defaultArchProps(mesh),...props});
    pass.update(true,[]);
    expect(m.forceSinglePass).toBe(false);
  }
});
