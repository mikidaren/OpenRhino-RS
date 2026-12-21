import type {CurveData,InteractivePreview,InteractiveSessionState,TriMeshData} from "../types/blueprint";
import type {DocSnapshot,LayerState} from "./types";

export type ProtectedObjectCommand = "UnlockSelected" | "ShowSelected";
type Masks = Pick<DocSnapshot,"hiddenMeshIds"|"hiddenCurveIds"|"lockedMeshIds"|"lockedCurveIds">;
type Source = Masks & {
  meshes: readonly TriMeshData[];
  curves: readonly CurveData[];
  layers: readonly LayerState[];
};
export type ProtectedObjectReceipt = Readonly<{
  marker: object; kind:"mesh"|"curve"; id:string; source:TriMeshData|CurveData;
}>;
export type ProtectedObjectPreview = Readonly<{
  marker:object; meshes:readonly ProtectedObjectReceipt[]; curves:readonly ProtectedObjectReceipt[];
  selected:ReadonlySet<ProtectedObjectReceipt>;
}>;
export type ProtectedObjectPick = {
  marker:object; current():boolean; finish():void;
  accept(receipt: unknown, mode:"replace"|"add"|"remove"):void;
  preview():InteractivePreview|null;
};
type Ports = {
  read():Source; current():boolean;
  session():InteractiveSessionState|null;
  present(session:InteractiveSessionState|null):void;
  commit(patch:Partial<DocSnapshot>):boolean;
  report(kind:"info"|"result"|"error", message:string):void;
};

function candidates(name:ProtectedObjectCommand,source:Source,marker:object){
  const layers=(key:"layerHidden"|"layerLocked",kind:"meshIds"|"curveIds")=>
    new Set(source.layers.flatMap(layer=>layer[key]?.[kind]??[]));
  const hidden=name==="ShowSelected";
  const showMeshes=new Set(source.hiddenMeshIds),showCurves=new Set(source.hiddenCurveIds);
  const lockMeshes=new Set(source.lockedMeshIds),lockCurves=new Set(source.lockedCurveIds);
  const layerHiddenMesh=layers("layerHidden","meshIds"),layerHiddenCurve=layers("layerHidden","curveIds");
  const layerLockedMesh=layers("layerLocked","meshIds"),layerLockedCurve=layers("layerLocked","curveIds");
  const meshes:ProtectedObjectReceipt[]=source.meshes
    .filter(m=>!m.bakeSource&&m.indices.length>=3&&m.positions.length>=3&&!layerHiddenMesh.has(m.id)&&
      (hidden?showMeshes.has(m.id):lockMeshes.has(m.id)&&!showMeshes.has(m.id)&&!layerLockedMesh.has(m.id)))
    .map(m=>Object.freeze({marker,kind:"mesh",id:m.id,source:m}));
  const curves:ProtectedObjectReceipt[]=source.curves
    .filter(c=>c.id&&c.points.length>=2&&!layerHiddenCurve.has(c.id)&&
      (hidden?showCurves.has(c.id):lockCurves.has(c.id)&&!showCurves.has(c.id)&&!layerLockedCurve.has(c.id)))
    .map(c=>Object.freeze({marker,kind:"curve",id:c.id!,source:c}));
  const all=[...meshes,...curves];
  // A mixed or duplicated identifier cannot authenticate a specific source.
  if(new Set(all.map(r=>r.id)).size!==all.length ||
      all.length>2000 || meshes.reduce((n,r)=>n+(r.source as TriMeshData).indices.length,0)>600_000 ||
      curves.reduce((n,r)=>n+(r.source as CurveData).points.length,0)>100_000) return undefined;
  return {meshes,curves};
}

export type ProtectedSelectionSessionPorts=Pick<Ports,"current"|"session"|"present"|"report">;
type ProtectedCandidates=Pick<ProtectedObjectPreview,"marker"|"meshes"|"curves">;
/** Shared restricted pointer/preview lease. The ordinary and exact hosts
 * own their own authoring paths; a preview receipt is never an edit payload. */
