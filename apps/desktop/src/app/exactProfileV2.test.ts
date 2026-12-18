import {describe, expect, it} from "vitest";
import {buildExactPlanarProfileV2, buildExactProfileV2} from "./exactProfileV2";

const frame = {origin:[10,20,30],xAxis:[0,1,0],yAxis:[0,0,1],normal:[1,0,0]};
const picker = (value: unknown) => ({source:"analytic-picker",value});
const rust = (value: unknown) => ({source:"rust-planar-query",value});
function fixture() {
  const corners = [[0,0],[8,0],[8,6],[0,6]];
  const outer = {frame,segments:corners.map((p,i)=>picker({type:"line",start:p,end:corners[(i+1)%4]}))};
  const holes = [
    {frame,segments:[picker({type:"arc",center:[2,2],radius:0.5,startAngle:0,sweepAngle:-2*Math.PI})]},
    {frame,segments:[rust({kind:"arc",center:[6,4],radius:0.5,angles:{min:0,max:2*Math.PI},reversed:true})]},
  ];
  return {bodyId:"signed-arc-rim",outer,holes,displacement:[2,0,0]};
}

describe("buildExactProfileV2", () => {
  it("copies an ordered analytic rim and two explicit holes into the Rust DTO", () => {
    const input = fixture();
    const result = buildExactProfileV2(input);
    expect(result).toEqual({kind:"ready",profile:{
      bodyId:input.bodyId,
      frame,
      outer:[
        {type:"line",start:[0,0],end:[8,0]}, {type:"line",start:[8,0],end:[8,6]},
        {type:"line",start:[8,6],end:[0,6]}, {type:"line",start:[0,6],end:[0,0]},
      ],
      holes:[
        [{type:"arc",center:[2,2],radius:0.5,startAngle:0,sweepAngle:-2*Math.PI}],
        [{type:"arc",center:[6,4],radius:0.5,startAngle:2*Math.PI,sweepAngle:-2*Math.PI}],
      ],
      displacement:[2,0,0],
    }});
    if (result.kind === "ready") {
      expect(result.profile.frame.origin).not.toBe(input.outer.frame.origin);
      expect(result.profile.displacement).not.toBe(input.displacement);
    }
  });

  it("serializes authoritative Rust reversal and unwrapped angles without normalizing or closing", () => {
    const input = fixture();
    const arc = {kind:"arc",center:[4,2],radius:0.5,angles:{min:5.5,max:7.25},reversed:false};
    input.outer.segments = [
      rust({kind:"line",start:[1,2],end:[3,4],domain:{min:0,max:1}}),
      rust(arc),
      rust({...arc,reversed:true}),
    ];
    input.holes = [];
    expect(buildExactProfileV2(input)).toMatchObject({kind:"ready",profile:{outer:[
      {type:"line",start:[1,2],end:[3,4]},
      {type:"arc",startAngle:5.5,sweepAngle:1.75},
      {type:"arc",startAngle:7.25,sweepAngle:-1.75},
    ],holes:[]}});
  });

  it("refuses a render polyline, sampled Arc, and unsupported Rust NURBS instead of fitting them", () => {
    for (const sample of [
      {kind:"Arc",points:[{x:1,y:0,z:0},{x:0,y:1,z:0}],closed:false},
      picker({type:"arc",center:[0,0],radius:1,startAngle:0,sweepAngle:1,points:[[1,0],[0,1]]}),
      rust({kind:"nurbs_curve",degree:2,knots:[0,0,0,1,1,1],control_points:[],domain:{min:0,max:1}}),
      {source:"mesh",value:{type:"line",start:[0,0],end:[2,0]}},
    ]) {
      const input = fixture();
      input.outer.segments = [sample] as typeof input.outer.segments;
      expect(buildExactProfileV2(input)).toEqual({kind:"rejected",code:"invalid-segment"});
    }
  });

  it("refuses even a slightly different chart without reprojecting it", () => {
    const input = fixture();
    input.holes[1] = {...input.holes[1],frame:{...frame,origin:[10,20,30.0000000001]}};
    expect(buildExactProfileV2(input)).toEqual({kind:"rejected",code:"mixed-frame"});
  });

  it("refuses non-unit Rust line domains and invalid analytic scalar fields", () => {
    const input = fixture();
    input.outer.segments = [rust({kind:"line",start:[1,2],end:[3,4],domain:{min:0,max:2}})];
    expect(buildExactProfileV2(input)).toEqual({kind:"rejected",code:"invalid-segment"});
    input.outer.segments = [picker({type:"arc",center:[0,0],radius:Infinity,startAngle:0,sweepAngle:1})];
    expect(buildExactProfileV2(input)).toEqual({kind:"rejected",code:"invalid-segment"});
    input.displacement = [2,NaN,0];
    expect(buildExactProfileV2(input)).toEqual({kind:"rejected",code:"invalid-request"});
  });

  it("enforces the Rust adapter's hole, segment and UTF-8 ID boundaries", () => {
    const input=fixture();
    const tooManyHoles={...input,holes:Array.from({length:33},()=>input.holes[0])};
    const tooManySegments={...input,outer:{frame,segments:Array.from({length:257},()=>input.outer.segments[0])}};
    expect(buildExactProfileV2(tooManyHoles)).toEqual({kind:"rejected",code:"profile-limit"});
    expect(buildExactProfileV2(tooManySegments)).toEqual({kind:"rejected",code:"profile-limit"});
    expect(buildExactProfileV2({...input,bodyId:"弧".repeat(43)})).toEqual({kind:"rejected",code:"invalid-request"});
  });
});

