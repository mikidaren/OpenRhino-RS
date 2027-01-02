import * as THREE from "three";
import type {GumballSnapshot} from "./gumball";

type Original=GumballSnapshot["originals"][number];
type Kind="surface"|"wire"|"points";
type NativeMaterial=THREE.MeshStandardMaterial|THREE.LineBasicMaterial|THREE.PointsMaterial;
type Row={
  kind:Kind;key:string;style:string;origin:THREE.Vector3;material:NativeMaterial;
  positions:number[];normals:number[];indices:number[];
  order:number;layers:number;culled:boolean;castShadow:boolean;receiveShadow:boolean;
};
type Tile=Row;
const TILE=16,MAX_DRIFT=1e-6;
const nativeMaterial=(m:THREE.Material):m is NativeMaterial=>
  m instanceof THREE.MeshStandardMaterial||m instanceof THREE.LineBasicMaterial||m instanceof THREE.PointsMaterial;

/** A large detached preview still uses the native renderer's actual geometry
 * and style. Only plain presentation carriers are merged. Special materials
 * or a row that cannot preserve local Float32 precision retain their original
 * clone, rather than losing any selected geometry. */
function materialKey(m:NativeMaterial) {
  const raw:Record<string,unknown>={...m.toJSON()};
  delete raw.uuid;delete raw.metadata;delete raw.name;delete raw.userData;
  return JSON.stringify([raw,m.clippingPlanes?.map(p=>[...p.normal.toArray(),p.constant]),
    m.clipIntersection,m.clipShadows]);
}
function rowsFor(original:Original,styleFor:(m:THREE.Material)=>string|undefined):Row[]|undefined {
  const result:Row[]=[];
  let invalid=false;
  const visit=(o:THREE.Object3D,matrix:THREE.Matrix4)=>{
    if(invalid||!o.visible)return;
    if(o instanceof THREE.Mesh||o instanceof THREE.Line||o instanceof THREE.Points){
      const m=o.material,g=o.geometry,p=g.getAttribute("position"),n=g.getAttribute("normal");
      const kind:Kind=o instanceof THREE.Points?"points":o instanceof THREE.Line?"wire":"surface";
      const style=Array.isArray(m)?undefined:styleFor(m);
      if(Array.isArray(m)||!nativeMaterial(m)||!style||
          o instanceof THREE.InstancedMesh||o instanceof THREE.SkinnedMesh||o instanceof THREE.BatchedMesh||
          !(p instanceof THREE.BufferAttribute)||p.itemSize!==3||p.normalized||
          (kind==="surface"&&(!(n instanceof THREE.BufferAttribute)||n.itemSize!==3||n.count!==p.count||n.normalized))||
          g.groups.length||Object.values(g.morphAttributes).some(attrs=>Array.isArray(attrs)&&attrs.length)||
          g.drawRange.start!==0||g.drawRange.count!==Infinity||
          !matrix.elements.every(Number.isFinite)||Math.abs(matrix.determinant())<1e-30){invalid=true;return;}
      const at=new THREE.Vector3().setFromMatrixPosition(matrix);
      const origin=at.clone().divideScalar(TILE).floor().multiplyScalar(TILE);
      const local=matrix.clone();local.elements[12]-=origin.x;local.elements[13]-=origin.y;local.elements[14]-=origin.z;
      const v=new THREE.Vector3(),normal=new THREE.Matrix3().getNormalMatrix(local);
      const positions:number[]=[],normals:number[]=[],indices:number[]=[];
      const count=g.index?.count??p.count;
      const idx=(i:number)=>g.index?.getX(i)??i;
      const append=(i:number)=>{
        if(i<0||i>=p.count||!Number.isInteger(i)){invalid=true;return;}
        v.fromBufferAttribute(p,i).applyMatrix4(local);
        for(const value of [v.x,v.y,v.z]){
          const rounded=Math.fround(value);
          if(!Number.isFinite(rounded)||Math.abs(rounded-value)>MAX_DRIFT){invalid=true;return;}
          positions.push(rounded);
        }
      };
      if(kind==="surface"){
        for(let i=0;i<p.count;i++){
          append(i);v.fromBufferAttribute(n!,i).applyNormalMatrix(normal);
          if(!v.toArray().every(Number.isFinite)){invalid=true;return;}
          normals.push(v.x,v.y,v.z);
        }
        if(count%3){invalid=true;return;}
        const reversed=matrix.determinant()<0;
        for(let i=0;i<count;i+=3){
          const a=idx(i),b=idx(i+1),c=idx(i+2);
          if(![a,b,c].every(v=>Number.isInteger(v)&&v>=0&&v<p.count)){invalid=true;return;}
          if(reversed)indices.push(a,c,b);else indices.push(a,b,c);
        }
      }else if(kind==="wire"){
        const stride=o instanceof THREE.LineSegments?2:1;
        for(let i=0;i+1<count;i+=stride){append(idx(i));append(idx(i+1));}
        if(o instanceof THREE.LineLoop&&count>1){append(idx(count-1));append(idx(0));}
      }else for(let i=0;i<count;i++)append(idx(i));
      if(invalid)return;
      if(positions.length){
        const order=o.renderOrder,layers=o.layers.mask,culled=o.frustumCulled,
          castShadow=o.castShadow,receiveShadow=o.receiveShadow;
        const key=JSON.stringify([kind,style,origin.toArray(),order,layers,culled,castShadow,receiveShadow]);
        result.push({kind,key,style,origin,material:m,positions,normals,indices,order,layers,culled,castShadow,receiveShadow});
      }
    }else if(o.renderOrder){invalid=true;return;}
    for(const child of o.children){
      if(child.matrixAutoUpdate)child.updateMatrix();
      visit(child,new THREE.Matrix4().multiplyMatrices(matrix,child.matrix));
    }
  };
  visit(original.object,original.matrix);
  return invalid?undefined:result;
}
function mountTile(tile:Tile,material:THREE.Material) {
  const geometry=new THREE.BufferGeometry()
    .setAttribute("position",new THREE.Float32BufferAttribute(tile.positions,3));
  let object:THREE.Mesh|THREE.LineSegments|THREE.Points;
  if(tile.kind==="surface"){
    geometry.setAttribute("normal",new THREE.Float32BufferAttribute(tile.normals,3));
    geometry.setIndex(tile.indices);object=new THREE.Mesh(geometry,material);
  }else if(tile.kind==="wire")object=new THREE.LineSegments(geometry,material);
  else object=new THREE.Points(geometry,material);
  geometry.computeBoundingSphere();
  object.position.copy(tile.origin);object.renderOrder=tile.order;
  object.layers.mask=tile.layers;object.frustumCulled=tile.culled;
  object.castShadow=tile.castShadow;object.receiveShadow=tile.receiveShadow;
  object.raycast=()=>{};return object;
}

