import {describe,expect,it,vi} from "vitest";
import {BoxGeometry,Mesh,MeshBasicMaterial,PerspectiveCamera} from "three";
import type {TriMeshData,EvaluationResult} from "../types/blueprint";
import {stageBlueprintPreview,shouldStageBlueprintPreview,publishBlueprintSnapCandidates} from "./blueprintPreviewPublication";
import {packPreviewSnapMeshes,unpackPreviewSnapMeshes,packPreviewSnapReply,unpackPreviewSnapReply} from "./blueprintPreviewSnapWire";
import {buildSnapCandidates} from "./osnap";
import {movePreparedSnapPointIndex,adoptPreparedSnapPointIndex,visitSnapPointAperture} from "./snapPointIndex";
import type {MeshRecord} from "./materials";
import {MultiViewModel} from "./multiViewModel";

function meshes(count:number):TriMeshData[] {
  return Array.from({length:count},(_,i)=>({id:"id"+i,name:"native",layer:"Default",color:[214,92,92],positions:[[i,0,0],[i+1,0,0],[i,1,0]],indices:[0,1,2],normals:[[0,0,1],[0,0,1],[0,0,1]],edges:[[i,0,0],[i+1,0,0]]}));
}
function runFixture(count=6305){
  const input=meshes(count), calls: Array<()=>void>=[], pending=new Map<number,()=>void>();let seq=0, time=0;
  const schedule=(fn:()=>void)=>{pending.set(++seq,fn); calls.push(fn);return seq;};
  const unschedule=(id:number)=>{pending.delete(id)};
  const step=()=>{const it=pending.entries().next().value as [number,()=>void]|undefined;if(!it)return false;pending.delete(it[0]);it[1]();return true;};
  const flush=()=>{while(step());};
  const build=vi.fn((root:MultiViewModel,_mesh:TriMeshData,index:number)=>{
    const object=new Mesh(new BoxGeometry(),new MeshBasicMaterial());object.userData.meshIndex=index;root.add(object);time+=1;
    return {object} as unknown as MeshRecord;
  });
  const worker={onmessage:null as any,onerror:null as any,onmessageerror:null as any,terminate:vi.fn(),postMessage:vi.fn()};
  const spawn=vi.fn(()=>worker as unknown as Worker), publish=vi.fn();
  const args={meshes:input,hidden:new Set<string>(),removed:[],build,publish,spawn,schedule,unschedule,clock:()=>time};
  const respond=()=>{
    const w=worker.postMessage.mock.calls[0][0],points=buildSnapCandidates(unpackPreviewSnapMeshes(w),[],new Set());
    worker.onmessage({data:packPreviewSnapReply(points,movePreparedSnapPointIndex(points))});
  };
  return {input,calls,build,worker,spawn,publish,step,flush,args,respond};
}
describe("large native Blueprint publication",()=>{
  it("retains all 6305 records, flushes bounded slices, and publishes only after exact worker reply",()=>{
    const f=runFixture();stageBlueprintPreview(f.args);
    f.step();expect(f.build.mock.calls.length).toBeLessThan(96);expect(f.publish).not.toHaveBeenCalled();
    f.flush();expect(f.build).toHaveBeenCalledTimes(6305);expect(f.publish).not.toHaveBeenCalled();
    f.respond();const stage=f.publish.mock.calls[0][0];
    expect(stage.records.size).toBe(6305);expect(stage.root.children.length).toBe(6305);
    expect([...stage.records.keys()]).toEqual(f.input.map((_,i)=>i));
    expect(stage.points).toEqual(buildSnapCandidates(f.input,[],new Set()));
    expect(f.publish).toHaveBeenCalledTimes(1);
  });
  it("skips snap Worker entirely with Osnap off, preserving all geometry",()=>{
    const f=runFixture(512);stageBlueprintPreview({...f.args,prepareSnaps:false});
    f.flush();expect(f.spawn).not.toHaveBeenCalled();expect(f.publish.mock.calls[0][0].records.size).toBe(512);
    expect(f.publish.mock.calls[0][0].points).toEqual([]);
  });
  it("cancels stale staging without publishing it after late reply; old resources retired",()=>{
    const f=runFixture(512);const cancel=stageBlueprintPreview(f.args);f.step();
    const record=f.build.mock.results[0].value,dispose=vi.spyOn(record.object.geometry,"dispose");
    const respond=f.worker.onmessage;const original=f.worker.postMessage.mock.calls[0][0];
    cancel();const points=buildSnapCandidates(unpackPreviewSnapMeshes(original),[],new Set());
    respond({data:packPreviewSnapReply(points,movePreparedSnapPointIndex(points))});f.flush();
    expect(f.worker.terminate).toHaveBeenCalledTimes(1);expect(f.publish).not.toHaveBeenCalled();expect(dispose).toHaveBeenCalledTimes(1);
  });
  it("packs exact Float64 positions, no false snapping on hidden objects, retains original output order and index",()=>{
    const m=meshes(30);m[0].positions[0]=[1e8+0.00000003,-1e-11,0];
    const hidden=new Set([m[3].id]);
    const want=buildSnapCandidates(m,[],hidden);
    const wire=packPreviewSnapMeshes(m,hidden), got=buildSnapCandidates(unpackPreviewSnapMeshes(wire),[],new Set());
    expect(got).toEqual(want);
    const reply=packPreviewSnapReply(got,movePreparedSnapPointIndex(got)), received=unpackPreviewSnapReply(reply)!;
    expect(received).toEqual(want);expect(adoptPreparedSnapPointIndex(received,reply.index)).toBe(true);
    const camera=new PerspectiveCamera(60,1,0.1,100);camera.position.set(8,4,30);camera.lookAt(8,0,0);camera.updateMatrixWorld();
    const viewport={left:0,top:0,width:400,height:400};
    for(const [x,y] of [[200,200],[25,300],[320,80]]){
      const old:unknown[]=[],next:unknown[]=[];
      visitSnapPointAperture(want,camera,viewport,x,y,60,c=>old.push(c));
      visitSnapPointAperture(received,camera,viewport,x,y,60,c=>next.push(c));
      expect(next).toEqual(old);
    }
  });
  it("makes Worker failure visible and releases staged data instead of synchronously retrying",()=>{
    const f=runFixture(512),failed=vi.fn();stageBlueprintPreview({...f.args,failed});f.step();
    const object=f.build.mock.results[0].value.object,dispose=vi.spyOn(object.geometry,"dispose");
    f.worker.onerror({message:"transport lost"});f.flush();
    expect(failed).toHaveBeenCalledWith("transport lost");expect(f.publish).not.toHaveBeenCalled();expect(dispose).toHaveBeenCalledTimes(1);
  });
  it("keeps small, mixed and non-blueprint scenes on their existing path",()=>{
    const r={meshes:meshes(6305),curves:[],exactBlueprint:{complete:true,pins:[]}} as unknown as EvaluationResult;
    expect(shouldStageBlueprintPreview(r,[],[],undefined)).toBe(true);
    expect(shouldStageBlueprintPreview({...r,meshes:meshes(511)},[],[],undefined)).toBe(false);
    expect(shouldStageBlueprintPreview(r,[{}],[],undefined)).toBe(false);
    expect(shouldStageBlueprintPreview({...r,exactBlueprint:undefined},[],[],undefined)).toBe(false);
  });
});

