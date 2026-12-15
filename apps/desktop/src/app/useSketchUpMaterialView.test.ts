import { beforeEach, describe, expect, it, vi } from "vitest";
import { defaultArchProps } from "../rhino/arch";
import { createPrimitiveMesh } from "../core/geometry/localOps";
import { armLocalComponent, armLocalComponentCreation } from "./localComponentPlacement";
import type { TriMeshData } from "../types/blueprint";
import { sampleTrayObjectBrush, stageTrayMaterial, stageTrayObjectBrush, type TrayMaterialScope } from "./sketchUpMaterial";
import { NO_SKETCHUP_MATERIAL_IDS, useSketchUpMaterialView } from "./useSketchUpMaterialView";

// Exercise the production dependencies with React's Object.is rule, but
// without a DOM, renderer or any saved user project.
const hooks = vi.hoisted(() => {
  let cursor = 0;
  let values: { deps: readonly unknown[]; result: unknown }[] = [];
  return {
    reset() { cursor = 0; values = []; },
    nextRender() { cursor = 0; },
    memo<T>(fn: () => T, deps: readonly unknown[]): T {
      const i = cursor++, prior = values[i];
      if (prior?.deps.length === deps.length && deps.every((v,j)=>Object.is(v,prior.deps[j]))) return prior.result as T;
      const result = fn();
      values[i] = { deps:[...deps], result };
      return result;
    },
  };
});
vi.mock("react", () => ({ useMemo: hooks.memo }));

const mesh = (id:string):TriMeshData => ({
  id,name:id,layer:"A",color:[80,100,120],positions:[[0,0,0]],normals:[],indices:[],edges:[],
});

function scenario(rows:TriMeshData[] = [mesh("one"),mesh("two")]){
  const owners=new Set<string>();
  const input:Parameters<typeof useSketchUpMaterialView>[0] = {
    visible:false,ids:NO_SKETCHUP_MATERIAL_IDS,zh:false,ordinaryOwners:true,session:{},revision:0,
    scene:rows,arch:{},layers:[{name:"A",color:[100,110,120]}],hidden:[],locked:[],deleted:[],
    readScope:()=>{throw Error("test must install its live scope reader");},
  };
  const readScope=vi.fn(():TrayMaterialScope=>({
    scene:input.scene,arch:input.arch,
    layers:input.layers.map(({name,layerHidden,layerLocked})=>({name,layerHidden:!!layerHidden,layerLocked:!!layerLocked})),
    blocked:new Set([...input.hidden,...input.locked,...input.deleted,...owners]),
  }));
  input.readScope=readScope;
  const render=()=>{hooks.nextRender();return useSketchUpMaterialView(input);};
  return {input,owners,render,readScope};
}

