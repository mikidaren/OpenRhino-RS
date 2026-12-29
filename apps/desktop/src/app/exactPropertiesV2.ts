import type {CurveData,InteractiveSessionState} from "../types/blueprint";
import {exactTransformGhostV2} from "./exactTransformGhostV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {
  startProtectedSelection,type ProtectedObjectCommand,type ProtectedObjectReceipt,type ProtectedSelectionSessionPorts,
} from "./protectedObjectPick";
import {namedLayerTarget} from "./rhino/currentLayerMove";

const commands=["Lock","Unlock","UnlockAll","UnlockSelected","Hide","Show","ShowSelected","ChangeLayer","ChangeToCurrentLayer"] as const;
export type ExactPropertyCommandV2=typeof commands[number];
export const isExactPropertyCommandV2=(name:string):name is ExactPropertyCommandV2=>commands.some(command=>command===name);
export const exactPropertyLayerNameV2=(raw:string)=>namedLayerTarget(raw,[])?.name;
type Graph=Extract<KernelReadProjectionV2["documentGraph"],{status:"ready"}>;
type Layer=Graph["layers"][number];
type Row=Graph["objects"][number]|Graph["instances"][number];
type PropertyEdit=
  | {type:"set_locked";target:string;locked:boolean}
  | {type:"set_visibility";target:string;visible:boolean}
  | {type:"change_layer";target:string;layer:string};
type PropertyPlan={edit:{kind:"properties";edit:PropertyEdit[]}}|{error:string};
type PropertyContext={
  graph:Graph;selectedIds?:readonly string[];activeLayer?:string;protectedIds?:readonly string[];
};

const fold=(value:string)=>value.trim().toLowerCase();
const findLayer=(graph:Graph,key:string|undefined):Layer|undefined=>{
  if(!key||!key.trim())return;
  const byId=graph.layers.find(layer=>layer.id===key);
  if(byId)return byId;
  const matches=graph.layers.filter(layer=>fold(layer.name)===fold(key));
  return matches.length===1?matches[0]:undefined;
};

/** Read the same inherited visibility and lock semantics as the native graph.
 * Changing an object mode must never rewrite a layer override. */
function layerState(layers:ReadonlyMap<string,Layer>,id:string){
  const seen=new Set<string>();
  let visible=true,locked=false;
  let key:string|null=id;
  while(key!==null){
    const layer=layers.get(key);
    if(!layer||seen.has(key)||seen.size>=65)return;
    seen.add(key);visible&&=layer.visible;locked||=layer.locked;key=layer.parent;
  }
  return {visible,locked};
}

function canRestore(name:ProtectedObjectCommand,row:Row,layers:ReadonlyMap<string,Layer>){
  const inherited=layerState(layers,row.layer);
  return !!inherited?.visible&&row.owner.kind==="model"&&
    (name==="ShowSelected"?row.mode==="hidden":row.mode==="locked"&&!inherited.locked);
}

/** All IDs here are already validated native document rows, not render IDs.
 * A property transaction is bounded and must change the entire intended set
 * or fail while the document is still untouched. */
export function prepareExactPropertiesV2(name:ExactPropertyCommandV2,raw:string,{graph,selectedIds,activeLayer,protectedIds}:PropertyContext):PropertyPlan{
  const fail=(error:string)=>({error});
  if(name!=="ChangeLayer"&&raw.trim())return fail("This command does not take object IDs or text arguments.");
  const editable=[...graph.objects,...graph.instances].filter(row=>row.owner.kind==="model");
  const rows=new Map(editable.map(row=>[row.id,row]));
  const layers=new Map(graph.layers.map(layer=>[layer.id,layer]));
  const selected=(ids:readonly string[]|undefined)=>{
    if(!ids?.length||ids.length>256||new Set(ids).size!==ids.length)return;
    const all=ids.map(id=>rows.get(id));
    return all.every((row):row is Row=>!!row)?all:undefined;
  };
  let edits:PropertyEdit[];
  if(name==="Unlock"||name==="UnlockAll"||name==="Show"){
    edits=editable.filter(row=>row.mode===(name==="Show"?"hidden":"locked")).map(({id})=>name==="Show"
      ?{type:"set_visibility",target:id,visible:true}:{type:"set_locked",target:id,locked:false});
  }else if(name==="UnlockSelected"||name==="ShowSelected"){
    const targets=selected(protectedIds);
    if(!targets||!targets.every(row=>canRestore(name,row,layers)))return fail("Select eligible protected objects using the viewport.");
    edits=targets.map(({id})=>name==="ShowSelected"
      ?{type:"set_visibility",target:id,visible:true}:{type:"set_locked",target:id,locked:false});
  }else{
    const targets=selected(selectedIds);
    if(!targets)return fail("Select one or more current whole exact objects.");
    for(const row of targets){
      const state=layerState(layers,row.layer);
      if(row.mode!=="normal"||!state?.visible||state.locked)return fail("The selection includes a hidden or locked object or layer.");
    }
    if(name==="Lock")edits=targets.map(({id})=>({type:"set_locked",target:id,locked:true}));
    else if(name==="Hide")edits=targets.map(({id})=>({type:"set_visibility",target:id,visible:false}));
    else{
      const target=findLayer(graph,name==="ChangeLayer"?exactPropertyLayerNameV2(raw):activeLayer);
      const state=target&&layerState(layers,target.id);
      if(!target||!state?.visible||state.locked)return fail("Specify a unique visible, unlocked target layer.");
      edits=targets.filter(row=>row.layer!==target.id).map(({id})=>({type:"change_layer",target:id,layer:target.id}));
    }
  }
  if(!edits.length)return fail("No object properties need to change; layer overrides remain unchanged.");
  if(edits.length>256)return fail("This operation exceeds the native single-edit limit of 256 objects; no partial edit was made.");
  return {edit:{kind:"properties",edit:edits}};
}