// Same resident stage is deliberately reused through three real candidate lifecycles.
it("enables/disables complete snap candidates without disposing or rebuilding 6305 published bodies",()=>{
  const f=runFixture();stageBlueprintPreview({...f.args,prepareSnaps:false});f.flush();
  const stage=f.publish.mock.calls[0][0],residents=[...stage.root.children],records=[...stage.records.values()];
  const disposals=records.map(r=>vi.spyOn(r.object.geometry,"dispose"));
  const snapCandidatesRef={current:stage.points},snapSegmentsRef={current:[]},ready=vi.fn();
  const route=(enabled:boolean)=>publishBlueprintSnapCandidates({enabled,meshes:f.input,hidden:new Set(),snapCandidatesRef,snapSegmentsRef,ready,spawn:f.spawn});
  route(false);expect(f.spawn).not.toHaveBeenCalled();expect(snapCandidatesRef.current).toEqual([]);
  const cancel=route(true);expect(f.spawn).toHaveBeenCalledTimes(1);expect(snapCandidatesRef.current).toEqual([]);
  f.respond();
  expect(snapCandidatesRef.current).toEqual(buildSnapCandidates(f.input,[],new Set()));
  cancel();route(false);expect(f.spawn).toHaveBeenCalledTimes(1);expect(snapCandidatesRef.current).toEqual([]);
  const restart=route(true);const stale=f.worker.onmessage;const data=f.worker.postMessage.mock.calls[f.worker.postMessage.mock.calls.length-1][0];
  restart();route(false);const points=buildSnapCandidates(unpackPreviewSnapMeshes(data),[],new Set());
  stale({data:packPreviewSnapReply(points,movePreparedSnapPointIndex(points))});
  expect(snapCandidatesRef.current).toEqual([]);expect(f.spawn).toHaveBeenCalledTimes(2);
  expect(f.build).toHaveBeenCalledTimes(6305);expect(f.publish).toHaveBeenCalledTimes(1);
  for(let i=0;i<residents.length;i++){expect(stage.root.children[i]).toBe(residents[i]);expect(stage.records.get(i)).toBe(records[i]);expect(disposals[i]).not.toHaveBeenCalled();}
});

it("a changed native graph cancels old snap authority and publishes only its exact visible candidate order",()=>{
  const old=runFixture(512),next=runFixture(512);next.input[0].positions[0]=[12345.123456789,-22,8];
  const snapCandidatesRef={current:[] as ReturnType<typeof buildSnapCandidates>},snapSegmentsRef={current:[]},ready=vi.fn();
  const args={enabled:true,snapCandidatesRef,snapSegmentsRef,ready};
  const cancel=publishBlueprintSnapCandidates({...args,meshes:old.input,hidden:new Set(),spawn:old.spawn});
  const oldReply=old.worker.onmessage,oldMessage=old.worker.postMessage.mock.calls[0][0];
  cancel();
  const hidden=new Set([next.input[3].id]);publishBlueprintSnapCandidates({...args,meshes:next.input,hidden,spawn:next.spawn});
  const stale=buildSnapCandidates(unpackPreviewSnapMeshes(oldMessage),[],new Set());
  oldReply({data:packPreviewSnapReply(stale,movePreparedSnapPointIndex(stale))});
  expect(snapCandidatesRef.current).toEqual([]);expect(ready).not.toHaveBeenCalled();
  next.respond();expect(snapCandidatesRef.current).toEqual(buildSnapCandidates(next.input,[],hidden));
  expect(ready).toHaveBeenCalledTimes(1);expect(old.worker.terminate).toHaveBeenCalledTimes(1);
});
