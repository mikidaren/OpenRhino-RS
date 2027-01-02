import {useCallback,useLayoutEffect,useRef,type MutableRefObject,type Dispatch,type SetStateAction} from "react";
import {dispatchExactSelectionCommandV2} from "./exactSelectionCommandsV2";
import {readExactLayerHitsV2,selectExactLayerObjectsV2} from "./exactLayerSelectionV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {KernelReadDisplay,KernelViewportV2Binding} from "../viewport/kernelReadDisplay";
import type {SelectionFilterState} from "../components/SelectionFilterBar";

type Commands=Parameters<typeof dispatchExactSelectionCommandV2>[1];
type CandidateRead=(...args:[...Parameters<Commands["readCandidates"]>,scope?:"layer"])=>ReturnType<Commands["readCandidates"]>;
export type ExactRootSelectionReadRefV2=MutableRefObject<CandidateRead|undefined>;
type Ref<T>=Readonly<{current:T}>;

/** One stable command entry, with a live renderer registration owned by the
 * viewport. Do not retain a selection result across command invocations. */
export function useExactRootCommandV2(ports:Omit<Commands,"readCandidates">&{onApplied:()=>void}){
  const readExactRootSelectionRef=useRef<CandidateRead>();
  const live=useRef(ports);live.current=ports;
  const exactSelectionCommand=useCallback((name:string)=>{
    const p=live.current;
    return dispatchExactSelectionCommandV2(name,{...p,readCandidates:(filter,ids,purpose)=>readExactRootSelectionRef.current?.(filter,ids,purpose),
      log:(level,message)=>{if(level==="result")p.onApplied();p.log(level,message);}});
  },[]);
  const selectExactLayer=useCallback((view:KernelReadProjectionV2|undefined,ids:readonly string[])=>{
    const p=live.current;
    return selectExactLayerObjectsV2(view,ids,{...p,readCandidates:targets=>readExactRootSelectionRef.current?.("all",targets,undefined,"layer")});
  },[]);
  return {readExactRootSelectionRef,exactSelectionCommand,selectExactLayer};
}

/** The existing exact viewport clears legacy selection without touching model
 * history. Kept here so manual command selection and pointer selection share
 * the same callback and the workbench shell owns only registration. */
export function useClearLegacySelectionV2(clearLegacySubObjects:()=>void,
  selectedMeshIdsRef:MutableRefObject<string[]>,selectedCurveIdsRef:MutableRefObject<string[]>,
  setSelectedMeshIds:Dispatch<SetStateAction<string[]>>,setSelectedCurveIds:Dispatch<SetStateAction<string[]>>){
  return useCallback(()=>{
    clearLegacySubObjects();
    if(selectedMeshIdsRef.current.length)selectedMeshIdsRef.current=[];
    if(selectedCurveIdsRef.current.length)selectedCurveIdsRef.current=[];
    setSelectedMeshIds(ids=>ids.length?[]:ids);
    setSelectedCurveIds(ids=>ids.length?[]:ids);
  },[clearLegacySubObjects,selectedMeshIdsRef,selectedCurveIdsRef,setSelectedMeshIds,setSelectedCurveIds]);
}

/*
 * Canonical `passesSelectionFilter` lives in `./SelectionFilterBar`
 * (which App lazy-loads); it is mirrored here function-for-function so
 * this always-loaded chunk does not statically import the dock module
 * (that would defeat the lazy chunk and trip a Vite warning).
 */
export function passesSelectionFilter(
  kind: string,
  filter: SelectionFilterState | null | undefined,
): boolean {
  if (!filter || !filter.enabled) return true;
  const k = kind.trim().toLowerCase().replace(/[\s_]+/g, "-");
  if (k === "curve" || k === "curves") return filter.curves !== false;
  if (k === "surface" || k === "surfaces" || k === "srf" || k === "solid" || k === "brep" || k === "nurbs") {
    return filter.surfaces !== false;
  }
  if (k === "subd") return filter.subd !== false;
  if (k === "mesh" || k === "meshes") return filter.meshes !== false;
  if (
    k === "annotation" || k === "annotations" || k === "dimension" ||
    k === "dimensions" || k === "text" || k === "leader" || k === "hatch"
  ) {
    return filter.annotations !== false;
  }
  if (k === "light" || k === "lights") return filter.lights !== false;
  if (
    k === "subobject" || k === "subobjects" || k === "sub-object" ||
    k === "sub-objects" || k === "point" || k === "grip" || k === "face"
  ) {
    return filter.subObjects !== false;
  }
  return true;
}

type Registration=Readonly<{
  readExactRootSelectionRef?:ExactRootSelectionReadRefV2;
  kernelDisplayRef:Ref<KernelReadDisplay|null>;
  exactBinding:Ref<KernelViewportV2Binding|undefined>;
  mountRef:Ref<HTMLElement|null>;
  exactUi:Ref<{hiddenMeshIds:readonly string[];hiddenCurveIds:readonly string[]}>;
  lockedRef:Ref<readonly string[]>;
  lockedCurveRef:Ref<readonly string[]>;
  selectionFilterRef:Ref<SelectionFilterState|undefined>;
  passesSelectionFilter:(kind:string,filter:SelectionFilterState|undefined)=>boolean;
}>;

/** Register only a mounted and visible viewport: dynamic predicates also
 * prevent a prior selection surviving disposal, replacement or hiding. */
export function useExactRootSelectionRegistrationV2(ports:Registration){
  const live=useRef(ports);live.current=ports;
  useLayoutEffect(()=>{
    const ref=live.current.readExactRootSelectionRef;
    if(!ref)return;
    const read:NonNullable<typeof ref.current>=(filter,ids,purpose,scope)=>{
      const p=live.current,display=p.kernelDisplayRef.current,binding=p.exactBinding.current,mount=p.mountRef.current;
      const current=()=>!!display&&!!binding&&!!mount?.isConnected&&!!mount.clientWidth&&!!mount.clientHeight&&
        live.current.kernelDisplayRef.current===display&&live.current.exactBinding.current?.view===binding.view&&
        live.current.mountRef.current===mount&&getComputedStyle(mount).visibility!=="hidden";
      if(!display||!binding||!current())return;
      const subdIds=new Set<string>();
      for(const body of binding.view.caches)if(body.bodyClass==="subd")subdIds.add(body.bodyId);
      const allowBody=(id:string)=>current()&&!live.current.exactUi.current.hiddenMeshIds.includes(id)&&
        !live.current.lockedRef.current.includes(id)&&live.current.passesSelectionFilter(subdIds.has(id)?"subd":"surface",live.current.selectionFilterRef.current);
      const allowCurve=(id:string)=>current()&&!live.current.exactUi.current.hiddenCurveIds.includes(id)&&
        !live.current.lockedCurveRef.current.includes(id)&&live.current.passesSelectionFilter("curve",live.current.selectionFilterRef.current);
      const allowPoint=(id:string)=>current()&&!live.current.exactUi.current.hiddenCurveIds.includes(id)&&
        !live.current.lockedCurveRef.current.includes(id)&&live.current.passesSelectionFilter("point",live.current.selectionFilterRef.current);
      return {binding,result:scope==="layer"&&ids?readExactLayerHitsV2(display,binding,ids,allowBody,allowCurve,allowPoint):
        display.selectLooseRootsV2(binding,filter,allowBody,allowCurve,allowPoint,ids,purpose)};
    };
    ref.current=read;
    return ()=>{if(ref.current===read)ref.current=undefined;};
  },[ports.readExactRootSelectionRef]);
}
