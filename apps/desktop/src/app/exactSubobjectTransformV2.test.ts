import {describe,it,expect} from "vitest";
import {exactSubobjectTransformCommandV2,resolveExactSubobjectSelectionV2,type ExactSubobjectSelectionV2} from "./exactTransformGestureV2";
import {batchTransform} from "./exactGumballInteractionV2";

const baseSub:ExactSubobjectSelectionV2={
  pick:{kind:"face",bodyId:"box1",id:"face_top",hitPoint:[0,0,2]} as unknown as ExactSubobjectSelectionV2["pick"],
  center:[0,0,2],
  target:{kind:"face",body:"box1",face:"face_top"},
  layer:"layer-1",
  objectId:"obj-1",
};

describe("exactSubobjectTransformV2",()=>{
  it("builds extract_subobject for in-place and displaced Copy",()=>{
    const zero=exactSubobjectTransformCommandV2(baseSub,{kind:"move",world_displacement:{x:0,y:0,z:0}},true)!;
    expect(zero.type).toBe("extract_subobject");
    if(zero.type==="extract_subobject"){
      expect(zero.source).toEqual({kind:"face",body:"box1",face:"face_top"});
      expect(zero.world_displacement).toEqual({x:0,y:0,z:0});
      expect(zero.layer).toBe("layer-1");
      expect(zero.object_id).toBe("obj-1");
    }
    const moved=exactSubobjectTransformCommandV2(baseSub,{kind:"move",world_displacement:{x:3,y:0,z:1}},true)!;
    expect(moved.type).toBe("extract_subobject");
    if(moved.type==="extract_subobject"){
      expect(moved.world_displacement).toEqual({x:3,y:0,z:1});
    }
  });

  it("builds transform_subobject for Move, Rotate, Scale, and Scale1D",()=>{
    const mv=exactSubobjectTransformCommandV2(baseSub,{kind:"move",world_displacement:{x:1,y:2,z:3}},false)!;
    expect(mv).toEqual({type:"transform_subobject",target:baseSub.target,transform:{kind:"move",world_displacement:{x:1,y:2,z:3}}});

    const rot=exactSubobjectTransformCommandV2(baseSub,{kind:"rotate_angle",world_pivot:{x:0,y:0,z:2},world_axis:{x:0,y:0,z:1},radians:Math.PI/4},false)!;
    expect(rot.type).toBe("transform_subobject");

    const sc=exactSubobjectTransformCommandV2(baseSub,{kind:"scale",world_pivot:{x:0,y:0,z:2},factors:{x:2,y:2,z:2}},false)!;
    expect(sc.type).toBe("transform_subobject");

    const sc1=exactSubobjectTransformCommandV2(baseSub,{kind:"scale_axis",world_pivot:{x:0,y:0,z:2},world_axis:{x:1,y:0,z:0},factor:1.5},false)!;
    expect(sc1.type).toBe("transform_subobject");
  });

  it("resolves exact subobject selection only when intent is subObject and owned",()=>{
    const pick={kind:"edge" as const,bodyId:"b1",id:"e1",documentId:"doc-1",revision:2};
    const view={
      documentId:"doc-1",
      revision:2,
      caches:[{
        bodyId:"b1",
        placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
        positions:[[0,0,0],[2,0,0],[0,1,0]],
        normals:[[0,0,1],[0,0,1],[0,0,1]],
        indices:[0,1,2],
        edges:[[0,0,0],[2,0,0]],
        triangleFaceIds:["f1"],
        edgeSegmentIds:["e1"],
      }],
      documentGraph:{
        status:"ready",
        objects:[{entityId:"b1",layer:"lay0"}],
        layers:[{id:"lay0",visible:true,locked:false}],
      },
    };
    const binding={
      view,
      ownsBody:()=>false,owns:(p:unknown)=>p===pick,
      faceEditSelection:()=>undefined,
    } as unknown as Parameters<typeof resolveExactSubobjectSelectionV2>[1];
    const resolved=resolveExactSubobjectSelectionV2({view,body:{intent:"subObject",pick}} as unknown as Parameters<typeof resolveExactSubobjectSelectionV2>[0],binding);
    expect(resolved?.target).toEqual({kind:"edge",body:"b1",edge:"e1"});
    expect(resolved?.center).toEqual([1,0,0]);
    expect(resolved?.layer).toBe("lay0");

    const whole=resolveExactSubobjectSelectionV2({view,body:{intent:"body",pick}} as unknown as Parameters<typeof resolveExactSubobjectSelectionV2>[0],binding);
    expect(whole).toBeUndefined();
  });

  it("reuses batchTransform for Gumball sub-object translate, rotate, and scale deltas",()=>{
    expect(batchTransform({mode:"translate",pivot:[0,0,0],translate:[2,0,0],rotateDeg:[0,0,0],scale:[1,1,1],copy:false})).toEqual({
      kind:"move",world_displacement:{x:2,y:0,z:0},
    });
    expect(batchTransform({mode:"scale",pivot:[0,0,0],translate:[0,0,0],rotateDeg:[0,0,0],scale:[2,1,1],copy:false})).toEqual({
      kind:"scale",world_pivot:{x:0,y:0,z:0},factors:{x:2,y:1,z:1},
    });
  });
});
