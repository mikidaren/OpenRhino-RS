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
