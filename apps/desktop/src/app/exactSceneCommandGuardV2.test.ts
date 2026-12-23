import {describe,expect,it} from "vitest";
import {exactSceneCommandRefusalV2,type ExactSceneGuardV2} from "./exactSceneCommandGuardV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
const empty=(revision=0)=>({documentId:"d",revision,caches:[],curveCaches:[],pointCaches:[],unavailable:[],undoDepth:0,redoDepth:0}) as KernelReadProjectionV2;
const blank:ExactSceneGuardV2={rhino:true,activeOwner:false,eligibleBlank:true};
const active=(view?:KernelReadProjectionV2):ExactSceneGuardV2=>({...blank,activeOwner:true,eligibleBlank:false,view});
describe("exact scene guard without legacy fallback",()=>{
  it.each(["Torus","NurbsTorus","NurbsSphere"])("refuses fake exact %s in blank, ready r0 and nonempty native context",name=>{
    const geometry={...empty(2),caches:[{}]} as unknown as KernelReadProjectionV2;
    for(const ctx of [blank,active(empty()),active(geometry)])expect(exactSceneCommandRefusalV2(name,"",ctx)).toContain("native exact geometry is not supported");
    expect(exactSceneCommandRefusalV2(name,"",{rhino:true,activeOwner:false,eligibleBlank:false})).toBeUndefined();
  });
  it.each(["Pipe","MultiPipe","QuadRemesh","SubDExtrude","ToNURBS","ToSubD","ToMesh","Move","ScaleNU","ArrayLinear","Trim","JoinCurves","Shell","PushPull","Delete"])("refuses %s on genuinely empty exact scenes",name=>{
    for(const ctx of [blank,active(empty()),active(empty(3))])expect(exactSceneCommandRefusalV2(name,"",ctx)).toContain("draw or open exact geometry first");
  });
  it("preserves native nonempty postselection, including unavailable display geometry",()=>{
    for(const view of [{...empty(1),caches:[{}]}, {...empty(1),curveCaches:[{}]}, {...empty(1),pointCaches:[{}]}, {...empty(1),unavailable:[{}]}] as unknown as KernelReadProjectionV2[]){
      expect(exactSceneCommandRefusalV2("Move","",active(view))).toBeUndefined();
      expect(exactSceneCommandRefusalV2("Join","",active(view))).toBeUndefined();
    }
  });
  it("does not block supported creation, global visibility recovery, inserting a definition, or ordinary legacy modeling",()=>{
    for(const ctx of [blank,active(empty()),active(undefined)])for(const name of ["Line","Box","Circle","Point","NurbsCurve","Show","Unlock","UnlockAll","Insert","Angle","Distance","MeshTorus"])
      expect(exactSceneCommandRefusalV2(name,"",ctx)).toBeUndefined();
    for(const name of ["ExtrudeCrv","Loft","PlanarSrf"])expect(exactSceneCommandRefusalV2(name,"{}",blank)).toBeUndefined();
    for(const name of ["Torus","Pipe","Move"])expect(exactSceneCommandRefusalV2(name,"",{rhino:false,activeOwner:false,eligibleBlank:true})).toBeUndefined();
  });
  it("refuses an unreadable native owner rather than falling back",()=>expect(exactSceneCommandRefusalV2("Move","",active())).toContain("not readable"));
});
