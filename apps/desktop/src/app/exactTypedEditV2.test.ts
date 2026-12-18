import {describe,expect,it} from "vitest";
import {exactTypedEditV2 as route} from "./exactTypedEditV2";
import type {ExactEditAuthorityV2,ExactEditSelectionV2} from "./exactEditV2";

const lease={documentId:"open-test",revision:4};
const target={kind:"body",bodyId:"oblique"} as const;
const selection:ExactEditSelectionV2={...lease,targets:[target]};
const authority:ExactEditAuthorityV2={...lease,entities:new Map([
  ["oblique",{kind:"body",faceIds:new Set(["left"])}],
  ["occupied",{kind:"curve"}],
])};
const v=(x:number,y:number,z:number)=>({x,y,z});
// Body axes are rotated 90° around Z, so the world X direction is local -Y.
const placement={origin:v(10,20,30),x_axis:v(0,1,0),y_axis:v(-1,0,0),normal:v(0,0,1)};
const frame={...lease,bodyId:"oblique",placement};
const run=(name:string,raw:string,options:Parameters<typeof route>[5]={frame,newBodyId:"copy-new"})=>
  route(name,raw,"mm",selection,authority,options);
const ready=(command:unknown)=>({kind:"ready",documentId:lease.documentId,expectedRevision:4,command});
describe("strict typed v2 transforms",()=>{
  it("maps Scale1D world axis and dimensional pivot to the owned local frame",()=>{
    expect(run("Scale1D","Factor=2 Center=9000mm, 22000, 33m Axis=-1,0,0")).toEqual(
      ready({type:"scale_1d",body:"oblique",axis:"y",factor:2,local_pivot:v(2,1,3)}));
  });
  it("maps Stock Scale2D world XY while preserving local axis ordering",()=>{
    expect(run("Scale2D","Center=9000,22000,33000 Factor=2")).toEqual(
      ready({type:"scale_2d",body:"oblique",local_pivot:v(2,1,3),axes:["x","y"],factors:[2,2]}));
  });
  it("maps explicit world nonuniform factors or uniform 3D Scale",()=>{
    expect(run("ScaleNU","Factors=2,3,4 Center=9m,22m,33m")).toEqual(
      ready({type:"scale_3d",body:"oblique",local_pivot:v(2,1,3),factors:v(3,2,4)}));
    expect(run("Scale","Factor=0.5 Center=9m,22m,33m")).toMatchObject({
      command:{type:"scale_3d",factors:v(.5,.5,.5)},
    });
  });
  it("uses an explicit Mirror world plane, not a bounding box inference",()=>{
    expect(run("Mirror","Point=9m,22m,33m Normal=0,-1,0 Copy=No")).toEqual(
      ready({type:"mirror",body:"oblique",local_axis:"x",local_plane_coordinate:2}));
    expect(run("Mirror","Point=9m,22m,33m Normal=1,1,0").kind).toBe("rejected");
  });
  it("keeps arbitrary explicit Rotate axis in world coordinates and converts degrees",()=>{
    expect(run("Rotate3D","Angle=-180 Center=9m,22m,33m Axis=1,2,-3",{})).toEqual(
      ready({type:"rotate",body:"oblique",world_pivot:v(9,22,33),world_axis:v(1,2,-3),radians:-Math.PI}));
    expect(run("Rotate","Angle=45 Center=0,0,0").kind).toBe("rejected");
  });
  it("supports only explicit zero-displacement Copy and refuses ID collisions and other routes",()=>{
    expect(run("Copy","Delta=0,0,0",{newBodyId:"copy-new"})).toEqual(
      ready({type:"copy",body:"oblique",new_body:"copy-new"}));
    expect(run("Copy","Delta=1000,0,0").kind).toBe("rejected");
    expect(run("Copy","Delta=0,0,0",{newBodyId:"occupied"}).kind).toBe("rejected");
    expect(run("Copy","",{newBodyId:"copy-new"}).kind).toBe("rejected");
    expect(run("Move","Delta=2,0,0")).toEqual({kind:"unhandled"});
    expect(run("PushPull","Distance=5")).toEqual({kind:"unhandled"});
  });
  it("refuses stale, multi-object, reflective/missing frames and world shear disguised as ScaleNU",()=>{
    const raw="Factors=2,3,4 Center=0,0,0",c=Math.SQRT1_2;
    const rotated={...placement,x_axis:v(c,c,0),y_axis:v(-c,c,0)};
    for (const bad of [
      undefined,
      {...frame,revision:3},{...frame,bodyId:"other"},
      {...frame,placement:{...placement,normal:v(0,0,-1)}},
      {...frame,placement:rotated},
    ]) expect(run("Scale3D",raw,{frame:bad}).kind).toBe("rejected");
    expect(run("Scale3D","Factors=2,2,4 Center=0,0,0",{frame:{...frame,placement:rotated}}).kind).toBe("ready");
    expect(route("Scale3D",raw,"m",{...selection,targets:[target,target]},authority,{frame}).kind).toBe("rejected");
  });
  it("rejects duplicate, incomplete, non-finite and unsupported options instead of silently coercing",()=>{
    for(const raw of ["Factor=2 Center=0,0,0 Factor=3","Factor=0 Center=0,0,0","Factor=2",
      "Factor=2 Center=0,0,0 Copy=Yes","junk Factor=2 Center=0,0,0","Factor=Infinity Center=0,0,0",
      "Factor=2 Center=0,0,NaN","Factor=2 scale=3 Center=0,0,0"])
      expect(run("Scale",raw).kind).toBe("rejected");
  });
});
