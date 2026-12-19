import {describe, expect, it, vi} from "vitest";
import type {ExactEditAuthorityV2, ExactEditSelectionV2} from "./exactEditV2";
import {prepareExactSplitV2} from "./exactSplitV2";

const bodyId="rust:box";
const origin={x:10,y:20,z:3};
const placement={origin,x_axis:{x:0,y:1,z:0},y_axis:{x:-1,y:0,z:0},normal:{x:0,y:0,z:1}};
const lease={documentId:"exact-doc",revision:4};
const faceIds=new Set(["face:existing"]);
const selection:ExactEditSelectionV2={...lease,targets:[{kind:"body",bodyId}]};
const authority:ExactEditAuthorityV2={...lease,entities:new Map([[bodyId,{kind:"body",faceIds}]])};
const frame={...lease,bodyId,placement};
const request="Point=10m, 22000, 3m Normal=0, -2, 0";
const ids=()=>vi.fn().mockReturnValueOnce("negative").mockReturnValueOnce("positive").mockReturnValueOnce("section");

describe("exact SplitPlane input and single Rust command",()=>{
  it("projects explicit world Point and Normal into the body frame and preserves the negative side",()=>{
    expect(prepareExactSplitV2(request,"mm",selection,authority,frame,ids())).toEqual({
      kind:"ready",documentId:lease.documentId,expectedRevision:4,command:{
        type:"split_plane",body:bodyId,negative_body:"negative",positive_body:"positive",section_face:"section",
        local_plane:{origin:{x:2,y:0,z:0},normal:{x:-1,y:0,z:0},x_axis:{x:0,y:-1,z:0},y_axis:{x:0,y:0,z:1}},
      },
    });
  });

  it("constructs a right-handed local plane for a non-axial normal",()=>{
    const r=prepareExactSplitV2("Normal=1,2,3 Point=10m,20m,3m","mm",selection,authority,frame,ids());
    expect(r.kind).toBe("ready");
    if(r.kind!=="ready")return;
    const {x_axis:x,y_axis:y,normal:n}=r.command.local_plane;
    expect(n.x).toBeCloseTo(2/Math.sqrt(14));
    expect(n.y).toBeCloseTo(-1/Math.sqrt(14));
    expect(n.z).toBeCloseTo(3/Math.sqrt(14));
    expect(x.y*y.z-x.z*y.y).toBeCloseTo(n.x);
    expect(x.z*y.x-x.x*y.z).toBeCloseTo(n.y);
    expect(x.x*y.y-x.y*y.x).toBeCloseTo(n.z);
  });

  it.each(["","Point=1,2,3 Normal=0,0,0","Point=1,2,3 Normal=0,0,2mm","Point=1,2,3 Normal=0,0,1 Copy=Yes",
    "Point=1,2,3 Point=4,5,6 Normal=0,0,1","Point=1e999,2,3 Normal=0,0,1","Point=(1,2,3) Normal=0,0,1",
  ])("refuses ambiguous or invalid input before minting: %s",raw=>{
    const mint=ids();
    expect(prepareExactSplitV2(raw,"m",selection,authority,frame,mint)).toMatchObject({kind:"rejected",reason:"invalidParameters"});
    expect(mint).not.toHaveBeenCalled();
  });

  it("requires a current whole body and its exact rigid frame",()=>{
    const mint=ids();
    expect(prepareExactSplitV2(request,"mm",{...selection,revision:3},authority,frame,mint)).toMatchObject({reason:"staleSelection"});
    expect(prepareExactSplitV2(request,"mm",{...selection,targets:[{kind:"face",bodyId,faceId:"face:existing"}]},authority,frame,mint)).toMatchObject({reason:"bodyRequired"});
    expect(prepareExactSplitV2(request,"mm",selection,authority,{...frame,bodyId:"other"},mint)).toMatchObject({reason:"missingBodyFrame"});
    expect(prepareExactSplitV2(request,"mm",selection,authority,{...frame,placement:{...placement,normal:{x:0,y:0,z:-1}}},mint)).toMatchObject({reason:"missingBodyFrame"});
    expect(mint).not.toHaveBeenCalled();
  });

  it("rejects colliding, reused, or nonportable IDs before dispatch",()=>{
    for(const bad of [bodyId,"face:existing","\u0000bad","negative","  "]){
      const mint=vi.fn().mockReturnValueOnce("negative").mockReturnValueOnce("positive").mockReturnValueOnce(bad);
      expect(prepareExactSplitV2(request,"mm",selection,authority,frame,mint)).toMatchObject({reason:"invalidOutputIds"});
    }
  });
});
