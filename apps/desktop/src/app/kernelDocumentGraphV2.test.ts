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

it("accepts every object in a full reviewed native DXF batch plus its layer",()=>{
 const g=graph();
 const objects=Array.from({length:4096},(_,i)=>({id:`cad-object-${i}`,name:`Line ${i}`,owner:{kind:"model"},mode:"normal",layer:"layer",material:null,material_source:"layer",entityId:`cad-entity-${i}`}));
 const got=read({...g,groups:[],definitions:[],instances:[],definitionViews:[],objects});
 expect(got?.status).toBe("ready");
 if(got?.status!=="ready")return;
 expect(got.objects.map(o=>o.entityId)).toEqual(objects.map(o=>o.entityId));
 expect(got.layers[0]?.name).toBe("Main");
});

it("keeps all native views of a definition with 300 distinct members",()=>{
 const g=graph();
 const objects=Array.from({length:300},(_,i)=>({...g.objects[0]!,id:`member-${i}`,entityId:`curve-${i}`}));
 const definitionViews=objects.map(({id,entityId})=>({objectId:id,definitionId:"def",view:{entityId,display:{status:"ready",positions:[[0,0,0],[1,0,0]]}}}));
 const got=read({...g,objects,definitionViews,definitions:[{...g.definitions[0]!,members:objects.map(o=>o.id)}]});
 expect(got?.status).toBe("ready");
 if(got?.status!=="ready")return;
 expect(got.definitionViews.map(v=>v.objectId)).toEqual(objects.map(o=>o.id));
 expect(got.instances[0]?.definition).toBe("def");
});


it.each([5000,10000])("decodes all %i grouped native occurrences without duplicating definition views",count=>{
 const g=graph();
 const instances=Array.from({length:count},(_,i)=>{
  const matrix=[[1,0,0,Math.floor(i/20)*6],[0,1,0,Math.floor(i/5)%4*6],[0,0,1,i%5*3.2],[0,0,0,1]];
  return {...g.instances[0]!,id:`component-${i}`,name:`Component ${i}`,native_transform:structuredClone(matrix),metre_transform:matrix};
 });
 const groups=Array.from({length:5},(_,floor)=>({id:`floor-${floor}`,name:`Floor ${floor}`,
  members:instances.filter((_,i)=>i%5===floor).map(i=>i.id)}));
 const got=read({...g,instances,groups});
 expect(got?.status).toBe("ready");
 if(got?.status!=="ready")return;
 expect(got.instances).toEqual(instances);
 expect(got.groups).toEqual(groups);
 expect(got.definitionViews).toHaveLength(1);
 expect(got.definitionViews[0]?.view).toBe(g.definitionViews[0]?.view);
 expect(Object.isFrozen(got.instances)).toBe(true);
});
