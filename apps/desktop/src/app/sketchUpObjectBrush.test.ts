import {expect,it} from "vitest";
import {Object3D} from "three";
import {createPrimitiveMesh} from "../core/geometry/localOps";
import {defaultArchProps} from "../rhino/arch";
import {frontContextHit} from "../viewport/frontContextHit";
import {sampleTrayObjectBrush,sketchUpSwatchOpacity,stageTrayMaterial,stageTrayObjectBrush} from "./sketchUpMaterial";
import type {TrayMaterialScope} from "./sketchUpMaterial";

function documents(){
  const a={...createPrimitiveMesh("box",{width:3,depth:3,height:3}),id:"source",layer:"Default",
    color:[1,101,211] as [number,number,number],roughness:.69,metalness:.27,opacity:.63};
  const b={...createPrimitiveMesh("box",{width:5,depth:3,height:2}),id:"same-name-target",name:a.name,layer:"Default"};
  const arch={source:{...defaultArchProps(a),customMaterialName:"Sampled sheen",customRoughness:.31,customOpacity:.57}};
  const scope:TrayMaterialScope={scene:[a,b],arch,layers:[{name:"Default"}],blocked:new Set()};
  return {scope,a,b};
}

it("samples real object appearance and copies just the hit object including alpha",()=>{
  const {scope,a,b}=documents();
  const brush=sampleTrayObjectBrush(scope,a.id,false)!;
  expect(brush).toMatchObject({name:"Sampled sheen",color:"#0165d3",appearance:{roughness:.31,metalness:.27,opacity:.57}});
  expect(sketchUpSwatchOpacity(brush)).toBe(.57);
  const patch=stageTrayObjectBrush(scope,b.id,brush)!;
  expect(patch.sceneMeshes[0]).toBe(a);
  expect(patch.sceneMeshes[1]).toMatchObject({id:b.id,color:a.color,roughness:.31,metalness:.27,opacity:.57});
  expect(patch.sceneMeshes[1].indices).toBe(b.indices);
  expect(patch.sceneMeshes[1].positions).toBe(b.positions);
  expect(patch.archPropsMap[b.id]).toMatchObject({customColor:"#0165d3",customOpacity:.57});
  expect(patch.archPropsMap[a.id]).toBe(scope.arch[a.id]);
  expect(stageTrayMaterial(scope,[b.id],brush)?.sceneMeshes[1].opacity).toBe(.57);
  expect(stageTrayMaterial(scope,[b.id],brush)?.archPropsMap[b.id].customOpacity).toBe(.57);
});

it("changes name and color without replacing the source's authored or effective alpha",()=>{
  const {scope,a,b}=documents();
  const patch=stageTrayMaterial(scope,[a.id],{name:"Tinted sample",color:"#336699"})!;
  expect(patch.sceneMeshes[0].opacity).toBe(a.opacity);
  expect(patch.archPropsMap[a.id].customOpacity).toBe(.57);
  expect(patch.sceneMeshes[1]).toBe(b);
  const preview=sampleTrayObjectBrush({ ...scope,scene:patch.sceneMeshes,arch:patch.archPropsMap },a.id,false)!;
  expect(preview.color).toBe("#336699");
  expect(sketchUpSwatchOpacity(preview)).toBe(.57);
});

it("refuses missing, duplicate, locked or protected targets and invalid appearance",()=>{
  const {scope,a,b}=documents();
  const brush=sampleTrayObjectBrush(scope,a.id,false)!;
  expect(stageTrayObjectBrush(scope,"",brush)).toBeNull();
  expect(stageTrayObjectBrush({...scope,scene:[a,b,{...b}]},b.id,brush)).toBeNull();
  expect(stageTrayObjectBrush({...scope,blocked:new Set([b.id])},b.id,brush)).toBeNull();
  expect(stageTrayObjectBrush({...scope,layers:[{name:"Default",layerLocked:true}]},b.id,brush)).toBeNull();
  expect(stageTrayObjectBrush(scope,b.id,{...brush,appearance:{...brush.appearance!,opacity:NaN}})).toBeNull();
});

it("the appearance click never passes through a locked or coincident front object",()=>{
  const object=(meshId:string)=>Object.assign(new Object3D(),{userData:{meshId}});
  const a=object("front"),b=object("back");
  const hit=(object:Object3D,distance:number)=>({object,distance});
  const passes=(_:string,id:string)=>id!=="front";
  expect(frontContextHit([hit(a,1),hit(b,2)],[],passes,true)).toEqual({kind:"blocked"});
  expect(frontContextHit([hit(a,1),hit(b,1)],[],()=>true,true)).toEqual({kind:"blocked"});
  expect(frontContextHit([hit(a,1),hit(a,1)],[],()=>true,true)).toEqual({kind:"picked",type:"mesh",id:"front"});
});
