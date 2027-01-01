import * as T from "three";
import {describe,expect,it} from "vitest";
import type {EvaluationResult,TriMeshData} from "../types/blueprint";
import {blueprintOpaquePreviewBatch} from "./blueprintOpaquePreviewBatch";
import {CurveDisplayPrefix} from "./curveDisplayPrefix";
import {ExactMeshPass} from "./exactMeshPass";
import {idleCurveSelectionStamp} from "./idleCurveSelection";
import {selectionUpdater,type MeshRecord} from "./materials";
import {MultiViewModel} from "./multiViewModel";
import {createRectangleRegionPickReceipts} from "./rectangleRegionPickReceipt";
import {syncModelGeometry} from "./sceneSync";

const ref=<T,>(current:T)=>({current});
const mesh=(id:string,z:number):TriMeshData=>({id,name:id,layer:"Default",color:[100,120,170],
  positions:[[0,0,z],[1,0,z],[0,1,z]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
  edges:[[0,0,z],[1,0,z],[1,0,z],[0,1,z],[0,1,z],[0,0,z]]});

describe("viewport Blueprint preview registration",()=>{
  it("batches only certified detached locked preview fills while original CAD pick locks are unchanged",()=>{
    const model=new MultiViewModel(),camera=new T.PerspectiveCamera();
    const preview=Array.from({length:128},(_,i)=>mesh("gh-preview::roof::geometry::item:"+i,i/16));
    const unproven=mesh("gh-preview::not-a-published-pin",32);
    const authored=mesh("locked-authored",31);
    const dimmed=preview[127];
    const locked=new Set([...preview,unproven,authored].map(m=>m.id));
    const result:EvaluationResult={meshes:[...preview,unproven],curves:[],diagnostics:[],timings:[],
      total_duration_ms:0,freecad_sync_requested:false,exactBlueprint:{complete:true,pins:[],
        visuals:preview.map(m=>({entityId:m.id,node:"roof",port:"geometry"}))}};
    const records=ref<MeshRecord[]>([]), rectangle=ref(createRectangleRegionPickReceipts<T.Mesh>());
    syncModelGeometry({
      modelRef:ref(model), result, extraMeshes:[authored],extraCurves:[],hiddenMeshIds:[],hiddenCurveIds:[],
      lockedMeshIds:[...locked],lockedCurveIds:[],dimmedMeshIds:[dimmed.id],displayMode:"shaded",
      curveDisplay:new CurveDisplayPrefix(),exactMeshPass:new ExactMeshPass(),
      staticOrbitKey:ref(undefined),subObjectDragRef:ref({edit:null}),faceMask:ref(null),
      gumballDraggingRef:ref(false),gumballSnapshotRef:ref(null),optionsRef:ref(null),archPropsMapRef:ref(null),
      recordsRef:records,rectangleHitReceipts:rectangle,denseOrbit:ref(null),previewOrbit:ref(null),
      idleMeshIds:ref(undefined),sunOrbitModel:ref(false),curveRecordsRef:ref([]),pickCurvesRef:ref([]),
      appliedIdleCurveSelection:ref(null),updateMeshSelection:ref(null),updateCurveSelection:ref(null),
      selectedRef:ref([]),selectedCurveRef:ref([]),selectionUpdater,idleCurveSelectionStamp,applyClippingToModel:()=>{},
    });
    expect(records.current).toHaveLength(130);
    const [first]=records.current;
    const before=model.children, originalMaterial=first.object.material;
    const denied=()=>rectangle.current.front([{object:first.object,faceIndex:0}],id=>result.meshes.find(m=>m.id===id),id=>locked.has(id));
    expect(denied()).toEqual({kind:"denied"});
    blueprintOpaquePreviewBatch(model).draw(camera,true,()=>{
      expect(first.object.layers.mask).toBe(0);
      const proxy=model.children.find(o=>o.name==="blueprint-opaque-preview-fill");
      expect(proxy).toBeInstanceOf(T.Mesh);
      expect((proxy as T.Mesh).material).toBe(originalMaterial);
      for(const id of [unproven.id,authored.id,dimmed.id])
        expect(records.current.find(r=>r.id===id)?.object.layers.mask).toBe(1);
      expect(denied()).toEqual({kind:"denied"});
    });
    expect(model.children).toBe(before);
    expect(records.current.every(r=>r.object.layers.mask===1)).toBe(true);
    expect(denied()).toEqual({kind:"denied"});
  });
});