describe("SketchUp material display derivation",()=>{
  beforeEach(()=>{hooks.reset();});

  it("never scans on empty or capability-filtered mixed selections",()=>{
    const {input,readScope,render}=scenario();
    const empty=render();
    input.visible=true;
    expect(render()).toBe(empty);
    input.ordinaryOwners=false;
    expect(render()).toBe(empty);
    expect(empty).toEqual({selectedMaterial:null,canApply:false});
    expect(readScope).not.toHaveBeenCalled();
  });

  it("never resolves closed/folded selections, scans once on first visibility and not on the next 48 hover renders",()=>{
    const rows=Array.from({length:8_000},(_,i)=>mesh(`mesh-${i}`));
    const {input,readScope,render}=scenario(rows);
    const visits=vi.spyOn(rows,"filter");
    const selected=rows[rows.length-1];
    for(let i=0;i<48;i++){
      input.ids=[rows[i].id];
      expect(render().canApply).toBe(false);
    }
    input.ids=[selected.id];
    input.arch={[selected.id]:{...defaultArchProps(selected),customOpacity:.36,customMetalness:.62,customRoughness:.19}};
    expect(render().canApply).toBe(false);
    expect(readScope).not.toHaveBeenCalled();
    expect(visits).not.toHaveBeenCalled();
    input.visible=true;
    const view=render();
    expect(view.selectedMaterial).toMatchObject({meshId:selected.id,appearance:{opacity:.36,metalness:.62,roughness:.19}});
    for(let i=0;i<48;i++)expect(render()).toBe(view);
    expect(readScope).toHaveBeenCalledTimes(1);
    // The PBR preview of one already authorized row never repeats the full scan.
    expect(visits).toHaveBeenCalledTimes(1);
  });

  it("reopens against the current document, selection and masks without computing when hidden",()=>{
    const {input,readScope,render}=scenario();
    input.ids=["one"]; input.visible=true;
    expect(render().selectedMaterial?.meshId).toBe("one");
    input.visible=false;
    expect(render().selectedMaterial).toBe(null);
    input.scene=[mesh("one"),mesh("two")];
    input.ids=["two"];
    input.locked=["two"];
    input.session={};
    input.revision++;
    expect(render().canApply).toBe(false);
    expect(readScope).toHaveBeenCalledTimes(1);
    input.visible=true;
    expect(render().canApply).toBe(false);
    expect(readScope).toHaveBeenCalledTimes(2);
    input.visible=false;
    input.locked=[];
    expect(render().canApply).toBe(false);
    expect(readScope).toHaveBeenCalledTimes(2);
    input.visible=true;
    expect(render().selectedMaterial?.meshId).toBe("two");
    expect(readScope).toHaveBeenCalledTimes(3);
  });

  it("does not re-resolve a large all-selection on an unrelated update",()=>{
    const rows=Array.from({length:1_100},(_,i)=>mesh(`mesh-${i}`));
    const {input,render,readScope}=scenario(rows);
    input.ids=rows.map(o=>o.id);
    input.visible=true;
    const expected=render();
    expect(expected).toEqual({selectedMaterial:null,canApply:true});
    for(let i=0;i<12;i++)expect(render()).toBe(expected);
    expect(readScope).toHaveBeenCalledTimes(1);
  });

  it("rechecks hidden, locked, deleted and layer masks without requiring a geometry change",()=>{
    const {input,render}=scenario();
    input.visible=true; input.ids=["one"];
    expect(render().canApply).toBe(true);
    input.hidden=["one"]; expect(render().canApply).toBe(false);
    input.hidden=[]; input.locked=["one"]; expect(render().canApply).toBe(false);
    input.locked=[]; input.deleted=["one"]; expect(render().canApply).toBe(false);
    input.deleted=[]; input.layers=[{name:"A",color:[100,110,120],layerHidden:{meshIds:["one"],curveIds:[]}}]; expect(render().canApply).toBe(false);
    input.layers=[{name:"A",color:[100,110,120],layerLocked:{meshIds:["one"],curveIds:[]}}]; expect(render().canApply).toBe(false);
    input.layers=[{name:"A",color:[100,110,120]}]; expect(render().canApply).toBe(true);
  });

  it("re-resolves selected objects, material props and document identity",()=>{
    const rows=[mesh("one"),mesh("two")];
    const {input,render}=scenario(rows);
    input.visible=true; input.ids=["one"];
    expect(render().selectedMaterial?.meshId).toBe("one");
    input.ids=["two"];
    expect(render().selectedMaterial?.meshId).toBe("two");
    input.arch={two:{...defaultArchProps(rows[1]),customMaterialName:"Copper",customColor:"#ab8341"}};
    expect(render().selectedMaterial).toMatchObject({meshId:"two",name:"Copper",color:"#ab8341"});
    // Even if another document reuses the same ID/array, a prior display
    // result cannot survive a new session or a committed revision.
    rows[1].opacity=.45;
    input.session={};
    expect(render().selectedMaterial?.appearance?.opacity).toBe(.45);
    rows[1].opacity=.25;
    input.revision++;
    expect(render().selectedMaterial?.appearance?.opacity).toBe(.25);
  });

  it("does not reuse display when live complex ownership changes in place",()=>{
    const {input,owners,render,readScope}=scenario();
    input.ids=["one"]; input.visible=true;
    expect(render().canApply).toBe(true);
    input.ordinaryOwners=false;
    owners.add("two");
    expect(render().canApply).toBe(true);
    owners.delete("two"); owners.add("one"); // same Set identity and size
    expect(render().canApply).toBe(false);
    expect(readScope).toHaveBeenCalledTimes(3);
    input.visible=false;
    expect(render().canApply).toBe(false);
    expect(readScope).toHaveBeenCalledTimes(3);
  });

  it("creating a real in-place component revokes the same cached ID while closed and fails all live material routes",()=>{
    const original={...createPrimitiveMesh("box",{Width:2,Depth:3,Height:4,Center:[0,0,2]}),
      id:"component-source",layer:"A",color:[46,92,124] as [number,number,number],opacity:.43};
    const {input,owners,render,readScope}=scenario([original]);
    input.visible=true;
    input.ids=[original.id];
    const shown=render();
    expect(shown.selectedMaterial).toMatchObject({meshId:original.id,color:"#2e5c7c",appearance:{opacity:.43}});

    input.visible=false;
    const start={session:input.session,revision:input.revision,layer:"A",writable:true,
      definitions:[],meshes:input.scene,meshIds:input.ids,mixed:false,writableLayers:new Set(["A"]),blocked:new Set<string>()};
    const creation=armLocalComponentCreation(start);
    const draft=creation?.create(start,new Set([original.id]),()=>"component-owner");
    if(!draft?.ok)throw Error("Expected exact component ownership of the same mesh");
    expect(draft.owner.objectIds).toEqual(input.ids);
    draft.owner.objectIds.forEach(id=>owners.add(id));
    input.ordinaryOwners=false;
    input.revision++;
    expect(render().canApply).toBe(false);
    expect(readScope).toHaveBeenCalledTimes(1);
    // The old preview could still be in a click closure. Authorization is
    // recalculated from the new owner even before rendering again.
    const live=readScope();
    expect(stageTrayMaterial(live,input.ids,{name:"Invalid overwrite",color:"#884400"})).toBeNull();
    expect(stageTrayObjectBrush(live,original.id,shown.selectedMaterial!)).toBeNull();
    expect(sampleTrayObjectBrush(live,original.id,false)).toBeNull();
    input.visible=true;
    expect(render()).toEqual({selectedMaterial:null,canApply:false});
    expect(original.color).toEqual([46,92,124]);
    // Mirror removal of the sole component owner by Undo while preserving
    // the original mesh and exact same ID/selection.
    owners.clear();
    input.ordinaryOwners=true;
    input.revision++;
    expect(render().selectedMaterial).toMatchObject({meshId:original.id,color:"#2e5c7c"});
  });

  it("an armed real component placement reads no material selection and only standalone objects authorize after placing",()=>{
    const original={...createPrimitiveMesh("box",{Width:2,Depth:3,Height:4,Center:[0,0,2]}),
      id:"definition-source",layer:"A"};
    const independent={...mesh("independent"),color:[81,162,63] as [number,number,number],opacity:.51};
    const {input,owners,render,readScope}=scenario([independent]);
    input.visible=true;
    input.ids=[independent.id];
    const material=render().selectedMaterial!;
    expect(material).toMatchObject({meshId:independent.id,color:"#51a23f",appearance:{opacity:.51}});
    const definition={name:"Local Part",basePoint:[0,0,0] as [number,number,number],meshes:[original],curves:[]};
    const start={session:input.session,revision:input.revision,layer:"A",writable:true,definitions:[definition]};
    const placement=armLocalComponent(start,definition);
    expect(placement?.matches(start)).toBe(true);
    // App resolves no eligible material IDs while ComponentInsert owns the
    // interactive session, even with the Materials panel still expanded.
    input.ids=NO_SKETCHUP_MATERIAL_IDS;
    expect(render().canApply).toBe(false);
    expect(readScope).toHaveBeenCalledTimes(1);

    const draft=placement?.place(start,[8,7,6],new Set([independent.id]),kind=>`placed-${kind}`);
    if(!draft?.ok)throw Error("Expected a local component placement");
    input.revision++;
    input.scene=[independent,...draft.meshes];
    input.ids=draft.owner.objectIds;
    draft.owner.objectIds.forEach(id=>owners.add(id));
    input.ordinaryOwners=false;
    expect(render()).toEqual({selectedMaterial:null,canApply:false});
    const pickedMember=input.ids[0]!;
    const live=readScope();
    expect(stageTrayObjectBrush(live,pickedMember,material)).toBeNull();
    expect(sampleTrayObjectBrush(live,pickedMember,false)).toBeNull();
    input.ids=[independent.id,pickedMember];
    expect(render().canApply).toBe(false);
    input.ids=[independent.id];
    expect(render().selectedMaterial).toMatchObject({meshId:independent.id,color:"#51a23f",appearance:{opacity:.51}});
  });

  it("keeps duplicate IDs fail-closed and never feeds a cached display into write authorization",()=>{
    const a=mesh("one"), {input,render,readScope}=scenario([a,mesh("one")]);
    input.visible=true; input.ids=["one"];
    expect(render().canApply).toBe(false);
    input.scene=[a]; input.ids=["one","one"];
    expect(render().canApply).toBe(false);
    input.ids=["one"];
    const shown=render();
    expect(shown.canApply).toBe(true);
    input.locked=["one"];
    // The armed UI may not have rendered again yet. The live write still refuses.
    expect(stageTrayMaterial(readScope(), input.ids,{name:"Warm",color:"#aa9988"})).toBe(null);
    expect(a.color).toEqual([80,100,120]);
  });
});
