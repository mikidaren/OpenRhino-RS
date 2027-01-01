import * as T from "three";

const MIN_PREVIEW=128, MIN_RUN=8, RUN_BYTES=512*1024, TOTAL_BYTES=24*1024*1024;
type Fill=T.Mesh<T.BufferGeometry,T.MeshStandardMaterial>;
type Attribute=T.BufferAttribute & {array:Float32Array};
type Row={mesh:Fill;pos:Attribute;normal:Attribute;index:T.BufferAttribute|null;bytes:number;key:string};
const ordinaryMatrix=(o:T.Object3D)=>o.matrixAutoUpdate&&o.matrixWorldAutoUpdate&&
  o.quaternion.x===0&&o.quaternion.y===0&&o.quaternion.z===0&&o.quaternion.w===1&&
  o.scale.x===1&&o.scale.y===1&&o.scale.z===1;
const linearColor=(c:T.Color)=>[c.r,c.g,c.b];
const plainFill=(m:T.Material):m is T.MeshStandardMaterial=>m instanceof T.MeshStandardMaterial&&
  m.type==="MeshStandardMaterial"&&m.visible&&!m.transparent&&m.opacity===1&&m.alphaTest===0&&
  !m.alphaHash&&!m.alphaToCoverage&&m.colorWrite&&m.depthWrite&&m.depthTest&&!m.wireframe&&!m.vertexColors&&
  !m.clippingPlanes?.length&&m.onBeforeCompile===T.Material.prototype.onBeforeCompile&&
  m.customProgramCacheKey===T.Material.prototype.customProgramCacheKey;
const stockObject=(o:T.Mesh)=>o.onBeforeRender===T.Object3D.prototype.onBeforeRender&&
  o.onAfterRender===T.Object3D.prototype.onAfterRender&&o.onBeforeShadow===T.Object3D.prototype.onBeforeShadow&&
  o.onAfterShadow===T.Object3D.prototype.onAfterShadow&&!o.customDepthMaterial&&!o.customDistanceMaterial;
const attribute=(g:T.BufferGeometry,k:string):Attribute|undefined=>{
  const a=g.getAttribute(k);
  return a instanceof T.BufferAttribute&&a.array instanceof Float32Array&&a.itemSize===3&&!a.normalized?a as Attribute:undefined;
};

function row(model:T.Group,mesh:T.Mesh|undefined):Row|undefined{
  if(!mesh||!mesh.visible||mesh.parent!==model||mesh.layers.mask!==1||mesh.renderOrder!==0||
     !mesh.frustumCulled||!ordinaryMatrix(mesh)||!stockObject(mesh))return;
  const {geometry:g,material:m}=mesh;
  if(Array.isArray(m)||!plainFill(m)||Object.values(m).some(value=>value?.isTexture===true)||
     g.groups.length||g.drawRange.start!==0||g.drawRange.count!==Infinity||
     Object.keys(g.morphAttributes).length||Object.keys(g.attributes).some(k=>k!=="position"&&k!=="normal"))return;
  const pos=attribute(g,"position"),normal=attribute(g,"normal"),index=g.index;
  const tris=index?.count??pos?.count??0;
  if(!pos||!normal||!tris||tris%3||pos.count!==normal.count||index?.normalized)return;
  // The renderer originally sorts these opaque rows by material ID. Span
  // only adjacent, equivalent materials; do not reorder different finishes at
  // coplanar joins. Compare linear color too: JSON material colors use hex.
  const {uuid:_uuid,metadata:_metadata,name:_name,...appearance}=m.toJSON();
  const key=JSON.stringify([appearance,linearColor(m.color),linearColor(m.emissive),
    mesh.position.toArray(),mesh.castShadow,mesh.receiveShadow]);
  return {mesh:mesh as Fill,pos,normal,index,bytes:pos.array.byteLength+normal.array.byteLength+tris*4,key};
}

