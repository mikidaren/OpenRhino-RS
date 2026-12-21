import {expect,it} from "vitest";
import {readKernelDocumentGraphV2 as read} from "./kernelDocumentGraphV2";
const graph=()=>{
 const m=[[1,0,0,.02],[0,1,0,-.5],[0,0,1,3],[0,0,0,1]];
 const o={layer:"layer",material:null,material_source:"layer"};
 return {status:"ready",unitSystem:2,metresPerUnit:.001,sourceOmissions:[],materials:[],
  layers:[{id:"layer",name:"Main",parent:null,material:null,color:[1,2,3,0],plot_color:[0,0,0,0],plot_weight_mm:0,visible:true,locked:false,expanded:true}],
  groups:[{id:"group",name:"Set",members:["inst"]}],
  definitions:[{id:"def",name:"Block",description:"",url:"",url_tag:"",units:2,metres_per_unit:.001,custom_unit_name:"",members:["obj"]}],
  objects:[{id:"obj",name:"Shape",owner:{kind:"definition",id:"def"},mode:"definition_member",entityId:"shape",...o}],
  instances:[{id:"inst",name:"First",owner:{kind:"model"},mode:"normal",definition:"def",native_transform:structuredClone(m),metre_transform:m,...o}],
  definitionViews:[{objectId:"obj",definitionId:"def",view:{entityId:"shape",display:{status:"ready",edges:[]}}}],
 };
};
const bad={status:"unavailable",code:"invalidDocumentGraphProjection"};
it("returns absent or a typed upstream refusal without inventing metadata",()=>{
 expect(read(undefined)).toBeUndefined();
 expect(read({status:"unavailable",code:"documentGraphDisplayBudget"})).toEqual({status:"unavailable",code:"documentGraphDisplayBudget"});
});
it("keeps reusable definition views separate and copies/freeze metadata in SI",()=>{
 const source=graph(), got=read(source);
 expect(got?.status).toBe("ready");
 if(got?.status!=="ready")return;
 expect(got.instances[0]?.metre_transform[0][3]).toBe(.02);
 expect(got.definitionViews[0]?.view).toBe(source.definitionViews[0]?.view);
 expect(got.objects[0]?.owner).toEqual({kind:"definition",id:"def"});
 source.instances[0]!.metre_transform[0]![3]=4;
 expect(got.instances[0]?.metre_transform[0][3]).toBe(.02);
 expect(Object.isFrozen(got.instances[0]!.metre_transform[0])).toBe(true);
});
it("refuses non-affine or nonfinite transforms",()=>{
 const a=graph(),b=graph();
 a.instances[0]!.metre_transform[3]![0]=2;
 b.instances[0]!.metre_transform[0]![3]=Infinity;
 expect(read(a)).toEqual(bad);expect(read(b)).toEqual(bad);
});
it("refuses missing targets, wrong view ownership, or hidden member masquerading as root",()=>{
 const a=graph(),b=graph(),c=graph();
 a.instances[0]!.layer="absent";b.definitionViews[0]!.view.entityId="forged";c.objects[0]!.mode="hidden";
 for(const g of [a,b,c])expect(read(g)).toEqual(bad);
});
it("refuses duplicates and recursive definition expansion",()=>{
 const g=graph();
 Object.assign(g.instances[0]!,{owner:{kind:"definition",id:"def"},mode:"definition_member"});
 g.definitions[0]!.members.push("inst");
 expect(read(g)).toEqual(bad);
 const a=graph();a.objects.push(a.objects[0]!);expect(read(a)).toEqual(bad);
});


it("reads native nested groups and rejects membership cycles",()=>{
 const valid=graph();
 valid.groups.push({id:"parent",name:"Parent",members:["group"]});
 const readback=read(valid);
 expect(readback?.status).toBe("ready");
 if(readback?.status==="ready")expect(readback.groups[1]?.members).toEqual(["group"]);
 const cycle=graph();
 cycle.groups[0]!.members.push("parent");
 cycle.groups.push({id:"parent",name:"Parent",members:["group"]});
 expect(read(cycle)).toEqual(bad);
});
