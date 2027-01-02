import * as T from "three";
import {canBatchNativeOccurrenceV2,nativeOccurrenceTileV2,nativeOccurrenceBufferBytesV2} from "./nativeOccurrenceBucketsV2";

export type SelectedOccurrenceDrawRowV2=Readonly<{
  holder:T.Group;object:T.Group;geometry:T.BufferGeometry;edges:T.BufferGeometry;
  surface:T.MeshStandardMaterial;wire:T.LineBasicMaterial;transform:T.Matrix4;identity:string;
}>;
type Bucket={anchor:T.Vector3;rows:SelectedOccurrenceDrawRowV2[]};
type Borrowed={holder:T.Group;children:T.Object3D[];visible:T.Object3D[]};

/** Rendering-only instance buffers for selected native Block leaves. The
 * existing selected holders are kept intact, including their raycast and
 * Gumball identities; replacement children exist only during a pane draw. */
export class NativeSelectedOccurrenceDrawV2{
  #rows:readonly SelectedOccurrenceDrawRowV2[]=[];
  #budget=0;
  #proxies:{root:T.Group;mesh:T.InstancedMesh;wire:T.LineSegments}[]=[];
  #children:T.Object3D[]|undefined;
  #borrowed:Borrowed[]=[];
  #prepared=false;
  #sourceChildren?:T.Object3D[];
  #holderPose=new Map<T.Group,T.Matrix4>();
  #leafPose=new Map<T.Group,{pose:T.Matrix4;holder:T.Group}>();
  constructor(private readonly nativeRoot:T.Group){}
  reset(rows:readonly SelectedOccurrenceDrawRowV2[]=[],budget=0){
    for(const p of this.#proxies){p.root.parent=null;p.mesh.dispose();p.wire.geometry.dispose();}
    this.#proxies=[];this.#children=undefined;this.#borrowed=[];this.#prepared=false;
    this.#sourceChildren=undefined;this.#holderPose.clear();this.#leafPose.clear();
    for(const row of rows){
      if(!this.#holderPose.has(row.holder))this.#holderPose.set(row.holder,row.holder.matrix.clone());
      this.#leafPose.set(row.object,{pose:row.object.matrix.clone(),holder:row.holder});
    }
    this.#rows=rows;this.#budget=budget;
  }
  #prepare(){
    this.#prepared=true;
    const grouped=new Map<string,Bucket>();
    for(const row of this.#rows){
      const anchor=nativeOccurrenceTileV2(row.transform),p=row.edges.getAttribute("position");
      if(!p?.count||p.count%2||row.edges.index||!canBatchNativeOccurrenceV2(row.transform,row.surface,row.wire,anchor))continue;
      const key=[row.geometry.uuid,row.edges.uuid,row.surface.uuid,row.wire.uuid,...anchor.toArray()].join(":");
      let group=grouped.get(key);if(!group){group={anchor,rows:[]};grouped.set(key,group);}group.rows.push(row);
    }
    const omitted=new Map<T.Group,Set<T.Object3D>>();let remaining=this.#budget;
    for(const {anchor,rows} of grouped.values()){
      if(rows.length<2)continue;
      const first=rows[0],p=first.edges.getAttribute("position"),count=p.count;
      const bytes=nativeOccurrenceBufferBytesV2(rows.length,count);if(bytes>remaining)continue;
      const positions=new Float32Array(rows.length*count*3),mesh=new T.InstancedMesh(first.geometry,first.surface,rows.length);
      const matrix=new T.Matrix4(),point=new T.Vector3();let ok=true;
      for(let i=0;i<rows.length&&ok;i++){
        matrix.copy(rows[i].transform);matrix.elements[12]-=anchor.x;matrix.elements[13]-=anchor.y;matrix.elements[14]-=anchor.z;
        mesh.setMatrixAt(i,matrix);
        for(let j=0;j<count;j++){
          point.fromBufferAttribute(p,j).applyMatrix4(matrix);
          const x=Math.fround(point.x),y=Math.fround(point.y),z=Math.fround(point.z);
          if(![x,y,z].every(Number.isFinite)||Math.max(Math.abs(x-point.x),Math.abs(y-point.y),Math.abs(z-point.z))>1e-3){ok=false;break;}
          const k=(i*count+j)*3;positions[k]=x;positions[k+1]=y;positions[k+2]=z;
        }
      }
      if(!ok){mesh.dispose();continue;}
      remaining-=bytes;mesh.instanceMatrix.needsUpdate=true;mesh.computeBoundingSphere();mesh.computeBoundingBox();
      mesh.name="native-selected-occurrence-display-batch";mesh.raycast=()=>{};
      mesh.userData.exactSelectedOccurrenceSources=Object.freeze(rows.map(row=>row.identity));
      const geometry=new T.BufferGeometry().setAttribute("position",new T.BufferAttribute(positions,3));geometry.computeBoundingSphere();
      const wire=new T.LineSegments(geometry,first.wire);wire.raycast=()=>{};wire.name="native-selected-occurrence-edge-display-batch";
      const root=new T.Group();root.position.copy(anchor);root.add(mesh,wire);root.parent=this.nativeRoot;
      this.#proxies.push({root,mesh,wire});
      for(const row of rows){let set=omitted.get(row.holder);if(!set){set=new Set();omitted.set(row.holder,set);}set.add(row.object);}
    }
    if(!this.#proxies.length)return;
    const replaced=new Set<T.Object3D>();
    for(const [holder,objects] of omitted){
      const children=holder.children,visible=children.filter(child=>!objects.has(child));
      if(!visible.length)replaced.add(holder);else this.#borrowed.push({holder,children,visible});
    }
    this.#sourceChildren=this.nativeRoot.children;
    this.#children=[...this.nativeRoot.children.filter(child=>!replaced.has(child)),...this.#proxies.map(p=>p.root)];
  }
  draw<TOutput>(submit:()=>TOutput):TOutput{
    if(!this.#prepared)this.#prepare();
    if(!this.#children||this.#sourceChildren!==this.nativeRoot.children)return submit();
    // A transient edit can move/hide a source before authoritative refresh.
    // Keep the exact editable originals on any such frame, not stale proxies.
    for(const [holder,pose] of this.#holderPose)if(holder.parent!==this.nativeRoot||!holder.visible||!holder.matrix.equals(pose))return submit();
    for(const [leaf,{pose,holder}] of this.#leafPose)if(!leaf.visible||leaf.parent!==holder||!leaf.matrix.equals(pose))return submit();
    const children=this.nativeRoot.children;
    this.nativeRoot.children=this.#children;
    for(const p of this.#borrowed)p.holder.children=p.visible;
    try{return submit();}
    finally{for(const p of this.#borrowed)p.holder.children=p.children;this.nativeRoot.children=children;}
  }
}
