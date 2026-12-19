import {describe, expect, it} from "vitest";
import {exactPrimitiveV2Command,parseExactPrimitiveV2,type ExactPrimitiveFrameV2} from "./exactPrimitiveV2";

const world: ExactPrimitiveFrameV2 = {
  origin: {x:0,y:0,z:0},
  x_axis: {x:1,y:0,z:0},
  y_axis: {x:0,y:1,z:0},
  normal: {x:0,y:0,z:1},
};
const tilted: ExactPrimitiveFrameV2 = {
  origin: {x:10,y:20,z:30},
  x_axis: {x:0,y:1,z:0},
  y_axis: {x:0,y:0,z:1},
  normal: {x:1,y:0,z:0},
};

describe("default exact v2 primitive command intent",()=>{
  it("keeps bare commands interactive without inventing mesh dimensions",()=>{
    for(const name of ["Box","Cylinder","Sphere","Cone"])
      expect(parseExactPrimitiveV2(name," \t","m")).toEqual({kind:"pick",name});
    expect(parseExactPrimitiveV2("Torus","","m")).toEqual({kind:"unsupported"});
  });

  it("preserves the typed v1 Box center, correct on a tilted workplane",()=>{
    const result=parseExactPrimitiveV2("Box","depth=3m WIDTH=4000mm height=200", "cm");
    expect(result.kind).toBe("ready");
    if(result.kind!=="ready") throw new Error("valid typed Box refused");
    expect(exactPrimitiveV2Command(result.intent,"box-1",tilted)).toEqual({
      type:"box",id:"box-1",width:4,depth:3,height:2,
      placement:{...tilted,origin:{x:9,y:18,z:28.5}},
    });
  });

  it("accepts a document-unit height with explicit width and depth units",()=>{
    const parsed=parseExactPrimitiveV2("Box","Height=2000 Width=4m Depth=300cm","mm");
    expect(parsed.kind).toBe("ready");
    if(parsed.kind!=="ready")return;
    expect(exactPrimitiveV2Command(parsed.intent,"unit-box",world)).toMatchObject({
      type:"box",width:4,depth:3,height:2,
    });
  });

  it("maps the picked Box bottom center to the v2 corner, not a geometric center",()=>{
    expect(exactPrimitiveV2Command({kind:"Box",width:4,depth:3,height:2,anchor:"bottomCenter"},"picked-box",tilted)).toEqual({
      type:"box",id:"picked-box",width:4,depth:3,height:2,
      placement:{...tilted,origin:{x:10,y:18,z:28.5}},
    });
  });

  it("keeps exact sphere center and circular cylinder/cone base, with explicit units",()=>{
    const examples=[
      ["Sphere","radius=25cm","sphere",{radius:0.25}],
      ["Cylinder","Height=3 Radius=25cm","cylinder",{radius:0.25,height:0.003}],
      ["Cone","RADIUS=250 Height=3m","cone",{radius:0.25,height:3}],
    ] as const;
    for(const [name,args,type,fields] of examples){
      const parsed=parseExactPrimitiveV2(name,args,"mm");
      expect(parsed.kind, name+" "+args).toBe("ready");
      if(parsed.kind!=="ready") throw new Error(name+" refused");
      expect(exactPrimitiveV2Command(parsed.intent,"stable-id",tilted)).toEqual({type,id:"stable-id",placement:tilted,...fields});
    }
  });

  it("refuses partial, duplicate, foreign, extra and non-positive named arguments",()=>{
    const rejected=[
      ["Box","Width=1 Depth=2"],
      ["Box","Width=1 Depth=2 Height=3 width=4"],
      ["Box","Width=1 Depth=2 Height=3 Center=0,0,0"],
      ["Box","1 2 3"],
      ["Box","Width=4 Depth=3 Height=0"],
      ["Box","Width=4 Depth=3 Height=-2"],
      ["Box","Width=4 Depth=3 Height=Infinity"],
      ["Box","Width=4 Depth=3 Height=2 Base=0,0,0"],
      ["Cylinder","Radius=1 Height=-2"],
      ["Cylinder","Radius=1 Height=2 Axis=Z"],
      ["Cone","Radius=0 Height=2"],
      ["Sphere","Radius=1e309"],
      ["Sphere","Radius=1 Height=2"],
      ["Sphere","Radius=1m; Box Width=1"],
    ] as const;
    for(const [name,raw] of rejected)
      expect(parseExactPrimitiveV2(name,raw,"m"),name+" "+raw).toEqual({kind:"unsupported"});
  });

  it("will not submit invalid picked dimensions, degenerate frames, or invalid IDs",()=>{
    expect(exactPrimitiveV2Command({kind:"Sphere",radius:NaN},"sphere",world)).toBeNull();
    expect(exactPrimitiveV2Command({kind:"Cone",radius:1,height:0},"cone",world)).toBeNull();
    expect(exactPrimitiveV2Command({kind:"Sphere",radius:1},"  ",world)).toBeNull();
    expect(exactPrimitiveV2Command({kind:"Sphere",radius:1},"sphere\n",world)).toBeNull();
    expect(exactPrimitiveV2Command({kind:"Sphere",radius:1},"sphere",{...world,normal:{x:0,y:0,z:-1}})).toBeNull();
    expect(exactPrimitiveV2Command({kind:"Sphere",radius:1},"sphere",{...world,y_axis:{x:1,y:0,z:0}})).toBeNull();
    expect(exactPrimitiveV2Command({kind:"Sphere",radius:1},"sphere",{...world,origin:{x:Infinity,y:0,z:0}})).toBeNull();
  });
});