/** Layer controls use a separate native edit family and never change modes on
 * the objects underneath. The renderer resolves effective state on readback. */
export function prepareExactLayerStateV2(graph:Graph,layerIdOrName:string,mode:"visibility"|"locked",value:boolean){
  const layer=findLayer(graph,layerIdOrName);
  if(!layer)return {error:"The layer is no longer uniquely available."} as const;
  if((mode==="visibility"?layer.visible:layer.locked)===value)return {error:"The layer already has that state."} as const;
  return {edit:{kind:"layer",edit:mode==="visibility"
    ?[{kind:"set_visibility",id:layer.id,visible:value}]:[{kind:"set_locked",id:layer.id,locked:value}]}} as const;
}

type PostSelectName=Extract<ExactPropertyCommandV2,"Lock"|"Hide"|"ChangeLayer"|"ChangeToCurrentLayer">;
export function startExactPropertyPostSelectV2(name:PostSelectName,ports:ProtectedSelectionSessionPorts&{
  hasSelection():boolean;apply():void;
}){
  if(!ports.current()||ports.session())return false;
  const current=()=>ports.current()&&ports.session()===mode;
  const mode:InteractiveSessionState={commandName:name,stepIndex:0,pickedPoints:[],options:{__selecting:"Yes"},selectedTargetIds:[],
    canFinishWithEnter:true,pickConstraint:{kind:"cplane"},prompt:name+": select exact objects, then press Enter.",
    exactTransformPostSelect:current,exactDocumentFinish(){
      if(!current())return;
      if(!ports.hasSelection()){ports.report("info",name+": select at least one whole exact object.");return;}
      ports.present(null);ports.apply();
    }};
  ports.present(mode);
  return true;
}

/** The temporary protected overlay only carries validated display samples.
 * It cannot replace or mutate the authored native entities. */
