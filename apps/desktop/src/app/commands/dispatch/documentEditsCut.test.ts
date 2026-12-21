import {expect,it,vi} from "vitest";
import {DocumentStore} from "../../documentStore";
import {routeDocumentEdits,type DocumentEditsPorts} from "./documentEdits";
import type {CurveData,TriMeshData} from "../../../types/blueprint";

function fixture(){
  const ref=<T,>(current:T)=>({current});
  const mesh={id:"mesh"} as TriMeshData, curve={id:"curve"} as CurveData;
  const stages:string[]=[];
  const ports={
    selectedMeshIdsRef:ref(["mesh"]),selectedCurveIdsRef:ref(["curve"]),
    hiddenMeshIdsRef:ref<string[]>([]),hiddenCurveIdsRef:ref<string[]>([]),
    lockedMeshIdsRef:ref<string[]>([]),lockedCurveIdsRef:ref<string[]>([]),
    sceneMeshesRef:ref([mesh]),sceneCurvesRef:ref([curve]),deletedMeshIdsRef:ref(["existing"]),
    layersRef:ref([]),groupEditCtxRef:ref(null),groupsRef:ref<DocumentEditsPorts["groupsRef"]["current"]>([]),
    blocksRef:ref([]),blockInstancesRef:ref([]),historyLinksRef:ref(new Map()),
    selectedLightIdRef:ref(null),selectedAnnotationIdRef:ref(null),
    refuseRectangleLegacyEdit:vi.fn(()=>false), canCutSceneObjects:vi.fn(()=>true),
    commit:vi.fn<DocumentEditsPorts["commit"]>(()=>{stages.push("commit");return true;}),
    clipboardCut:vi.fn(()=>{
      stages.push("stage");
      return ()=>{stages.push("publish");};
    }),log:vi.fn(),
  };
  const cut=()=>routeDocumentEdits(ports as unknown as DocumentEditsPorts,{name:"Cut"});
  return {ports,cut,stages,mesh,curve};
}

it("publishes a mixed object Cut only after a single successful full history commit",()=>{
  const f=fixture();f.cut();
  expect(f.stages).toEqual(["stage","commit","publish"]);
  expect(f.ports.clipboardCut).toHaveBeenCalledWith([f.mesh],[f.curve]);
  expect(f.ports.commit).toHaveBeenCalledTimes(1);
  expect(f.ports.commit).toHaveBeenCalledWith({
    sceneMeshes:[],sceneCurves:[],deletedMeshIds:["existing","mesh"],selectedMeshIds:[],selectedCurveIds:[],
  });
});

it("does not replace clipboard when the scene transaction rejects",()=>{
  const f=fixture();f.ports.commit.mockImplementation(()=>{f.stages.push("commit");return false;});
  f.cut();
  expect(f.stages).toEqual(["stage","commit"]);
  expect(f.ports.log).not.toHaveBeenCalled();
  expect(f.ports.sceneCurvesRef.current).toEqual([f.curve]);
});

it.each(["locked","stale","grouped","externally owned"])("rejects %s before staging or committing",reason=>{
  const f=fixture();
  if(reason==="locked")f.ports.lockedCurveIdsRef.current.push("curve");
  if(reason==="stale")f.ports.selectedMeshIdsRef.current.push("stale");
  if(reason==="grouped")f.ports.groupsRef.current.push({name:"Pair",ids:["mesh","curve"]});
  if(reason==="externally owned")f.ports.canCutSceneObjects.mockReturnValue(false);
  f.cut();
  expect(f.stages).toEqual([]);
  expect(f.ports.log.mock.calls[0]?.[0]).toBe("error");
});


it("restores both ordinary sources with one document Undo",()=>{
  const f=fixture(), store=new DocumentStore<null>(), capture=()=>null;
  const publish=()=>{};
  expect(store.commit({exactRegistry:null,sceneMeshes:[f.mesh],sceneCurves:[f.curve],
    selectedMeshIds:["mesh"],selectedCurveIds:["curve"]},capture,publish,"replace")).toBe(true);
  f.ports.commit.mockImplementation(patch=>store.commit(patch,capture,publish));
  f.cut();
  expect(store.getSnapshot().sceneMeshes).toEqual([]);
  expect(store.getSnapshot().sceneCurves).toEqual([]);
  expect(store.undo(capture,publish)).toBe(true);
  expect(store.getSnapshot().sceneMeshes.map(m=>m.id)).toEqual(["mesh"]);
  expect(store.getSnapshot().sceneCurves.map(c=>c.id)).toEqual(["curve"]);
  expect(store.undo(capture,publish)).toBe(false);
});
