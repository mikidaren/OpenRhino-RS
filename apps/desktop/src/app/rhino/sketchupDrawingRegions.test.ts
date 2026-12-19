import {preloadSketchRectangleProjectCodec} from "../sketchRectangleProjectCodec";
import {beforeAll,describe,expect,it} from "vitest";
import {DocumentStore} from "../documentStore";
import {buildSketchRectangleMesh,decodeSketchRectangleOwners} from "../sketchRectangleOwners";
import {createSketchRectanglePicker,armSketchRectangleRegionTool,type RectangleRegionToolHost} from "./sketchRectanglePicker";
import {createSketchRectangleRegionStore,pickSketchRectangleRegion,type RectangleRegionTarget} from "./sketchRectangleRegionStore";
import {createSketchRectangleDividerEditor} from "../sketchRectangleDividerEdit";
import {ExactDocumentRegistry} from "./exactDocument";
import {makeBox} from "../../core/geometry/meshBuilders";
import {makeRectangleSurface} from "../../core/geometry/rectangleSurface";
import {serializeTomo3DProjectStrict} from "../../core/projectIO";
import {triangleMetrics} from "../../core/geometry/triangleMetrics";

import type {CurveData,Vec3} from "../../types/blueprint";
import {toVec3,type Pt} from "../../core/geometry/math";
import {planPencilClosure} from "./pencilStroke";
import {createSuperLineAuthority,planSuperLineSplit} from "./superLineSplit";

const drawingCorners: readonly Pt[] = [[0,0,0],[4,0,0],[4,3,0],[0,3,0]];
const sketchLine=(id:string,from:Vec3,to:Vec3,style:Pick<CurveData,"layer"|"name"|"color">={layer:"Default"}):CurveData=>
  ({id,kind:"Line",closed:false,points:[from,to],...style});
const splitLine=(id:string,a:Pt,b:Pt,layer="Draw")=>sketchLine(id,toVec3(a),toVec3(b),{name:id,layer,color:[3,4,5]});
const original=()=>splitLine("source",drawingCorners[0]!,drawingCorners[1]!);
const scope=(...curves:CurveData[])=>({curves,canEdit:()=>true,nextName:(name:string)=>name+" child"});

describe("SketchUp Pencil closure",()=>{
  const point=(x:number,y:number,z=0):Vec3=>({x,y,z});
  const A=toVec3(drawingCorners[0]!),B=toVec3(drawingCorners[1]!),C=point(1,3);
  const line=sketchLine;
  const a=line("a",A,B), b=line("b",B,C), close=line("c",C,A);
  it("uses only this stroke's exact immutable owners even when another edge touches the stroke",()=>{
    const neighbor=line("neighbor",A,point(-3,-2));
    const plan=planPencilClosure([a,b],close,[a,b,neighbor])!;
    expect(plan.face?.positions).toEqual([[0,0,0],[4,0,0],[1,3,0]]);
    expect(plan.consumed).toEqual(new Set([a,b]));
    expect(plan.consumed.has(neighbor)).toBe(false);
  });
  it("refuses stale ownership, partial closure, and nonplanar regions",()=>{
    expect(planPencilClosure([a,b],close,[{...a},b])?.face).toBeNull();
    expect(planPencilClosure([a,b],line("c",C,point(0.0001,0)),[a,b])).toBeUndefined();
    const d=point(0,3,1), cd=line("cd",C,d);
    expect(planPencilClosure([a,b,cd],line("da",d,A),[a,b,cd])?.face).toBeNull();
  });
});

