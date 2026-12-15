import {expect,it} from "vitest";
import {armSketchRectangleRegionTool, type RectangleRegionTarget, type RectangleRegionToolHost} from "./sketchRectangleRegionTool";
import {triangleMetrics} from "../../core/geometry/triangleMetrics";

const source={kind:"source",id:"cap"} as const;
const center={kind:"center",id:"inner"} as const;
const ring={kind:"ring",id:"cap"} as const;

function fixture() {
  let revision=0, session={}, viewLease={}, written=0, owner={};
  const undo:RectangleRegionTarget<object>[]=[];
  let target:RectangleRegionTarget<object>={
    owner, meshId:"same", sourceRegionId:source.id, editable:true,
    corners:[{x:1,y:0,z:0},{x:5,y:0,z:0},{x:5,y:4,z:0},{x:1,y:4,z:0}],
  };
  const host:RectangleRegionToolHost<object>={
    scope:()=>({session,revision,viewLease,profile:"sketchup",busy:false,registry:null}),
    target:id=>id===target.meshId?target:undefined,
    commit: edit=>{
      expect(edit.owner).toBe(target.owner);
      undo.push(target);written++;revision++;
      target={...target,owner:{},inset:edit.inset,height:edit.height,centerRegionId:center.id};
      return true;
    },
  };
  return { host,get target(){return target},get written(){return written}, replace:()=>{session={};revision=0;},
    lock:()=>{target={...target,editable:false}}, flipClip:()=>{viewLease={};},
    undo:()=>{target=undo.pop()!;revision++;} };
}
it("offsets and pulls in two atomic records preserving the mesh/address and undo restores the predecessor",()=>{
  const f=fixture();
  const off=armSketchRectangleRegionTool("offset",f.host)!;
  expect(off.select("same",source)).toBe("selected");
  const a=off.preview(0.5)!;
  const geo=a.geometry;
  const area=(ts:readonly number[])=>triangleMetrics(geo.positions,ts.flatMap(t=>geo.indices.slice(t*3,t*3+3))).surfaceArea;
  expect(area(geo.triangleRegions.center)).toBe(9);
  expect(area(geo.triangleRegions.ring)).toBe(7);
  expect(off.confirm(a)).toBe(false);
  expect(off.markRendered(a)).toBe(true);
  expect(off.confirm(a)).toBe(true);
  expect(off.confirm(a)).toBe(false);
  const flat=f.target;
  const pull=armSketchRectangleRegionTool("centerPull",f.host)!;
  expect(pull.select("same",ring)).toBe("unsupported-region");
  expect(pull.select("same",center)).toBe("selected");
  const b=pull.preview(2)!;
  expect(triangleMetrics(b.geometry.positions,b.geometry.indices).surfaceArea).toBe(40);
  expect(pull.markRendered(b)).toBe(true);
  expect(pull.confirm(b)).toBe(true);
  expect(f.target).toMatchObject({meshId:"same",sourceRegionId:"cap",centerRegionId:"inner",height:2});
  expect(f.written).toBe(2);
  expect(armSketchRectangleRegionTool("centerPull",f.host)!.select("same",center)).toBe("unsupported-region");
  f.undo();expect(f.target).toBe(flat);
  f.undo();expect(f.target.inset).toBeUndefined();
});

it("rejects forged or superseded receipts; Esc and stale revision/generation/lock never write",()=>{
  const f=fixture(), off=armSketchRectangleRegionTool("offset",f.host)!;
  expect(off.select("same",{...source,id:"other"})).toBe("unsupported-region");
  expect(off.select("same",source)).toBe("selected");
  const a=off.preview(0.5)!;
  expect(off.markRendered({...a})).toBe(false);
  expect(off.markRendered(a)).toBe(true);
  const b=off.preview(0.4)!;
  expect(off.confirm(a)).toBe(false);
  expect(off.markRendered(b)).toBe(true);
  expect(Object.isFrozen(b.geometry.positions[0])).toBe(true);
  off.cancel();expect(off.confirm(b)).toBe(false);
  expect(off.phase).toBe("closed");
  for(const invalidate of [f.replace,f.flipClip,f.lock]) {
    const tool=armSketchRectangleRegionTool("offset",f.host)!;
    expect(tool.select("same",source)).toBe("selected");
    const next=tool.preview(0.6)!;
    expect(tool.markRendered(next)).toBe(true);
    invalidate();
    expect(tool.confirm(next)).toBe(false);
    expect(tool.phase).toBe("closed");
  }
  expect(f.written).toBe(0);
});