describe("buildExactPlanarProfileV2", () => {
  const planar = () => {
    const {displacement, ...capture} = fixture();
    return capture;
  };

  it("emits the exact planar_srf profile and preserves signed analytic holes without displacement", () => {
    const capture=planar();
    const result=buildExactPlanarProfileV2(capture);
    expect(result).toMatchObject({kind:"ready",profile:{bodyId:"signed-arc-rim",frame,
      outer:[{type:"line",start:[0,0],end:[8,0]}, {type:"line",start:[8,0],end:[8,6]},
        {type:"line",start:[8,6],end:[0,6]}, {type:"line",start:[0,6],end:[0,0]}],
      holes:[
        [{type:"arc",center:[2,2],radius:0.5,startAngle:0,sweepAngle:-2*Math.PI}],
        [{type:"arc",center:[6,4],radius:0.5,startAngle:2*Math.PI,sweepAngle:-2*Math.PI}],
      ],
    }});
    if (result.kind !== "ready") throw Error("expected planar profile");
    const request=JSON.parse(JSON.stringify({op:"planar_srf",profile:result.profile}));
    expect(Object.keys(request.profile).sort()).toEqual(["bodyId","frame","holes","outer"]);
    expect(result.profile.frame.origin).not.toBe(capture.outer.frame.origin);
  });

  it("does not accept an extrusion-shaped request, even with a zero displacement", () => {
    expect(buildExactPlanarProfileV2({...planar(),displacement:[0,0,0]}))
      .toEqual({kind:"rejected",code:"invalid-request"});
    expect(buildExactPlanarProfileV2({...planar(),displacement:undefined}))
      .toEqual({kind:"rejected",code:"invalid-request"});
    expect(buildExactProfileV2(planar())).toEqual({kind:"rejected",code:"invalid-request"});
  });

  it("refuses cross-chart loops and render samples but leaves geometry validation to Rust", () => {
    const capture=planar();
    const mixed={...capture,holes:[{...capture.holes[0],frame:{...frame,origin:[10,20,31]}}]};
    expect(buildExactPlanarProfileV2(mixed)).toEqual({kind:"rejected",code:"mixed-frame"});
    const sampled={...capture,outer:{frame,segments:[{kind:"Polyline",points:[[0,0],[1,1]]}]}};
    expect(buildExactPlanarProfileV2(sampled)).toEqual({kind:"rejected",code:"invalid-segment"});
    const open={...capture,holes:[],outer:{frame,segments:[picker({type:"line",start:[0,0],end:[2,1]})]}};
    expect(buildExactPlanarProfileV2(open)).toMatchObject({kind:"ready",profile:{
      outer:[{type:"line",start:[0,0],end:[2,1]}],
    }});
  });

  it("applies the same profile caps even without an extrusion vector", () => {
    const capture=planar();
    expect(buildExactPlanarProfileV2({...capture,holes:Array.from({length:33},()=>capture.holes[0])}))
      .toEqual({kind:"rejected",code:"profile-limit"});
    expect(buildExactPlanarProfileV2({...capture,holes:[],outer:{frame,segments:Array.from({length:257},()=>capture.outer.segments[0])}}))
      .toEqual({kind:"rejected",code:"profile-limit"});
    expect(buildExactPlanarProfileV2({...capture,bodyId:"面".repeat(43)}))
      .toEqual({kind:"rejected",code:"invalid-request"});
  });
});
