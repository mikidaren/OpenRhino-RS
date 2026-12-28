import {describe,expect,it,vi} from "vitest";
import {Group,Scene,Vector3,Raycaster} from "three";
import {createNativeTomoAiReviewEvidence} from "./nativeTomoAiReviewEvidence";
import {buildNativeReviewConflictOverlay} from "./nativeReviewConflictOverlay";
import {createViewportCameraRig} from "./useViewportCameraRig";
import {createPaneCameras} from "./cameraController";
import {createViewportSceneResources} from "./viewportSceneResources";
import {FOUR_PRESETS} from "./constants";
import type {KernelViewportV2Binding} from "./kernelReadDisplay";
import type {DesignConfirmationNotice} from "../components/NativeTomoAIDesignNotices";
const lease={documentId:"doc-a",revision:5};
const notice:DesignConfirmationNotice={kind:"source_design_conflict",source_sha256:"a".repeat(64),conflict:{level_id:"L2",examples:[
  {kind:"material_overlap",current:{bounds_mm:[[10000,20000,3000],[11000,22000,3300]]},accepted:{bounds_mm:[[10400,21200,2900],[11500,22500,3100]]}}
]}};
describe("Pinned native nominal evidence delivery",()=>{
  it("keeps both current/accepted boxes, avoids repeated builds on equal polling, locates only the actual receipt",()=>{
    const store=createNativeTomoAiReviewEvidence(),changed=vi.fn(),focus=vi.fn(()=>true);
    const stop=store.subscribe(changed),unregister=store.registerLocate(focus);
    store.publish("run-a",lease,[notice]);
    const first=store.read()!;expect(first.markers).toHaveLength(2);
    expect(focus).not.toHaveBeenCalled();
    store.publish("run-a",lease,JSON.parse(JSON.stringify([notice])));
    expect(store.read()).toBe(first);expect(changed).toHaveBeenCalledTimes(1);
    const scene=new Scene(),overlay=buildNativeReviewConflictOverlay(first.markers);scene.add(overlay.group);
    expect(scene.children[0].name).toBe("Nominal native review evidence (read-only)");
    expect(overlay.group.children.map(x=>x.name)).toEqual(["0:0:current","0:0:accepted"]);
    expect(new Raycaster(new Vector3(10.5,21,10),new Vector3(0,0,-1)).intersectObject(overlay.group,true)).toEqual([]);
    expect(store.locate("run-a",lease,first.markers[0])).toBe(true);
    expect(focus).toHaveBeenCalledWith(first,first.markers[0]);
    expect(store.locate("run-a",lease,{...first.markers[0],bounds:[[0,0,0],[1,1,1]]})).toBe(false);
    expect(store.locate("run-b",lease,first.markers[0])).toBe(false);
    expect(store.locate("run-a",{...lease,revision:6},first.markers[0])).toBe(false);
    overlay.dispose();expect(scene.children).toEqual([]);unregister();stop();
  });
  it("retires prior-run evidence on switch/revision and never focuses an empty receipt",()=>{
    const store=createNativeTomoAiReviewEvidence(),focus=vi.fn(()=>true);store.registerLocate(focus);
    store.publish("run-a",lease,[notice]);const marker=store.read()!.markers[0];
    store.clear("other");expect(store.read()?.runId).toBe("run-a");
    store.clearStale({...lease,documentId:"doc-b"});expect(store.read()).toBeUndefined();
    expect(store.locate("run-a",lease,marker)).toBe(false);
    store.publish("run-b",{...lease,revision:6},[notice]);
    store.clearStale({...lease,revision:6});expect(store.read()?.runId).toBe("run-b");
    store.publish("run-b",{...lease,revision:6},[]);expect(store.read()).toBeUndefined();expect(focus).not.toHaveBeenCalled();
  });
  it("fits the existing active camera on explicit locate, keeps other panes and modeling selection unchanged, records view Undo",()=>{
    const canvas=Object.assign(new EventTarget(),{style:{},clientWidth:1000,clientHeight:700,getRootNode:()=>new EventTarget()});
    const panes=createPaneCameras(canvas as unknown as HTMLElement,1000/700),resources=createViewportSceneResources();
    resources.canvasWrapRef.current=canvas as unknown as HTMLDivElement;resources.panesRef.current=panes;resources.modelRef.current=new Group() as never;
    const r=<T,>(current:T)=>({current});
    const binding=r({view:lease} as KernelViewportV2Binding),selected=r(["original-sentinel"]);
    const busy=r(false),rig=createViewportCameraRig(resources,{exactBinding:binding,selectedRef:selected,selectedCurveRef:r([]),layoutRef:r("4view"),
      activePaneRef:r("right"),cameraPresetRef:r("perspective"),isControlsBusy:()=>busy.current} as unknown as Parameters<typeof createViewportCameraRig>[1]);
    const store=createNativeTomoAiReviewEvidence();store.registerLocate(rig.fitReviewEvidence);
    const poses=()=>FOUR_PRESETS.map(k=>panes.get(k)!.controls.target.toArray());const before=poses();
    store.publish("run-a",lease,[notice]);expect(poses()).toEqual(before);
    const row=store.read()!.markers[0];
    expect(store.locate("run-a",lease,row)).toBe(true);
    FOUR_PRESETS.forEach((k,i)=>{if(k!=="right")expect(poses()[i]).toEqual(before[i]);});
    expect(panes.get("right")!.controls.target.x).toBeCloseTo(10.5);
    expect(panes.get("right")!.controls.target.y).toBeCloseTo(21);
    expect(panes.get("right")!.controls.target.z).toBeCloseTo(3.15);
    expect(selected.current).toEqual(["original-sentinel"]);
    expect(rig.history.undo(panes.get("right")!)).toBe(true);expect(poses()).toEqual(before);
    busy.current=true;expect(store.locate("run-a",lease,row)).toBe(false);
    busy.current=false;binding.current={view:{...lease,revision:6}} as KernelViewportV2Binding;
    expect(store.locate("run-a",lease,row)).toBe(false);expect(poses()).toEqual(before);
    panes.forEach(p=>p.controls.dispose());
  });
});
