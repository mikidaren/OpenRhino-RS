import * as THREE from "three";
import {describe,expect,it} from "vitest";
import {buildSceneCurve} from "./materials";
import {SelectedCadCurveBatch,isFixedCadTopCamera} from "./selectedCadCurveBatch";
import type {CurveDisplayInput} from "./curveDisplayPrefix";

function fixture(change?: (row:CurveDisplayInput,i:number)=>void) {
  const scene=new THREE.Scene(), model=new THREE.Group();
  scene.add(model);
  const camera=new THREE.OrthographicCamera(-20,20,20,-20,.01,500);
  camera.position.z=20;
  const inputs:CurveDisplayInput[]=Array.from({length:512},(_,i)=>{
    const x=i%32,y=Math.floor(i/32),arc=i%10===0;
    return {curve:{id:"L"+i,kind:arc?"Arc":"Line",closed:false,points:[
      {x,y,z:0},{x:x+.25,y,z:0},...(arc?[{x:x+.5,y:y+.125,z:0}]:[]),
    ]},curveIndex:i,isLockedCurve:false,standalone:true};
  });
  if(change) inputs.forEach(change);
  const records=inputs.map(row=>buildSceneCurve({...row,model,isSelectedCurve:true})!);
  model.updateMatrixWorld(true);
  const ids=records.map(r=>r.id);
  const owner=new SelectedCadCurveBatch();
  owner.replace({model,inputs,records});owner.applySelection(ids);
  return {model,scene,camera,records,ids,owner};
}

describe("selected CAD display-only substitution",()=>{
  it("submits visible tiles without changing original pointers, matrices or ray identities",()=>{
    const {scene,model,camera,records,ids,owner}=fixture();
    const originals=model.children.slice(), matrices=originals.map(o=>o.matrixWorld.clone());
    const originalsPosition=records.reduce((n,r)=>n+((r.object as THREE.Line).geometry.attributes.position.count-1)*2,0);
    const cast=()=>new THREE.Raycaster(new THREE.Vector3(1.1,0,10),new THREE.Vector3(0,0,-1),0,11);
    const r=cast();r.params.Line!.threshold=.005;
    const before=r.intersectObjects(originals)[0].object;
    let built:THREE.Group|undefined;
    expect(owner.render(scene,camera,ids,()=>{
      built=scene.children.find(o=>o.name==="selectedCadCurveDisplayProxy") as THREE.Group;
      expect(built.visible).toBe(true);
      expect(built.children.length).toBeLessThanOrEqual(144);
      expect(built.children.reduce((n,o)=>n+(o as THREE.LineSegments).geometry.attributes.position.count,0)).toBe(originalsPosition);
      expect(model.visible).toBe(false);
      expect(records.every((row,i)=>row.object===originals[i] && row.object.visible &&
        row.object.matrixWorld.equals(matrices[i]) && row.object.parent===model)).toBe(true);
    })).toBe(true);
    expect(model.visible).toBe(true);
    expect(built?.visible).toBe(false);
    expect(r.intersectObjects(records.map(r=>r.object))[0].object).toBe(before);
    owner.revoke();
    expect(built?.parent).toBe(null);
    expect(owner.render(scene,camera,ids,()=>expect(model.visible).toBe(true))).toBe(false);
  });

  it("does not trust count alone, pre-paint state, mixed/duplicated selection or a tilted Top pose",()=>{
    const {scene,model,camera,ids,owner}=fixture();
    const ordinary=()=>expect(model.visible).toBe(true);
    expect(owner.render(scene,camera,[...ids],ordinary)).toBe(false); // not applied
    const mixed=ids.slice(1);owner.applySelection(mixed);
    expect(owner.render(scene,camera,mixed,ordinary)).toBe(false);
    const duplicate=[ids[0],...ids.slice(0,-1)];owner.applySelection(duplicate);
    expect(owner.render(scene,camera,duplicate,ordinary)).toBe(false);
    const alien=["other",...ids.slice(1)];owner.applySelection(alien);
    expect(owner.render(scene,camera,alien,ordinary)).toBe(false);
    owner.applySelection(ids);
    camera.rotation.y=.002;
    expect(owner.render(scene,camera,ids,ordinary)).toBe(false);
    expect(isFixedCadTopCamera(new THREE.PerspectiveCamera())).toBe(false);
    camera.rotation.y=1e-6;
    expect(owner.render(scene,camera,ids,()=>{})).toBe(true);
    owner.revoke();
  });

  it.each([
    ["locked",(r:CurveDisplayInput)=>{r.isLockedCurve=true;}],
    ["baked",(r:CurveDisplayInput)=>{Object.assign(r.curve,{bakeSource:{}});}],
    ["non-planar",(r:CurveDisplayInput)=>{r.curve.points[1].z=.25;}],
    ["survey anchored",(r:CurveDisplayInput)=>{r.curve.points.forEach(p=>{p.x+=1e10;});}],
    ["wrong kind",(r:CurveDisplayInput)=>{r.curve.kind="Polyline";}],
  ])("refuses the entire scene when any original is %s",(label,change)=>{
    const {scene,model,camera,ids,owner}=fixture((r,i)=>{if(i===1)change(r);});
    expect(owner.render(scene,camera,ids,()=>expect(model.visible).toBe(true))).toBe(false);
    expect(scene.children.length).toBe(1);
  });

  it("fail closed if an original disappears, and restores the model even when render throws",()=>{
    const {scene,model,camera,records,ids,owner}=fixture();
    records[3].object.visible=false;
    expect(owner.render(scene,camera,ids,()=>{})).toBe(false);
    const f=fixture();
    expect(()=>f.owner.render(f.scene,f.camera,f.ids,()=>{throw Error("render failed");})).toThrow("render failed");
    expect(f.model.visible).toBe(true);
    expect(f.scene.children.find(o=>o.name==="selectedCadCurveDisplayProxy")?.visible).toBe(false);
    f.owner.revoke();
  });
});