describe("SketchUp SuperLine splits",()=>{
  const line=splitLine;
  it("builds a T junction with exact child identity, original geometry/metadata and one detached plan",()=>{
   const a=original(),b=line("other",[6,0,1],[7,0,1]),s=line("stroke",[2,0,0],[2,1,0],"Active");
   const live=scope(b,a),before=structuredClone(live.curves),hit={curve:a,segmentIndex:0,point:[2,0,0] as Pt};
   const p=planSuperLineSplit(live,s,hit,0);
   expect(p?.kind).toBe("split");if(p?.kind!=="split")throw Error("unexpected");
   expect(p.curves.map(c=>c.id)).toEqual(["other","source","source/superline/2,0,0","stroke"]);
   expect(p.lineage).toEqual({oldId:"source",firstId:"source",secondId:"source/superline/2,0,0",point:[2,0,0]});
   expect(p.curves.slice(1,3).map(c=>c.points)).toEqual([
    [{x:0,y:0,z:0},{x:2,y:0,z:0}],[{x:2,y:0,z:0},{x:4,y:0,z:0}],
   ]);
   expect(p.curves[0]).toBe(b);expect(p.curves[3]).toBe(s);
   expect(p.curves[1]).toMatchObject({name:a.name,layer:a.layer,color:a.color});
   expect(p.curves[2]).toMatchObject({name:"source child",layer:a.layer,color:a.color});
   expect(live.curves).toEqual(before);
   const backwards=planSuperLineSplit(live,line("stroke",[2,1,0],[2,0,0]),hit,1);
   expect(backwards?.kind==="split"&&backwards.lineage).toEqual(p.lineage);
  });
  it("refuses off-edge/endpoint/guide/locked/stale identity/overlap, not tied to names",()=>{
   const a=original(),incoming=line("stroke",[2,0,0],[2,1,0]);
   const h={curve:a,segmentIndex:0,point:[2,0,0] as Pt};
   const live=scope(a);
   expect(planSuperLineSplit({...live,canEdit:()=>false},incoming,h,0)).toBeNull();
   expect(planSuperLineSplit(live,incoming,{...h,curve:structuredClone(a)},0)).toBeNull();
   expect(planSuperLineSplit(live,incoming,{...h,segmentIndex:1},0)).toBeNull();
   expect(planSuperLineSplit(live,line("stroke",[2,0,.00001],[2,1,0]),{...h,point:[2,0,.00001]},0)).toBeNull();
   expect(planSuperLineSplit(live,line("stroke",[0,0,0],[0,1,0]),{...h,point:[0,0,0]},0)).toBeNull();
   expect(planSuperLineSplit(live,line("stroke",[2,0,0],[5,0,0]),h,0)).toEqual({kind:"overlap"});
   expect(planSuperLineSplit(scope(a,a),incoming,h,0)).toBeNull();
   expect(planSuperLineSplit(scope(a,line("source/superline/2,0,0",[0,4,0],[1,4,0])),incoming,h,0)).toEqual({kind:"id-conflict"});
  });
  it("remembers exact authored IDs through Undo but not transforms, deletion/new scope or lookalike imports",()=>{
   const s={},a=original(),auth=createSuperLineAuthority();
   expect(auth.owns(s,a)).toBe(false);auth.record(s,a);
   expect(auth.owns(s,structuredClone(a))).toBe(true);
   expect(auth.owns(s,line("source",[0,0,0],[5,0,0]))).toBe(false);
   const imported=line("imported",[0,0,0],[4,0,0]);imported.name=a.name;
   expect(auth.owns(s,imported)).toBe(false);
   const h={curve:a,segmentIndex:0,point:[2,0,0] as Pt},stroke=line("stroke",[2,0,0],[2,1,0]);
   expect(planSuperLineSplit(scope(),stroke,h,0)).toBeNull();
   const p=planSuperLineSplit(scope(a),stroke,h,0);
   if(p?.kind!=="split")throw Error("unexpected");
   for(const child of p.curves.slice(0,2))auth.record(s,child);
   expect(auth.owns(s,structuredClone(a))).toBe(true);
   expect(auth.owns(s,structuredClone(p.curves[0]!))).toBe(true);
   expect(auth.owns(s,structuredClone(p.curves[1]!))).toBe(true);
   expect(auth.owns({},a)).toBe(false);
  });

  it("rejects either proposed ID occupied by a non-curve model owner without rewriting scene geometry",()=>{
   const source=original(),stroke=line("stroke",[2,0,0],[2,1,0]),other=line("other",[-2,0,0],[-1,0,0]);
   const before=structuredClone([source,other]);
   const hit={curve:source,segmentIndex:0,point:[2,0,0] as Pt};
   for(const occupied of ["source/superline/2,0,0","stroke","source"]){
     expect(planSuperLineSplit({...scope(source,other),modelIds:new Set([occupied])},stroke,hit,0))
      .toEqual({kind:"id-conflict"});
     expect([source,other]).toEqual(before);
   }
  });

  it("replaces one current edge by exactly three ordered nonoverlapping intervals using two receipts",()=>{
   const a=original(),neighbor=line("other",[0,3,0],[4,3,0]),live=scope(neighbor,a);
   const lo:Pt=[1,0,0],hi:Pt=[2.5,0,0];
   const hit=(point:Pt)=>({curve:a,segmentIndex:0,point});
   const draft=line("not-stored",lo,hi,"Active");
   const p=planSuperLineSplit(live,draft,hit(lo),0,hit(hi));
   if(p?.kind!=="interior-split")throw Error("unexpected");
   expect(p.curves).toHaveLength(4);
   expect(p.curves[0]).toBe(neighbor);
   expect(p.curves.slice(1).map(c=>c.points.map(v=>v.x))).toEqual([[0,1],[1,2.5],[2.5,4]]);
   expect(p.curves.slice(1).every(c=>c.layer===a.layer&&c.color===a.color)).toBe(true);
   expect(p.lineage.ids).toEqual(["source","source/superline/1,0,0","source/superline/2.5,0,0"]);
   expect(planSuperLineSplit(live,line("different",hi,lo),hit(hi),0,hit(lo))).toEqual(p);
   expect(a.points[1]!.x).toBe(4);
   for(const id of p.lineage.ids)expect(planSuperLineSplit({...live,modelIds:new Set([id])},draft,hit(lo),0,hit(hi))).toEqual({kind:"id-conflict"});
   expect(planSuperLineSplit(live,draft,hit(lo),0)).toEqual({kind:"overlap"});
   expect(planSuperLineSplit(live,line("off-edge",lo,[2,0.01,0]),hit(lo),0,hit([2,0.01,0]))).toBeNull();
   expect(planSuperLineSplit(live,draft,hit(lo),0,{...hit(hi),curve:structuredClone(a)})).toEqual({kind:"overlap"});
   expect(planSuperLineSplit(live,draft,hit(lo),0,hit([2,0,0]))).toEqual({kind:"overlap"});
   expect(planSuperLineSplit(live,line("same",lo,lo),hit(lo),0,hit(lo))).toBeNull();
   const sliver:Pt=[1.000000001,0,0];
   expect(planSuperLineSplit(live,line("short",lo,sliver),hit(lo),0,hit(sliver))).toEqual({kind:"overlap"});
   expect(planSuperLineSplit({...live,canEdit:()=>false},draft,hit(lo),0,hit(hi))).toEqual({kind:"unauthorized-overlap"});
   expect(planSuperLineSplit({...live,canEdit:()=>false},line("free",lo,[2,1,0]),hit(lo),0,hit([2,1,0]))).toBeNull();
  });
});

