import {expect,it} from "vitest";
import * as THREE from "three";
import {makeBox} from "../core/geometry/meshBuilders";
import {DEFAULT_RHINO_OPTIONS,defaultArchProps} from "../rhino/arch";
import {ExactMeshPass} from "./exactMeshPass";
import {disposeObject} from "./constants";
import {buildSceneMesh,type MeshRecord} from "./materials";

function fixture() {
  const model=new THREE.Group();
  const cache=new ExactMeshPass();
  const rows=Array.from({length:64},(_,i):Parameters<typeof buildSceneMesh>[0]=>({
    standalone:true, model, meshIndex:i, mesh:{...makeBox(1,1,2,{x:i*3,y:0,z:1}),id:"m"+i},
    archProps:undefined, isLocked:false, isSelected:false, displayMode:"shaded",
    displayOverrides:DEFAULT_RHINO_OPTIONS.displayOverrides,
  }));
  function draw(hidden=-1) {
    const pass=cache.begin(model);
    const records=rows.filter(r=>r.meshIndex!==hidden).map(pass.build);
    pass.finish();
    model.updateMatrixWorld(true);
    return records;
  }
  return {rows,model,draw};
}
it("rebuilds only a changed target through eight preview/cancel cycles in a 64 body fixture",()=>{
  const {rows,model,draw}=fixture();
  const count={full:0,retained:0};
  const watch=(r:MeshRecord,mode:keyof typeof count)=>{
    for(const geometry of [r.object.geometry,r.displayEdge!.geometry])
      geometry.addEventListener("dispose",()=>count[mode]++);
  };
  const baseline=new THREE.Group();
  const source=rows[0].mesh;
  let records=draw();
  for(const r of records) watch(r,"retained");
  for(let frame=0;frame<16;frame++) {
    for(const row of rows) watch(buildSceneMesh({...row,model:baseline}),"full");
    disposeObject(baseline);
    baseline.clear();
    rows[0]={...rows[0],standalone:frame%2===1,mesh:frame%2 ? source : {...source}};
    const next=draw();
    expect(next.slice(1).every((r,i)=>r===records[i+1])).toBe(true);
    expect(next[0]).not.toBe(records[0]);
    watch(next[0],"retained");records=next;
  }
  console.log("surface + edge geometry disposals",count);
  expect(count).toEqual({full:2048,retained:32});
  disposeObject(model);
});
it("resets selection, retires hidden/locked/restyled rows and keeps the visible hit in front",()=>{
  const {rows,draw,model}=fixture();
  rows.length=2;
  rows[1].mesh={...makeBox(1,1,1,{x:0,y:0,z:3}),id:"front"};
  const hit=(r:MeshRecord[])=>new THREE.Raycaster(new THREE.Vector3(.1,.2,8),new THREE.Vector3(0,0,-1))
    .intersectObjects(r.map(row=>row.object),false)[0].object.userData.meshId;
  const a=draw();
  expect(hit(a)).toBe("front");
  const material=a[0].object.material as THREE.MeshStandardMaterial;
  const base=material.color.clone();
  a[0].setSelected(true);
  expect(material.color.equals(base)).toBe(false);
  const b=draw(1);
  expect(hit(b)).toBe("m0");
  expect(material.color.equals(base)).toBe(true);
  expect(a[1].object.parent).toBeNull();
  rows[0].isLocked=true;
  const c=draw();
  expect(c[1]).not.toBe(a[1]);
  expect(c[0]).not.toBe(a[0]);
  rows[1].displayMode="rendered";
  expect(draw()[1]).not.toBe(c[1]);
  disposeObject(model);
});

it("retains equivalent regenerated defaults but invalidates a changed PBR override",()=>{
  const {rows,draw,model}=fixture();
  rows.length=1;
  rows[0].archProps=defaultArchProps(rows[0].mesh);
  const [first]=draw();
  rows[0].archProps=defaultArchProps(rows[0].mesh);
  expect(draw()[0]).toBe(first);
  rows[0].archProps.customRoughness=.125;
  expect(draw()[0]).not.toBe(first);
  disposeObject(model);
});
