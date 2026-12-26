import {describe,expect,it} from "vitest";
import {startPlane3PointV2,startPlaneV2,startPlaneVerticalV2,startSrfPtV2} from "./planeExactPointCommandsV2";
import type {CPlaneState} from "../viewport/cplane";

const xy={origin:[0,0,0],xAxis:[1,0,0],yAxis:[0,1,0]} as CPlaneState;
const ctx={id:"sheet",plane:xy,units:"m"} as const;
function draft(result:unknown) {
  if (!result || typeof result!=="object" || !("step" in result)) throw new Error("Expected a point stage");
  return result as NonNullable<ReturnType<typeof startPlane3PointV2>>;
}
function profile(value:unknown) {
  if(!value||typeof value!=="object"||!("command" in value)) throw new Error("Expected native command");
  return (value.command as {type:string;profile:unknown});
}
describe("native exact Rhino rectangle planes",()=>{
  it("uses two adjacent corner picks then the actual off-base opposite-side direction",()=>{
    const first=draft(startPlane3PointV2("",ctx));
    expect(first.step({kind:"finish"})).toHaveProperty("error");
    const second=draft(first.step({kind:"point",point:[10,4,1]}));
    const third=draft(second.step({kind:"point",point:[13,4,1]}));
    expect(third.points).toEqual([[10,4,1],[13,4,1]]);
    expect(third.preview([20,6,2])?.guideLines).toEqual([
      {from:[10,4,1],to:[13,4,1]},{from:[13,4,1],to:[13,6,2]},
      {from:[13,6,2],to:[10,6,2]},{from:[10,6,2],to:[10,4,1]},
    ]);
    expect(third.step({kind:"point",point:[12,4,1]})).toHaveProperty("error");
    const cmd=profile(third.step({kind:"point",point:[20,6,2]}));
    expect(cmd.type).toBe("planar_srf_profile");
    expect(cmd.profile).toMatchObject({bodyId:"sheet",frame:{origin:[10,4,1],xAxis:[1,0,0]},outer:[
      {type:"line",start:[0,0],end:[3,0]},{type:"line",start:[3,0],end:[3,Math.sqrt(5)]},
      {type:"line",start:[3,Math.sqrt(5)],end:[0,Math.sqrt(5)]},{type:"line",start:[0,Math.sqrt(5)],end:[0,0]},
    ],holes:[]});
  });

  it("uses the captured construction-plane normal for vertical world points and signed numeric height",()=>{
    const plane={origin:[1,2,3],xAxis:[1,0,0],yAxis:[0,0,1]} as CPlaneState;
    const first=draft(startPlaneVerticalV2("",{...ctx,plane,units:"mm"}));
    const second=draft(first.step({kind:"text",text:"w1m,2m,3m"}));
    expect(second.step({kind:"point",point:[1,3,3]})).toHaveProperty("error");
    const third=draft(second.step({kind:"text",text:"r2m,0"}));
    expect(third.points).toEqual([[1,2,3],[3,2,3]]);
    expect(third.pickConstraint).toEqual({kind:"surface-distance",basePoint:[1,2,3],axis:[0,-1,0]});
    expect(profile(third.step({kind:"text",text:"-250mm"})).profile).toMatchObject({
      frame:{origin:[1,2,3],xAxis:[1,0,0],yAxis:[0,1,0],normal:[0,0,1]},
      outer:[{end:[2,0]},{end:[2,.25]},{end:[0,.25]},{end:[0,0]}],
    });
  });

  it("needs a genuine cursor side before a bare 3Point height and refuses forged options",()=>{
    expect(startPlane3PointV2("Width=2",ctx)).toBeUndefined();
    const first=draft(startPlane3PointV2("",ctx));
    const second=draft(first.step({kind:"text",text:"0,0,0"}));
    const third=draft(second.step({kind:"text",text:"2m",cursor:[3,0,0]}));
    expect(third.step({kind:"text",text:"1m"})).toHaveProperty("error");
    expect(profile(third.step({kind:"text",text:"1m",cursor:[0,0,3]})).profile).toMatchObject({
      frame:{xAxis:[1,0,0],yAxis:[0,0,1],normal:[0,-1,0]},
    });
  });
});

