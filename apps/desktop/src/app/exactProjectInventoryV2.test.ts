import {describe,expect,it} from "vitest";
import {projectKernelReadReplyV2} from "./kernelReadProjectionV2";
import {exactProjectInventoryV2 as inventory} from "./exactProjectInventoryV2";

function receipt(views:unknown[],documentGraph?:unknown) {
  const lease={documentId:"isolated",revision:12};
  const v=projectKernelReadReplyV2({protocolVersion:2,ok:true,...lease,result:{
    op:"read",views,documentGraph,undoDepth:4,redoDepth:0}},lease);
  expect(v).toBeDefined();
  return v!;
}
describe("revision-bound native file inventory",()=>{
  it("does not turn a missing view or organization graph into zero objects",()=>{
    expect(inventory(undefined)).toBe("Native inventory unavailable.");
    expect(inventory(undefined,true)).toBe("无法核实原生对象数量。");
    const v=receipt([],{status:"unavailable",code:"unsupportedGraph"});
    expect(inventory(v)).toBe("native revision 12: root geometry: 0 bodies, 0 curves, 0 points; block and group counts unavailable.");
  });
  it("keeps an embedded point and nested instance out of root counts",()=>{
    const matrix=[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]];
    const common={name:"",layer:"layer",material:null,material_source:"layer"};
    const def={description:"",url:"",url_tag:"",units:4,metres_per_unit:1,custom_unit_name:""};
    const embedded=(id:string)=>({kind:"definition",id});
    const instance={...common,native_transform:matrix,metre_transform:matrix};
    const point={entityId:"point",display:{kind:"point",status:"ready",point:{x:0,y:0,z:0}}};
    const v=receipt([],{status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],materials:[],
      layers:[{id:"layer",name:"Level 1",parent:null,material:null,color:[1,2,3,0],plot_color:[0,0,0,0],
        plot_weight_mm:0,visible:true,locked:false,expanded:true}],
      definitions:[{...def,id:"a",name:"Outer",members:["child"]},{...def,id:"b",name:"Inner",members:["leaf"]}],
      groups:[{id:"set",name:"Floor",members:["outer"]}],
      instances:[{...instance,id:"outer",owner:{kind:"model"},mode:"normal",definition:"a"},
        {...instance,id:"child",owner:embedded("a"),mode:"definition_member",definition:"b"}],
      objects:[{...common,id:"leaf",owner:embedded("b"),mode:"definition_member",entityId:"point"}],
      definitionViews:[{objectId:"leaf",definitionId:"b",view:point}],
    });
    expect(inventory(v)).toBe("native revision 12: root geometry: 0 bodies, 0 curves, 0 points; 1 root instance, 1 group, 2 definition members (not counted as roots).");
  });
  it("labels an incomplete source graph as admitted native records, not full source coverage",()=>{
    const v=receipt([],{status:"ready",unitSystem:4,metresPerUnit:1,
      sourceOmissions:[{type_code:0x10000026,byte_length:12}],materials:[],layers:[],groups:[],definitions:[],objects:[],instances:[],definitionViews:[]});
    expect(inventory(v)).toContain("Counts cover native records only; source data was omitted.");
    expect(inventory(v,true)).toContain("仅计已入档的原生内容");
  });
  it("counts typed native roots even with no display buffer; not their triangles",()=>{
    const v=receipt([
      {entityId:"solid",display:{kind:"body",status:"unavailable",code:"noTessellation"}},
      {entityId:"curve",display:{kind:"curve",status:"unavailable",code:"noTessellation"}},
      {entityId:"point",display:{kind:"point",status:"ready",point:{x:1,y:2,z:3}}},
    ]);
    expect(inventory(v)).toContain("1 body, 1 curve, 1 point");
    expect(inventory(v,true)).toContain("1 个体、1 条曲线、1 个点");
  });
});