describe("SketchUp drawing to sheet authority",()=>{
  it("closes SuperLine child edges without granting a drawn sheet V3 region ownership",()=>{
    const edge=original(),[a,b,c,d]=drawingCorners;
    const entry:Pt=[1,0,0],exit:Pt=[2.5,0,0];
    const hit=(point:Pt)=>({curve:edge,segmentIndex:0,point});
    const split=planSuperLineSplit(scope(edge),splitLine("stroke",entry,exit),hit(entry),0,hit(exit));
    if(split?.kind!=="interior-split")throw Error("Expected three ordered receipt-owned child edges.");
    const prior=[...split.curves,splitLine("right",b!,c!),splitLine("top",c!,d!)];
    const plan=planPencilClosure(prior,splitLine("left",d!,a!),prior);
    if(!plan?.face)throw Error("Expected one closed planar Pencil sheet.");
    expect(plan.consumed).toEqual(new Set(prior));
    expect(triangleMetrics(plan.face.positions,plan.face.indices).surfaceArea).toBe(12);
    const store=new DocumentStore<null>(),capture=()=>null,publish=()=>{};
    const ordinary={...plan.face,id:"sheet"};
    expect(store.commit({sceneMeshes:[ordinary]},capture,publish)).toBe(true);
    const live=store.getSnapshot().sceneMeshes[0]!;
    expect(pickSketchRectangleRegion(store.getSnapshot(),live,0)).toEqual({kind:"ordinary"});
    expect(store.getSnapshot().sketchRectangleOwners).toHaveLength(0);
    const owners=decodeSketchRectangleOwners({format:"tomo.sketch-rectangles/1",owners:[{meshId:"sheet",outer:{regionId:"region",
      boundary:{corners:drawingCorners.map(p=>[...p]),edgeIds:["e0","e1","e2","e3"]}}}]});
    const owned=buildSketchRectangleMesh(owners[0]!,{name:"Rectangle",layer:live.layer,color:[210,180,90]});
    const before=store.getSnapshot();
    expect(store.commit({sceneMeshes:[owned],sketchRectangleOwners:owners},capture,publish)).toBe(false);
    expect(store.getSnapshot()).toBe(before);
    const registered=new DocumentStore<null>();
    expect(registered.commit({sceneMeshes:[owned],sketchRectangleOwners:owners},capture,publish)).toBe(true);
    const scene=registered.getSnapshot();
    expect(pickSketchRectangleRegion(scene,live,0)).toEqual({kind:"denied"});
    expect(pickSketchRectangleRegion(scene,scene.sceneMeshes[0]!,0)).toEqual({kind:"source",id:"region"});
  });
});

describe("V3 region draft controller",()=>{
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
});