describe("native exact Rhino corner planes",()=>{
  it("emits a CCW profile and a right-handed frame from two opposite corners",()=>{
    const first=draft(startPlaneV2("",ctx));
    expect(first.prompt).toBe("First corner of plane:");
    expect(first.options).toEqual({Mode:"Corner"});
    expect(first.pickConstraint).toEqual({kind:"cplane"});
    expect(first.preview([1,1,0])).toBeNull();
    expect(first.step({kind:"finish"})).toHaveProperty("error");
    const second=draft(first.step({kind:"point",point:[1,2,0]}));
    expect(second.prompt).toBe("Other corner of plane:");
    expect(second.preview([3,5,0])).toMatchObject({
      guideLines:[
        {from:[1,2,0],to:[3,2,0]},{from:[3,2,0],to:[3,5,0]},
        {from:[3,5,0],to:[1,5,0]},{from:[1,5,0],to:[1,2,0]},
      ],
      dimensionLabel:"2 m x 3 m",
    });
    const cmd=profile(second.step({kind:"point",point:[3,5,0]}));
    expect(cmd.type).toBe("planar_srf_profile");
    expect(cmd.profile).toMatchObject({
      bodyId:"sheet",
      frame:{origin:[1,2,0],xAxis:[1,0,0],yAxis:[0,1,0],normal:[0,0,1]},
      outer:[
        {type:"line",start:[0,0],end:[2,0]},{type:"line",start:[2,0],end:[2,3]},
        {type:"line",start:[2,3],end:[0,3]},{type:"line",start:[0,3],end:[0,0]},
      ],
      holes:[],
    });
  });

  it("moves the frame origin to the min-UV corner for a negative pick",()=>{
    const first=draft(startPlaneV2("",ctx));
    const second=draft(first.step({kind:"point",point:[5,5,0]}));
    const cmd=profile(second.step({kind:"point",point:[2,3,0]}));
    expect(cmd.profile).toMatchObject({
      frame:{origin:[2,3,0],xAxis:[1,0,0],yAxis:[0,1,0],normal:[0,0,1]},
      outer:[
        {start:[0,0],end:[3,0]},{start:[3,0],end:[3,2]},
        {start:[3,2],end:[0,2]},{start:[0,2],end:[0,0]},
      ],
    });
  });

  it("resolves w/r coordinates and a 2-value length pair on a tilted CPlane",()=>{
    const plane={origin:[1,2,3],xAxis:[0,1,0],yAxis:[0,0,1]} as CPlaneState;
    const tilted={...ctx,plane};
    const first=draft(startPlaneV2("",tilted));
    const second=draft(first.step({kind:"text",text:"w1m,2m,3m"}));
    expect(second.points).toEqual([[1,2,3]]);
    expect(profile(second.step({kind:"text",text:"r5m,3m,0"})).profile).toMatchObject({
      frame:{origin:[1,2,3],xAxis:[0,1,0],yAxis:[0,0,1],normal:[1,0,0]},
      outer:[
        {start:[0,0],end:[5,0]},{start:[5,0],end:[5,3]},
        {start:[5,3],end:[0,3]},{start:[0,3],end:[0,0]},
      ],
    });
    const pair=profile(second.step({kind:"text",text:"5m,3m"}));
    expect(pair.type).toBe("planar_srf_profile");
    expect(pair.profile).toMatchObject({
      frame:{origin:[1,2,3],xAxis:[0,1,0],yAxis:[0,0,1],normal:[1,0,0]},
      outer:[
        {start:[0,0],end:[5,0]},{start:[5,0],end:[5,3]},
        {start:[5,3],end:[0,3]},{start:[0,3],end:[0,0]},
      ],
    });
  });

  it("accepts a two-coordinate first corner and resolves a world pair or a relative pair at the second corner",()=>{
    const plane={origin:[5,2,3],xAxis:[0,1,0],yAxis:[0,0,1]} as CPlaneState;
    const first=draft(startPlaneV2("",{...ctx,plane}));
    const second=draft(first.step({kind:"text",text:"1m,2m"}));
    expect(second.points).toEqual([[5,3,5]]);
    const lower:[number,number,number]=[5,7,0];
    const preview=second.previewCommand!(lower);
    expect(preview).toMatchObject({type:"planar_srf_profile",profile:{
      bodyId:"sheet",frame:{origin:[5,3,0],normal:[1,0,0]},outer:[
        {start:[0,0],end:[4,0]},{start:[4,0],end:[4,5]},
        {start:[4,5],end:[0,5]},{start:[0,5],end:[0,0]},
      ],
    }});
    expect(profile(second.step({kind:"text",text:"w5,7"}))).toEqual(preview);
    expect(profile(second.step({kind:"text",text:"r4,-5"}))).toEqual(preview);
    expect(profile(second.step({kind:"text",text:"4,-5"}))).toEqual(preview); // Existing length-pair entry.
  });

  it("rejects empty finish, collinear corners and named raw input",()=>{
    expect(startPlaneV2("Width=2",ctx)).toBeUndefined();
    const first=draft(startPlaneV2("",ctx));
    expect(first.step({kind:"finish"})).toEqual({error:"First corner of plane:"});
    expect(first.step({kind:"text",text:"nope"})).toEqual({error:"First corner of plane:"});
    const second=draft(first.step({kind:"point",point:[2,2,0]}));
    expect(second.step({kind:"finish"})).toEqual({error:"Other corner of plane:"});
    expect(second.preview([5,2,0])).toBeNull();
    expect(second.step({kind:"point",point:[5,2,0]})).toEqual({error:"Pick an opposite corner with nonzero width and length."});
    expect(second.step({kind:"point",point:[2,6,0]})).toEqual({error:"Pick an opposite corner with nonzero width and length."});
  });
});

