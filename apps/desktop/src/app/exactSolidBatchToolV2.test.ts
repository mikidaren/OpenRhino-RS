import {expect,it,vi} from "vitest";
import {createExactSolidBatchToolV2,type ExactSolidFeatureHitV2} from "./exactSolidBatchToolV2";
import {prepareExactSolidBatchFeatureV2} from "./exactSolidBatchFeatureV2";
import type {ExactSolidFeatureAuthorityV2} from "./exactSolidFeatureV2";
const lease={documentId:"shell-doc",revision:7};
const target=(bodyId:string,id:string,intent:"body"|"subObject"):ExactSolidFeatureHitV2=>({intent,pick:{...lease,bodyId,id,kind:"face"}});
function fixture(pre:ExactSolidFeatureHitV2[]=[]){
  let selected=pre,active:typeof lease|undefined=lease,n=0;
  const genuine=new Set(pre.map(x=>x.pick)),model={kind:"body" as const,faceIds:new Set(["a","b","c"]),edgeIds:new Set(["edge"])};
  const authority:ExactSolidFeatureAuthorityV2={...lease,entities:new Map([["stock",model],["other",model]])};
  const stage=vi.fn(()=>true),mode=vi.fn(),cancelPreview=vi.fn();
  const tool=createExactSolidBatchToolV2({current:()=>active,selected:()=>selected,owns:h=>genuine.has(h.pick),mode,cancelPreview,
    publish:h=>{selected=[...h];return true;},report:vi.fn(),stage,
    prepare(name,input,hits){return prepareExactSolidBatchFeatureV2(name,input,{...lease,targets:hits.map(h=>h.intent==="body"?
      {kind:"body",bodyId:h.pick.bodyId}:{kind:"face",bodyId:h.pick.bodyId,faceId:h.pick.id})},authority,()=>"fresh-"+(++n));}});
  return {tool,stage,mode,cancelPreview,selection:()=>selected,make:(...args:Parameters<typeof target>)=>{const h=target(...args);genuine.add(h.pick);return h;},expire:()=>{active=undefined;}};
}
it("Shell postselection accumulates three native faces with +/- selection and accepts signed-unit wall thickness after Enter",()=>{
  const f=fixture(),a=f.make("stock","a","subObject"),b=f.make("stock","b","subObject"),c=f.make("stock","c","subObject"),o=f.make("other","a","body");
  f.tool.start("Shell","","m");expect(f.tool.wantsFaces()).toBe(true);
  f.tool.pick([a,b,c,o],"add");f.tool.pick([b],"remove");
  expect(f.selection()).toEqual([a,c,o]);expect(f.stage).not.toHaveBeenCalled();
  f.tool.finish();f.tool.text("200mm");
  expect(f.stage).toHaveBeenCalledWith("Shell",{type:"shell_solids",members:[
    {body:"stock",inward_thickness:.2,boundary:{kind:"open",opening_faces:["a","c"]}},
    {body:"other",inward_thickness:.2,boundary:{kind:"sealed",void_shell:"fresh-1"}}
  ]},[a,c,o],expect.any(Function),expect.any(Function));
});
it("preselected bodies offset inward or outward by adjusting the uncommitted native preview",()=>{
  const a=target("stock","a","body"),b=target("other","a","body"),f=fixture([a,b]);
  f.tool.start("OffsetSolid","0.2","m");
  expect(f.stage).toHaveBeenCalledWith("OffsetSolid",{type:"offset_solids",members:[{body:"stock",signed_distance:.2},{body:"other",signed_distance:.2}]},[a,b],expect.any(Function),expect.any(Function));
  f.tool.text("-200mm");expect(f.stage).toHaveBeenCalledTimes(2);
  expect(f.stage).toHaveBeenLastCalledWith("OffsetSolid",{type:"offset_solids",members:[{body:"stock",signed_distance:-.2},{body:"other",signed_distance:-.2}]},[a,b],expect.any(Function),expect.any(Function));
});
it("Cap postselect requires one confirmation to stage all selected sheets; preselection directly stages",()=>{
  const f=fixture(),a=f.make("stock","a","body"),b=f.make("other","a","body");
  f.tool.start("Cap","","m");f.tool.pick([a,b],"add");expect(f.stage).not.toHaveBeenCalled();f.tool.finish();
  expect(f.stage).toHaveBeenCalledWith("Cap",{type:"cap_solids",members:[{body:"stock",face_prefix:"fresh-1"},{body:"other",face_prefix:"fresh-2"}]},[a,b],expect.any(Function),expect.any(Function));
  const pre=fixture([a]);pre.tool.start("Cap","","m");expect(pre.stage).toHaveBeenCalledOnce();
});
it("stale document and foreign picks cannot stage; Escape cancels the current native preview",()=>{
  const f=fixture();f.tool.start("Shell","","m");f.tool.pick([target("stock","a","subObject")],"add");expect(f.selection()).toEqual([]);
  const a=f.make("stock","a","subObject");f.tool.pick([a],"add");f.expire();f.tool.finish();expect(f.stage).not.toHaveBeenCalled();
  const pre=fixture([a]);pre.tool.start("Shell","200mm","m");pre.tool.cancel();expect(pre.cancelPreview).toHaveBeenCalledOnce();
});