export function startProtectedSelection(name:ProtectedObjectCommand,eligible:ProtectedCandidates,ports:ProtectedSelectionSessionPorts,
    apply:(chosen:readonly ProtectedObjectReceipt[],close:()=>void)=>void){
  if(!ports.current()||ports.session()){ports.report("info",name+": finish the active command first. No state changed.");return;}
  if(!eligible.meshes.length&&!eligible.curves.length){
    ports.report("info",name+": no eligible independent objects within this viewport selection scope.");return;
  }
  const {marker}=eligible, candidatesSet=new Set<unknown>([...eligible.meshes,...eligible.curves]);
  const picks=new Set<ProtectedObjectReceipt>();
  const meshes=eligible.meshes.map(r=>r.source as TriMeshData);
  const curves=eligible.curves.map(r=>r.source as CurveData);
  function present(){
    const prompt=name+": click "+(name==="ShowSelected"?"hidden":"locked")+
      " objects; Shift adds, Ctrl removes. Enter confirms, Esc cancels. Selected: "+picks.size+".";
    const selected=new Set(picks);
    const preview:InteractivePreview={meshes,curves,markers:[],guideLines:[],protectedObjects:{...eligible,selected}};
    const current=()=>ports.current()&&ports.session()===mode;
    const mode:InteractiveSessionState={commandName:name,prompt,stepIndex:0,pickedPoints:[],options:{},selectedTargetIds:[],
      canFinishWithEnter:true,pickConstraint:{kind:"cplane"},protectedObjectPick:{
        marker,current,
        preview:()=>current()?preview:null,
        accept(receipt,selectionMode){
          if(!current()||receipt!==undefined&&!candidatesSet.has(receipt))return;
          if(selectionMode==="replace")picks.clear();
          if(receipt){
            if(selectionMode==="remove")picks.delete(receipt as ProtectedObjectReceipt);
            else picks.add(receipt as ProtectedObjectReceipt);
          }
          present();
        },
        finish(){
          if(!current())return;
          if(!picks.size){ports.report("info",name+": select at least one eligible object.");return;}
          apply([...picks],()=>{if(ports.session()===mode)ports.present(null);});
        },
      }};
    ports.present(mode);
  }
  present();
}

export function startProtectedObjectPick(name:ProtectedObjectCommand,ports:Ports){
  if(!ports.current()||ports.session()){ports.report("info",name+": finish the active command first. No state changed.");return;}
  const marker={},source=ports.read(),eligible=candidates(name,source,marker);
  if(!eligible){ports.report("info",name+": no eligible independent objects within this viewport selection scope.");return;}
  startProtectedSelection(name,{marker,...eligible},ports,(chosen,close)=>{
    const latest=ports.read(),live=candidates(name,latest,marker);
    if(!live||chosen.some(r=>!live[r.kind==="mesh"?"meshes":"curves"].some(x=>x.source===r.source&&x.id===r.id))){
      close();ports.report("info",name+": selection expired. No state changed.");return;
    }
    const meshIds=new Set(chosen.filter(item=>item.kind==="mesh").map(item=>item.id));
    const curveIds=new Set(chosen.filter(item=>item.kind==="curve").map(item=>item.id));
    const hide=name==="ShowSelected";
    const patch=hide?{hiddenMeshIds:latest.hiddenMeshIds.filter(id=>!meshIds.has(id)),
      hiddenCurveIds:latest.hiddenCurveIds.filter(id=>!curveIds.has(id))}
      :{lockedMeshIds:latest.lockedMeshIds.filter(id=>!meshIds.has(id)),
        lockedCurveIds:latest.lockedCurveIds.filter(id=>!curveIds.has(id))};
    if(!ports.commit(patch))return;
    close();
    ports.report("result",name+": "+chosen.length+" object(s) "+(hide?"shown":"unlocked")+".");
  });
}