/** Exact root ghosts only. Pack once per pointer-down snapshot into locally
 * anchored full-detail meshes/wires/points. Moving the common affine parent
 * is O(number of native display parents), not O(selected residents).
 * The original pick objects, lease and native command remain untouched. */
export function createExactGumballGhostBatch(snapshot:GumballSnapshot,fade:(m:THREE.Material)=>THREE.Material){
  const remaining:Original[]=[];
  const batches=new Map<THREE.Object3D,{tiles:Map<string,Tile>;sources:string[]}>();
  const sourceMaterials=new Map<string,THREE.Material>();
  const styles=new Map<THREE.Material,string|undefined>();
  function styleFor(m:THREE.Material){
    if(styles.has(m))return styles.get(m);
    const style=nativeMaterial(m)&&m.visible&&!m.vertexColors&&
      !Object.values(m).some(value=>value instanceof THREE.Texture)&&
      m.onBeforeCompile===THREE.Material.prototype.onBeforeCompile&&
      m.onBeforeRender===THREE.Material.prototype.onBeforeRender&&
      m.customProgramCacheKey===THREE.Material.prototype.customProgramCacheKey?materialKey(m):undefined;
    styles.set(m,style);return style;
  }
  for(const original of snapshot.originals){
    const parent=original.object.parent,rows=parent&&rowsFor(original,styleFor);
    if(!parent||!rows?.length){remaining.push(original);continue;}
    let batch=batches.get(parent);
    if(!batch)batches.set(parent,batch={tiles:new Map(),sources:[]});
    batch.sources.push(original.object.uuid);
    for(const row of rows){
      const tile=batch.tiles.get(row.key);
      if(!tile){batch.tiles.set(row.key,row);continue;}
      const offset=tile.positions.length/3;
      for(const value of row.positions)tile.positions.push(value);
      for(const value of row.normals)tile.normals.push(value);
      for(const index of row.indices)tile.indices.push(index+offset);
    }
  }
  const roots:THREE.Group[]=[];
  for(const [parent,batch] of batches){
    const group=new THREE.Group();group.name="Exact Gumball preview";
    group.matrixAutoUpdate=false;group.userData.exactGumballSourceIds=Object.freeze(batch.sources);
    for(const tile of batch.tiles.values()){
      // Same original style, including separately owned point materials.
      let m=sourceMaterials.get(tile.style);
      if(!m)sourceMaterials.set(tile.style,m=fade(tile.material));
      group.add(mountTile(tile,m));
    }
    parent.add(group);roots.push(group);
  }
  const inverse=snapshot.startMatrix.clone().invert(),delta=new THREE.Matrix4();
  return {remaining,roots,update(pivot:THREE.Object3D){
    pivot.updateMatrixWorld(true);delta.multiplyMatrices(pivot.matrixWorld,inverse);
    for(const root of roots){root.matrix.copy(delta);root.matrixWorldNeedsUpdate=true;}
  },dispose(){
    for(const root of roots){root.removeFromParent();for(const child of root.children)(child as THREE.Mesh).geometry.dispose();root.clear();}
  }};
}