describe("V3 picker preference and layer authority",()=>{
  it("invalidates a rendered native R pull across preference off/on without blur or a document change",()=>{
    const store=new DocumentStore<number>(),capture=()=>0,publish=()=>{};
    const owners=decodeSketchRectangleOwners({format:"tomo.sketch-rectangles/1",owners:[{meshId:"sheet",outer:{regionId:"parent",
      boundary:{corners:drawingCorners.map(p=>[...p]),edgeIds:["a","b","c","d"]}}}]});
    const mesh=buildSketchRectangleMesh(owners[0]!,{name:"Rectangle",layer:"Default",color:[210,180,90]});
    expect(store.commit({sceneMeshes:[mesh],sketchRectangleOwners:owners},capture,publish)).toBe(true);
    const before=store.getSnapshot(),source=before.sceneMeshes[0]!;
    let live={enabled:true},locked=false;
    function pick(){
      const token=live;
      const still=()=>token===live&&live.enabled;
      const adapter=createSketchRectangleRegionStore({store,capture,publish,enabled:still,editable:()=>!locked,
        allocateId:()=>"new",project:sceneMeshes=>({meshes:sceneMeshes,curves:[]})});
      return createSketchRectanglePicker({store,capture,publish,editable:()=>!locked,busy:()=>false,profile:()=>"sketchup",
        adapter:()=>adapter,supported:still})(source,0,"centerPull");
    }
    const first=pick();if(first.kind!=="editable")throw Error("Native R must arm whole-face P");
    const ghost=first.tool.preview(2)!;expect(first.tool.markRendered(ghost)).toBe(true);
    const {marker,revision,session}=store;
    live={enabled:false};live={enabled:true}; // Cross-tab revoke and reenable before any pointer or RAF event.
    expect([store.marker,store.revision,store.session]).toEqual([marker,revision,session]);
    expect(first.tool.closed).toBe(true);
    expect(first.tool.confirm(ghost)).toBe(false);
    expect(store.getSnapshot()).toBe(before);
    const second=pick();if(second.kind!=="editable")throw Error("Fresh gesture must still arm");
    const lockedGhost=second.tool.preview(2)!;expect(second.tool.markRendered(lockedGhost)).toBe(true);
    locked=true;
    expect(second.tool.confirm(lockedGhost)).toBe(false);
    expect(store.getSnapshot()).toBe(before);
    locked=false;
    const third=pick();if(third.kind!=="editable")throw Error("Unlocked fresh gesture must still arm");
    const fresh=third.tool.preview(2)!;expect(third.tool.markRendered(fresh)).toBe(true);
    expect(third.tool.confirm(fresh)).toBe(true);
    expect(store.getSnapshot().sketchRectangleOwners).toHaveLength(0);
  });
});

describe("V3 exact project fence",()=>{
  it("never adopts a directory of exact geometry into the experimental rectangle domain",()=>{
    const store=new DocumentStore<number>(),capture=()=>0,discard=()=>{};
    const shellId="exact-shell",body={shellId,solid:{verifiedByKernel:true}};
    const registry=ExactDocumentRegistry.from([{archive:{version:1,unit:"m",body},shellId,volume:12,
      triangleFaceIds:Array(12).fill(shellId+"/face")}]);
    const mesh={...makeBox(4,3,1,{x:2,y:1.5,z:.5}),id:shellId};
    expect(store.commit({exactRegistry:registry,sceneMeshes:[mesh],sceneCurves:[]},capture,discard,"replace")).toBe(true);
    const original=store.getSnapshot(), project=(meshes:typeof original.sceneMeshes)=>({...registry.projectBodies(),meshes,curves:[]});
    let id=0;const host={store,editable:()=>true,allocateId:()=>`sandbox:${++id}`,project,capture,publish:discard};
    const corners=[{x:0,y:0,z:0},{x:4,y:0,z:0},{x:4,y:3,z:0},{x:0,y:3,z:0}];
    const ordinary={...makeRectangleSurface(corners)!,id:"new-R"};
    const app=createSketchRectangleRegionStore({...host,enabled:()=>true});
    expect(app.mint(corners,ordinary)).toBe(false);
    const view={};const editor=createSketchRectangleDividerEditor({...host,viewLease:()=>view});
    expect(editor.captureRegion(mesh,0)).toBeUndefined();
    expect(editor.captureRim(mesh,{edgeId:"unknown",t:.5,point:[2,0,0]})).toBeUndefined();
    expect(store.getSnapshot()).toBe(original);expect(store.hasHistory).toBe(false);
    const saved=JSON.parse(serializeTomo3DProjectStrict(project(original.sceneMeshes)));
    expect(saved.schemaVersion).toBe(3);expect(saved.exactBodies).toEqual(registry.archives());
    expect(saved.sketchRectangleOwners).toBeUndefined();
  });
});

beforeAll(async()=>{await preloadSketchRectangleProjectCodec();});