export function startExactProtectedPropertyPickV2(name:ProtectedObjectCommand,view:KernelReadProjectionV2,
    ports:ProtectedSelectionSessionPorts&{apply(ids:readonly string[]):void}){
  if(!ports.current()||ports.session()){
    ports.report("info",name+": finish the active command first. No state changed.");return;
  }
  const marker={},graph=view.documentGraph,meshes:ProtectedObjectReceipt[]=[],curves:ProtectedObjectReceipt[]=[];
  if(graph?.status==="ready"){
    const layers=new Map(graph.layers.map(layer=>[layer.id,layer]));
    const bodies=new Map(view.caches.map(row=>[row.bodyId,row]));
    const lines=new Map(view.curveCaches?.map(row=>[row.entityId,row]));
    const candidates=graph.objects.filter(row=>canRestore(name,row,layers));
    const instanceCandidates=graph.instances.filter(row=>row.owner.kind==="model"&&canRestore(name,row,layers));
    const defMap=new Map(graph.definitions.map(d=>[d.id,d]));
    const defViews=new Map(graph.definitionViews.map(v=>[v.objectId,v.cache]));
    const objMap=new Map(graph.objects.map(o=>[o.id,o]));
    const instMap=new Map(graph.instances.map(i=>[i.id,i]));
    type Mat4=readonly (readonly number[])[];
    const mulMat4=(a:Mat4,b:Mat4):Mat4=>Array.from({length:4},(_,r)=>
      Array.from({length:4},(_,c)=>a[r]![0]!*b[0]![c]!+a[r]![1]!*b[1]![c]!+a[r]![2]!*b[2]![c]!+a[r]![3]!*b[3]![c]!));
    const expanded: { instId: string; m: Mat4; cache: Graph["definitionViews"][number]["cache"] }[] = [];
    const expandInst = (instId: string, defId: string, m: Mat4, path: Set<string>) => {
      if (path.size >= 64 || path.has(defId)) return;
      const def = defMap.get(defId); if (!def) return;
      const nextPath = new Set(path); nextPath.add(defId);
      for (const memberId of def.members) {
        const obj = objMap.get(memberId);
        if (obj) {
          const cache = defViews.get(obj.id);
          if (cache && !("point" in cache)) expanded.push({ instId, m, cache });
          continue;
        }
        const child = instMap.get(memberId);
        if (child?.metre_transform?.length === 4) {
          expandInst(instId, child.definition, mulMat4(m, child.metre_transform), nextPath);
        }
      }
    };
    for (const inst of instanceCandidates) {
      if (inst.metre_transform?.length === 4) expandInst(inst.id, inst.definition, inst.metre_transform, new Set());
    }
    const instIndices = expanded.reduce((n, row) => n + ("bodyId" in row.cache ? row.cache.indices.length : 0), 0);
    const instCurvePts = expanded.reduce((n, row) => n + ("bodyId" in row.cache || "point" in row.cache ? 0 : row.cache.positions.length), 0);
    if(candidates.length+instanceCandidates.length>2000||
      candidates.reduce((n,row)=>n+(bodies.get(row.entityId)?.indices.length??0),0)+instIndices>600_000||
      candidates.reduce((n,row)=>n+(lines.get(row.entityId)?.positions.length??0),0)+instCurvePts>100_000){
      ports.report("info",name+": the protected viewport preview exceeds its drawing limit.");return;
    }
    for(const row of candidates){
      const body=bodies.get(row.entityId),curve=lines.get(row.entityId);
      if(body){
        const source={...exactTransformGhostV2(body),id:row.id};
        meshes.push(Object.freeze({marker,kind:"mesh",id:row.id,source}));
      }else if(curve){
        const {origin,x_axis:x,y_axis:y,normal:z}=curve.placement;
        const points=curve.positions.map(([a,b,c])=>({
          x:origin.x+a*x.x+b*y.x+c*z.x,y:origin.y+a*x.y+b*y.y+c*z.y,z:origin.z+a*x.z+b*y.z+c*z.z}));
        const source:CurveData={id:row.id,kind:curve.representation==="line"?"Line":"Polyline",closed:false,points};
        curves.push(Object.freeze({marker,kind:"curve",id:row.id,source}));
      }
    }
    const mulMat=(m:Mat4,p:readonly [number,number,number]):[number,number,number]=>[
      m[0]![0]!*p[0]+m[0]![1]!*p[1]+m[0]![2]!*p[2]+m[0]![3]!,
      m[1]![0]!*p[0]+m[1]![1]!*p[1]+m[1]![2]!*p[2]+m[1]![3]!,
      m[2]![0]!*p[0]+m[2]![1]!*p[1]+m[2]![2]!*p[2]+m[2]![3]!,
    ];
    const normalMat=(m:Mat4):(n:readonly [number,number,number])=>[number,number,number]=>{
      const a=m[0]![0]!,b=m[0]![1]!,c=m[0]![2]!,d=m[1]![0]!,e=m[1]![1]!,f=m[1]![2]!,g=m[2]![0]!,h=m[2]![1]!,k=m[2]![2]!;
      const c00=e*k-f*h,c01=f*g-d*k,c02=d*h-e*g;
      const c10=c*h-b*k,c11=a*k-c*g,c12=b*g-a*h;
      const c20=b*f-c*e,c21=c*d-a*f,c22=a*e-b*d;
      const det=a*c00+b*c01+c*c02;
      if(Math.abs(det)<1e-18)return n=>[n[0],n[1],n[2]];
      const s=det<0?-1:1;
      return n=>{
        const nx=s*(c00*n[0]+c01*n[1]+c02*n[2]);
        const ny=s*(c10*n[0]+c11*n[1]+c12*n[2]);
        const nz=s*(c20*n[0]+c21*n[1]+c22*n[2]);
        const len=Math.hypot(nx,ny,nz);
        return len>1e-12?[nx/len,ny/len,nz/len]:[n[0],n[1],n[2]];
      };
    };
    for(const {instId,m,cache} of expanded){
      if("bodyId" in cache){
        const base=exactTransformGhostV2(cache);
        const xformN=normalMat(m);
        const source={...base,id:instId,positions:base.positions.map(p=>mulMat(m,p)),normals:base.normals.map(xformN),edges:base.edges.map(p=>mulMat(m,p))};
        meshes.push(Object.freeze({marker,kind:"mesh",id:instId,source}));
      }else if(!("point" in cache)){
        const {origin,x_axis:x,y_axis:y,normal:z}=cache.placement;
        const points=cache.positions.map(([a,b,c])=>{
          const w=mulMat(m,[origin.x+a*x.x+b*y.x+c*z.x,origin.y+a*x.y+b*y.y+c*z.y,origin.z+a*x.z+b*y.z+c*z.z]);
          return {x:w[0],y:w[1],z:w[2]};
        });
        const source:CurveData={id:instId,kind:cache.representation==="line"?"Line":"Polyline",closed:false,points};
        curves.push(Object.freeze({marker,kind:"curve",id:instId,source}));
      }
    }
  }
  startProtectedSelection(name,{marker,meshes,curves},ports,(chosen,close)=>{
    if(chosen.length>256){ports.report("info",name+": choose at most 256 objects for one native edit.");return;}
    close();ports.apply(chosen.map(receipt=>receipt.id));
  });
}
