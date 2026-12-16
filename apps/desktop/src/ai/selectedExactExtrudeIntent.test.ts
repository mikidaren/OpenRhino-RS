import type { CurveData } from "../types/blueprint";
import {expect,it} from "vitest";
import {bindSelectedExtrude,readSelectedExtrudeIntent, stillCurrent, type ExtrudeSelection} from "./selectedExactExtrudeIntent";

const english="Extrude the selected closed profile by -1.25 m along world Z";
const chinese="将所选闭合轮廓沿世界 Z 轴挤出 +2 米";
const session={};
const point=(x:number,y:number,z=13.2)=>({x,y,z});
const source:CurveData={id:"p1",kind:"Polyline",closed:true,points:[point(0,0),point(6,0),point(6,4),point(0,4),point(0,0)]};
const selected:ExtrudeSelection={session,revision:7,ownerIds:["p1"],contour:{source,standalone:true,writable:true}};
it.each([[english,-1.25],[chinese,2],["Please extrude the selected closed contour along world Z by +1e-1 metres.",0.1],["请将所选闭合轮廓沿世界Z轴挤出 −2 米。",-2]])(
  "reads only the literal signed world-Z metres: %s", (text,height)=>{
    expect(readSelectedExtrudeIntent(text)).toEqual({kind:"literal",heightMetres:height});
  },
);
it.each(["Extrude the selected closed profile by 1 m along world Z",
  "Extrude the selected closed profile by +2 mm along world Z",
  "Extrude the selected closed profile by +2 along world Z",
  "Extrude the selected closed profile",
  "Extrude the selected closed profile by +2 m along local Z",
  "Extrude the selected closed profile by -2 m along +Z",
  "Extrude the selected closed profile by +2 m along world Z; repeat for other curves",
  "Extrude the selected closed profile by +0 m along world Z",
  "Extrude the selected closed profile by +1e999 m along world Z",
  "把所选闭合轮廓沿世界Z轴挤出，然后切开洞口",
  "沿世界Z挤出两米",
])("asks before an underspecified or compound extrusion: %s",text=>{
  expect(readSelectedExtrudeIntent(text)).toEqual({kind:"clarify",reason:"explicit-signed-world-z-metres"});
});
it.each(["Read this plan and tell me the ceiling height",
  "Do not extrude the selected closed profile by +2 m along world Z",
  "不要将所选闭合轮廓沿世界Z轴挤出+2米",
  "Model from the selected DXF contour",
  "Box Width=4 Depth=3 Height=2",
])("does not convert another request into exact extrusion: %s",text=>{
  expect(readSelectedExtrudeIntent(text)).toEqual({kind:"not-extrude"});
});
it.each([[[]],[["p1","p2"]],[["p1","p1"]],[["some-other"]]])("never chooses a model object for the user: %j",ownerIds=>{
  expect(bindSelectedExtrude(english,{...selected,ownerIds})).toEqual({kind:"clarify",reason:"one-selected-contour"});
});
it("rejects open, tilted, non-standalone, baked, curved or unsupported source shapes",()=>{
  for(const wrong of [{...selected.contour!,source:{...source,closed:false}},
    {...selected.contour!,source:{...source,points:source.points.map((p,i)=>i===1?{...p,z:p.z+.1}:p)}},
    {...selected.contour!,source:{...source,points:source.points.map((p,i)=>i===2?{...p,x:Infinity}:p)}},
    {...selected.contour!,source:{...source,kind:"Arc" as const}},
    {...selected.contour!,source:{...source,bakeSource:{revision:2,nodeId:"synthetic",portId:"out",itemIndex:0}}},
    {...selected.contour!,standalone:false},{...selected.contour!,writable:false},null]){
    expect(bindSelectedExtrude(english,{...selected,contour:wrong})).toEqual({kind:"clarify",reason:"eligible-closed-contour"});
  }
});
it("counts authored corners, not one optional exact repeated closing point",()=>{
  const ring=Array.from({length:128},(_,i)=>point(Math.cos(i),Math.sin(i)));
  const contour={...selected.contour!,source:{...source,points:[...ring,ring[0]]}};
  expect(bindSelectedExtrude(english,{...selected,contour}).kind).toBe("bound");
  expect(bindSelectedExtrude(english,{...selected,contour:{...contour,source:{...source,points:[...ring,point(2,2)]}}}).kind).toBe("clarify");
});
it("leaves the source ring at its original datum and delegates topology to Rust",()=>{
  const ring=[point(0,0),point(2,2),point(2,0),point(0,2)]; // deliberately self-intersecting
  const contour={...selected.contour!,source:{...source,points:ring}};
  const bound=bindSelectedExtrude(english,{...selected,contour});
  if(bound.kind!=="bound") throw Error("selection shape eligibility is not Rust certification");
  expect(bound.request).toEqual({profileId:"p1",height:-1.25});
  expect(bound.source.points).toBe(ring);
  expect(ring.every(p=>p.z===13.2)).toBe(true);
});
it("binds only the exact selected source identity and signed distance, not inferred geometry",()=>{
  const result=bindSelectedExtrude(english,selected);
  expect(result).toEqual({kind:"bound",source,session,revision:7,request:{profileId:"p1",height:-1.25}});
  if(result.kind!=="bound")throw Error("expected bound intent");
  expect(stillCurrent(result,selected)).toBe(true);
  expect(stillCurrent(result,{...selected,session:{}})).toBe(false);
  expect(stillCurrent(result,{...selected,revision:8})).toBe(false);
  expect(stillCurrent(result,{...selected,contour:{...selected.contour!,source:{...source}}})).toBe(false);
  expect(stillCurrent(result,{...selected,ownerIds:["p2"],contour:{...selected.contour!,source:{...source,id:"p2"}}})).toBe(false);
  expect(stillCurrent(result,{...selected,contour:{...selected.contour!,source:{...source,closed:false}}})).toBe(false);
});