describe("native exact Rhino SrfPt surfaces",()=>{
  it("authors a three-corner surface from world and relative coordinate pairs",()=>{
    const plane={origin:[5,2,3],xAxis:[1,0,0],yAxis:[0,0,1]} as CPlaneState;
    const first=draft(startSrfPtV2("",{...ctx,plane}));
    const second=draft(first.step({kind:"text",text:"w1,2"}));
    const third=draft(second.step({kind:"text",text:"r2,0"}));
    const done=draft(third.step({kind:"text",text:"r0,3"}));
    expect(done.points).toEqual([[1,2,0],[3,2,0],[3,2,3]]);
    expect(profile(done.step({kind:"finish"}))).toMatchObject({type:"planar_srf_profile",profile:{
      bodyId:"sheet",frame:{origin:[1,2,0],normal:[0,-1,0]},outer:[
        {start:[0,0],end:[2,0]},{start:[2,0],end:[2,3]},{start:[2,3],end:[0,0]},
      ],
    }});
  });
  it("builds a CCW triangle from three corners and Enter",()=>{
    const first=draft(startSrfPtV2("",ctx));
    expect(first.prompt).toBe("First corner of surface:");
    expect(first.options).toEqual({Mode:"SrfPt"});
    expect(first.pickConstraint).toEqual({kind:"cplane"});
    expect(first.canFinish).toBe(false);
    expect(first.preview([1,1,1])).toBeNull();
    expect(first.step({kind:"finish"})).toEqual({error:"First corner of surface:"});
    const second=draft(first.step({kind:"point",point:[0,0,0]}));
    expect(second.prompt).toBe("Second corner of surface:");
    expect(second.canFinish).toBe(false);
    expect(second.preview([2,0,0])?.guideLines).toEqual([{from:[0,0,0],to:[2,0,0]}]);
    const third=draft(second.step({kind:"point",point:[4,0,0]}));
    expect(third.prompt).toBe("Third corner of surface:");
    expect(third.canFinish).toBe(false);
    expect(third.step({kind:"finish"})).toEqual({error:"Third corner of surface:"});
    expect(third.preview([2,2,0])?.guideLines).toEqual([
      {from:[0,0,0],to:[4,0,0]},{from:[4,0,0],to:[2,2,0]},{from:[2,2,0],to:[0,0,0]},
    ]);
    const fourth=draft(third.step({kind:"point",point:[0,3,0]}));
    expect(fourth.prompt).toBe("Fourth corner of surface (Enter for triangle):");
    expect(fourth.canFinish).toBe(true);
    expect(fourth.preview([4,3,0])?.guideLines).toEqual([
      {from:[0,0,0],to:[4,0,0]},{from:[4,0,0],to:[0,3,0]},
      {from:[0,3,0],to:[4,3,0]},{from:[4,3,0],to:[0,0,0]},
    ]);
    const cmd=profile(fourth.step({kind:"finish"}));
    expect(cmd.type).toBe("planar_srf_profile");
    expect(cmd.profile).toMatchObject({
      bodyId:"sheet",
      frame:{origin:[0,0,0],xAxis:[1,0,0],yAxis:[0,1,0],normal:[0,0,1]},
      outer:[
        {type:"line",start:[0,0],end:[4,0]},
        {type:"line",start:[4,0],end:[0,3]},
        {type:"line",start:[0,3],end:[0,0]},
      ],
      holes:[],
    });
  });

  it("builds a CCW quad from four coplanar corners",()=>{
    const first=draft(startSrfPtV2("",ctx));
    const second=draft(first.step({kind:"point",point:[0,0,0]}));
    const third=draft(second.step({kind:"point",point:[4,0,0]}));
    const fourth=draft(third.step({kind:"point",point:[4,3,0]}));
    const cmd=profile(fourth.step({kind:"point",point:[0,3,0]}));
    expect(cmd.type).toBe("planar_srf_profile");
    expect(cmd.profile).toMatchObject({
      frame:{origin:[0,0,0],xAxis:[1,0,0],yAxis:[0,1,0],normal:[0,0,1]},
      outer:[
        {start:[0,0],end:[4,0]},{start:[4,0],end:[4,3]},
        {start:[4,3],end:[0,3]},{start:[0,3],end:[0,0]},
      ],
    });
  });

  it("reverses a clockwise quad pick order to CCW",()=>{
    const first=draft(startSrfPtV2("",ctx));
    const second=draft(first.step({kind:"point",point:[0,0,0]}));
    const third=draft(second.step({kind:"point",point:[1,0,0]}));
    const fourth=draft(third.step({kind:"point",point:[0,1,0]}));
    // The fourth pick winds the quad clockwise in the first triangle's frame.
    const cmd=profile(fourth.step({kind:"point",point:[2,-0.5,0]}));
    const outer=(cmd.profile as {outer:{start:[number,number];end:[number,number]}[]}).outer;
    expect(outer.map(edge=>edge.start)).toEqual([[2,-0.5],[0,1],[1,0],[0,0]]);
    const signed2=outer.reduce((sum,edge,i)=>{
      const next=outer[(i+1)%outer.length].start;
      return sum+edge.start[0]*next[1]-next[0]*edge.start[1];
    },0);
    expect(signed2).toBeGreaterThan(0);
  });

  it("lofts an exact bilinear ruled surface for a non-coplanar fourth corner",()=>{
    const first=draft(startSrfPtV2("",ctx));
    const second=draft(first.step({kind:"point",point:[0,0,0]}));
    const third=draft(second.step({kind:"point",point:[4,0,0]}));
    const fourth=draft(third.step({kind:"point",point:[4,3,0]}));
    const cmd=profile(fourth.step({kind:"point",point:[0,3,5]}));
    expect(cmd.type).toBe("loft_sections_payload");
    const loft=(cmd as unknown as {loft:{bodyId:string;sections:unknown[]}}).loft;
    expect(loft.bodyId).toBe("sheet");
    expect(loft.sections).toEqual([
      {degree:1,knots:[0,0,1,1],controlPoints:[
        {position:[0,0,0],weight:1},{position:[4,0,0],weight:1},
      ]},
      {degree:1,knots:[0,0,1,1],controlPoints:[
        {position:[0,3,5],weight:1},{position:[4,3,0],weight:1},
      ]},
    ]);
  });

  it("keeps upward CPlane normal for clockwise SrfPt and right-hand Plane3Point",()=>{
    const s0=draft(startSrfPtV2("",ctx));
    const s1=draft(s0.step({kind:"point",point:[0,0,0]}));
    const s2=draft(s1.step({kind:"point",point:[0,3,0]}));
    const s3=draft(s2.step({kind:"point",point:[4,3,0]}));
    const srfCmd=profile(s3.step({kind:"point",point:[4,0,0]}));
    expect((srfCmd.profile as {frame:{normal:number[]}}).frame.normal).toEqual([0,0,1]);

    const p0=draft(startPlane3PointV2("",ctx));
    const p1=draft(p0.step({kind:"point",point:[0,0,0]}));
    const p2=draft(p1.step({kind:"point",point:[4,0,0]}));
    const pCmd=profile(p2.step({kind:"point",point:[4,-3,0]}));
    expect((pCmd.profile as {frame:{normal:number[]}}).frame.normal).toEqual([0,0,1]);
  });

  it("rejects collinear third corners, early finish, duplicates and raw options",()=>{
    expect(startSrfPtV2("Mode=SrfPt",ctx)).toBeUndefined();
    const first=draft(startSrfPtV2("",ctx));
    const second=draft(first.step({kind:"point",point:[0,0,0]}));
    expect(second.step({kind:"finish"})).toEqual({error:"Second corner of surface:"});
    const third=draft(second.step({kind:"point",point:[4,0,0]}));
    expect(third.step({kind:"point",point:[8,0,0]})).toEqual({error:"Pick a third point not collinear with the first two."});
    const fourth=draft(third.step({kind:"point",point:[0,3,0]}));
    expect(fourth.step({kind:"point",point:[4,0,0]})).toEqual({error:"Pick a distinct fourth corner."});
    expect(fourth.step({kind:"point",point:[0,0,0]})).toEqual({error:"Pick a distinct fourth corner."});
    expect(fourth.step({kind:"point",point:[0,3,0]})).toEqual({error:"Pick a distinct fourth corner."});
  });
});