function makeRun(model:T.Group,rows:Row[]){
  const vertices=rows.reduce((n,r)=>n+r.pos.count,0);
  const elements=rows.reduce((n,r)=>n+(r.index?.count??r.pos.count),0);
  const pos=new Float32Array(3*vertices),normal=new Float32Array(3*vertices),index=new Uint32Array(elements);
  let v=0,i=0;
  for(const r of rows){
    pos.set(r.pos.array,v*3);normal.set(r.normal.array,v*3);
    const count=r.index?.count??r.pos.count;
    for(let j=0;j<count;j++)index[i++]=v+(r.index?r.index.getX(j):j);
    v+=r.pos.count;
  }
  const geometry=new T.BufferGeometry()
    .setAttribute("position",new T.BufferAttribute(pos,3)).setAttribute("normal",new T.BufferAttribute(normal,3))
    .setIndex(new T.BufferAttribute(index,1));
  // Borrow the original first material, including its opaque draw sort key.
  const source=rows[0].mesh, object=new T.Mesh(geometry,source.material);
  object.name="blueprint-opaque-preview-fill";
  object.raycast=()=>{};
  object.position.copy(source.position);
  object.castShadow=source.castShadow;object.receiveShadow=source.receiveShadow;
  object.parent=model; // Insert into the renderer's children list only during a draw.
  return {object,rows};
}

class BlueprintOpaquePreviewBatch {
  #sources?:readonly (T.Mesh|undefined)[];
  #sourceChildren?:T.Object3D[];
  #sourceCount=0;
  #runs?:ReturnType<typeof makeRun>[];
  constructor(private readonly model:T.Group){}

  replace(sources:readonly (T.Mesh|undefined)[]){
    for(const {object} of this.#runs??[]){object.geometry.dispose();object.parent=null;}
    this.#runs=undefined;this.#sourceChildren=undefined;
    this.#sources=sources.length>=MIN_PREVIEW?sources:undefined;
  }

  #build(sources:readonly (T.Mesh|undefined)[]){
    const runs:ReturnType<typeof makeRun>[]= [];
    let candidates:Row[]=[],bytes=0,total=0;
    const finish=()=>{
      if(candidates.length>=MIN_RUN&&total+bytes<=TOTAL_BYTES){
        runs.push(makeRun(this.model,candidates));total+=bytes;
      }
      candidates=[];bytes=0;
    };
    for(const source of sources){
      if(total>=TOTAL_BYTES)break;
      const r=row(this.model,source),tail=candidates[candidates.length-1];
      if(!r||bytes+r.bytes>RUN_BYTES||(tail&&(tail.key!==r.key||tail.mesh.material.id>=r.mesh.material.id)))finish();
      if(r&&r.bytes<=RUN_BYTES){candidates.push(r);bytes+=r.bytes;}
    }
    finish();
    this.#sourceChildren=this.model.children;this.#sourceCount=this.model.children.length;
    return runs;
  }

  draw(camera:T.Camera,allowed:boolean,submit:()=>void){
    const model=this.model,original=model.children,sources=this.#sources;
    if(!allowed||!sources||!model.visible||camera.layers.mask!==1){submit();return;}
    const runs=this.#runs??=this.#build(sources);
    if(this.#sourceChildren!==original||this.#sourceCount!==original.length){submit();return;}
    // Camera LOD or editing can change an individual original. An affected run
    // just draws its originals: no hidden mesh reappears and shadows do not jump.
    const active=runs.filter(({object,rows})=>rows.every(({mesh,pos,normal,index})=>mesh.visible&&
      mesh.parent===model&&mesh.layers.mask===1&&ordinaryMatrix(mesh)&&mesh.position.equals(object.position)&&
      mesh.castShadow===object.castShadow&&mesh.receiveShadow===object.receiveShadow&&
      mesh.geometry.attributes.position===pos&&mesh.geometry.attributes.normal===normal&&mesh.geometry.index===index&&
      mesh.material.visible&&!mesh.material.transparent&&mesh.material.opacity===1&&!mesh.material.clippingPlanes?.length));
    if(!active.length){submit();return;}
    model.updateWorldMatrix(true,false);
    for(const {object,rows} of active){
      // MultiViewModel can skip updateMatrixWorld on later panes. Proxies
      // still need a valid transform even on the first frame they enter.
      object.updateWorldMatrix(false,false);
      for(const {mesh} of rows)mesh.layers.mask=0;
    }
    model.children=[...original,...active.map(r=>r.object)];
    try{submit();}
    finally{
      model.children=original;
      // Three's Layers tests only this surface object. Original descendants
      // (in particular transparent edges) retain their own layers and order.
      for(const {rows} of active)for(const {mesh} of rows)mesh.layers.mask=1;
    }
  }
}

const batches=new WeakMap<T.Group,BlueprintOpaquePreviewBatch>();
export function blueprintOpaquePreviewBatch(model:T.Group){
  let batch=batches.get(model);
  if(!batch){batch=new BlueprintOpaquePreviewBatch(model);batches.set(model,batch);}
  return batch;
}
