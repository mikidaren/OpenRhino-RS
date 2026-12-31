import {describe,expect,it} from "vitest";
import {viewportHudStats} from "./viewportHudStats";

const body=(bodyId:string,triangles=12,verts=8)=>({bodyId,indices:{length:triangles*3},positions:{length:verts}});
const mesh=(id:string,triangles=1,verts=3)=>({id,indices:{length:triangles*3},positions:{length:verts}});

describe("viewport HUD uses committed scene authority",()=>{
  it("counts four v2 bodies once each and suppresses the blank-workspace prompt",()=>{
    const exact={caches:["box","cylinder","sphere","cone"].map(id=>body(id)),unavailable:[]};
    expect(viewportHudStats([],[],undefined,exact)).toEqual({
      objectCount:4,triangleCount:48,vertexCount:32,showEmpty:false,
    });
  });
  it("continues to report ordinary meshes, curves and legacy exact residents",()=>{
    expect(viewportHudStats([mesh("mesh")],[{id:"curve"}],{
      caches:[{shellId:"legacy",...body("legacy")}],
    })).toEqual({objectCount:3,triangleCount:13,vertexCount:11,showEmpty:false});
  });
  it("does not multiply objects or render stats when different owners expose the same ID",()=>{
    const legacy={caches:[{shellId:"shared",...body("shared",100,100)}]};
    const exact={caches:[body("shared",12,8)],unavailable:[{entityId:"shared"},{entityId:"hidden-curve"}]};
    expect(viewportHudStats([mesh("shared",100,100),mesh("independent")],
      [{id:"hidden-curve"},{id:"free-curve"}],legacy,exact)).toEqual({
      objectCount:4,triangleCount:13,vertexCount:11,showEmpty:false,
    });
  });
  it("does not turn an unavailable committed entity into an empty document or phantom triangles",()=>{
    expect(viewportHudStats([],[],undefined,{caches:[],unavailable:[{entityId:"exact-curve"}]})).toEqual({
      objectCount:1,triangleCount:0,vertexCount:0,showEmpty:false,
    });
  });
  it("restores the empty state after a new empty read/Undo, except for a visible reference image",()=>{
    const cleared={caches:[],unavailable:[]};
    expect(viewportHudStats([],[],undefined,cleared,[{visible:false}])).toEqual({
      objectCount:0,triangleCount:0,vertexCount:0,showEmpty:true,
    });
    expect(viewportHudStats([],[],undefined,cleared,[{visible:true}])).toMatchObject({objectCount:0,showEmpty:false});
  });
});

it("counts a standalone exact line as one curve, zero triangles, and no start-modeling overlay",()=>{
  expect(viewportHudStats([],[],undefined,{caches:[],unavailable:[],
    curveCaches:[{entityId:"line",positions:{length:2}}]})).toEqual({
    objectCount:1,triangleCount:0,vertexCount:2,showEmpty:false,
  });
});

it("counts editable native roots once and measures placed nested definition leaves per occurrence",()=>{
  const model={kind:"model"},member={kind:"definition"};
  const graph={status:"ready" as const,
    objects:[{id:"direct-row",entityId:"loose",owner:model},{id:"a",entityId:"a-body",owner:member},{id:"b",entityId:"b-body",owner:member},{id:"unused",entityId:"unused-body",owner:member}],
    instances:[{id:"root-1",definition:"parent",owner:model},{id:"root-2",definition:"parent",owner:model},{id:"nested",definition:"child",owner:member}],
    definitions:[{id:"parent",members:["a","nested"]},{id:"child",members:["b"]},{id:"unplaced",members:["unused"]}],
    definitionViews:[{objectId:"a",cache:body("a-body",12,8)},{objectId:"b",cache:body("b-body",20,12)},{objectId:"unused",cache:body("unused-body",999,999)}]};
  expect(viewportHudStats([],[],undefined,{caches:[body("loose")],unavailable:[],documentGraph:graph})).toEqual({objectCount:3,triangleCount:76,vertexCount:48,showEmpty:false});
});

it("hides the empty prompt during detached preview without counting uncommitted geometry",()=>{
  const blank={caches:[],unavailable:[]};
  expect(viewportHudStats([],[],undefined,blank,undefined,true)).toEqual({objectCount:0,triangleCount:0,vertexCount:0,showEmpty:false});
  expect(viewportHudStats([],[],undefined,blank)).toEqual({objectCount:0,triangleCount:0,vertexCount:0,showEmpty:true});
});
it("keeps genuinely visible Blueprint guides clear of the empty prompt without adding CAD objects",()=>{
  const empty={caches:[],unavailable:[]}, id={id:"visual",node:"g",port:"display"};
  const p={x:0,y:0,z:0}, q={x:1,y:0,z:0};
  const visuals: import("../types/blueprintPreviewVisual").BlueprintPreviewVisual[]=[
    {...id,kind:"points",points:[p]},
    {...id,kind:"curve",origin:p,positions:[[0,0,0],[1,0,0]]},
    {...id,kind:"curves",curves:[{origin:p,positions:[[0,0,0],[1,0,0]]}]},
    {...id,kind:"vectors",arrows:[{base:p,vector:q}]},
    {...id,kind:"mesh",points:[p,q,{x:0,y:1,z:0}],triangles:[0,1,2],edges:[0,1]},
    {...id,kind:"topology",topologyKind:"edge",members:[{sourceNode:"s",sourcePort:"geometry",item:0,origin:p,items:[{topologyId:"e0",positions:[[0,0,0],[1,0,0]],indices:[]}]}]},
  ];
  for(const visual of visuals)expect(viewportHudStats([],[],undefined,empty,undefined,false,[visual]))
    .toEqual({objectCount:0,triangleCount:0,vertexCount:0,showEmpty:false});
  expect(viewportHudStats([],[],undefined,empty,undefined,false,[{...id,kind:"points",points:[]}]).showEmpty).toBe(true);
  expect(viewportHudStats([],[],undefined,empty,undefined,false,[]).showEmpty).toBe(true);
});
