import * as THREE from "three";
import { SELECTION_YELLOW } from "./constants";
import type { CurveDisplayInput } from "./curveDisplayPrefix";
import type { CurveRecord } from "./materials";

const MIN_CURVES = 512;
const MAX_VERTICES = 500_000;
const TILES_PER_AXIS = 12;
const identity = new THREE.Matrix4();
const expectedColor = new THREE.Color(SELECTION_YELLOW);

type Source = Readonly<{
  model: THREE.Group;
  inputs: readonly CurveDisplayInput[];
  records: readonly CurveRecord[];
}>;

function fixedIdentity(object: THREE.Object3D) {
  return object.matrixAutoUpdate && object.position.x === 0 && object.position.y === 0 && object.position.z === 0 &&
    object.quaternion.x === 0 && object.quaternion.y === 0 && object.quaternion.z === 0 && object.quaternion.w === 1 &&
    object.scale.x === 1 && object.scale.y === 1 && object.scale.z === 1 && object.matrix.equals(identity);
}

/** Permit only the numerical pole nudge from OrbitControls, not a tilted Top bookmark. */
export function isFixedCadTopCamera(camera: THREE.Camera) {
  if (!(camera instanceof THREE.OrthographicCamera)) return false;
  camera.updateMatrixWorld();
  const m = camera.matrixWorld.elements;
  return m[10] > 0 && Math.abs(m[8]) <= 1.1e-6 && Math.abs(m[9]) <= 1.1e-6;
}

function certifySelection(source: Source, ids: readonly string[]) {
  const { inputs, records } = source;
  if (ids.length !== records.length || inputs.length !== records.length || records.length < MIN_CURVES) return false;
  const keys = new Set(ids);
  return keys.size === ids.length && records.every((r,i)=>!!inputs[i].curve.id && keys.has(r.id) && r.id === inputs[i].curve.id);
}

function build(source: Source) {
  const { model, inputs, records } = source;
  if (!fixedIdentity(model) || model.children.length !== records.length) return null;
  const rows: { positions: THREE.BufferAttribute; cx: number; cy: number }[] = [];
  const ids = new Set<string>();
  let left=Infinity, right=-Infinity, low=Infinity, high=-Infinity, count=0;
  let elevation: number | undefined, packedZ: number | undefined;
  for(let i=0;i<records.length;i++){
    const record=records[i], object=record.object, {curve,curveIndex,standalone,isLockedCurve}=inputs[i];
    if (!object.visible || !fixedIdentity(object) || object.parent !== model || model.children[i] !== object ||
        object.castShadow || object.receiveShadow || object.layers.mask !== 1 || !object.frustumCulled ||
        !(object instanceof THREE.Line) || object instanceof THREE.LineLoop || object instanceof THREE.LineSegments ||
        object.userData.curveId !== record.id || object.userData.curveIndex !== curveIndex ||
        !(object.material instanceof THREE.LineBasicMaterial) || !object.material.visible ||
        !object.material.transparent || object.material.opacity !== 1 || !object.material.color.equals(expectedColor) ||
        !object.material.depthWrite || !object.material.depthTest || object.material.blending !== THREE.NormalBlending ||
        object.material.vertexColors || object.material.linewidth !== 1 || object.material.clippingPlanes?.length ||
        object.renderOrder !== 6 || !standalone || isLockedCurve || !curve.id || ids.has(curve.id) ||
        curve.bakeSource || curve.closed || (curve.kind !== "Line" && curve.kind !== "Arc") ||
        (curve.kind === "Line" && curve.points.length !== 2)) return null;
    ids.add(curve.id);
    const g=object.geometry, p=g.getAttribute("position");
    if (!(p instanceof THREE.BufferAttribute) || !(p.array instanceof Float32Array) ||
        p.itemSize !== 3 || p.count !== curve.points.length || p.count < 2 ||
        g.index || g.drawRange.start !== 0 || g.drawRange.count !== Infinity) return null;
    count += 2 * (p.count-1);
    if (count > MAX_VERTICES) return null;
    let x0=Infinity,x1=-Infinity,y0=Infinity,y1=-Infinity;
    for(let j=0;j<p.count;j++){
      const x=p.getX(j),y=p.getY(j),z=p.getZ(j), authored=curve.points[j];
      if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z) ||
          x !== Math.fround(authored.x) || y !== Math.fround(authored.y) || z !== Math.fround(authored.z)) return null;
      elevation ??= authored.z;
      packedZ ??= z;
      if (authored.z !== elevation || z !== packedZ) return null;
      x0=Math.min(x0,x);x1=Math.max(x1,x);y0=Math.min(y0,y);y1=Math.max(y1,y);
    }
    rows.push({positions:p,cx:(x0+x1)/2,cy:(y0+y1)/2});
    left=Math.min(left,x0);right=Math.max(right,x1);low=Math.min(low,y0);high=Math.max(high,y1);
  }
  const size=Math.max(right-left,high-low)/TILES_PER_AXIS;
  if (!(size>0 && Number.isFinite(size))) return null;
  const tiles=new Map<number,{count:number;rows:THREE.BufferAttribute[]}>();
  const cell=(n:number,lo:number)=>Math.min(TILES_PER_AXIS-1,Math.floor((n-lo)/size));
  for(const row of rows){
    const key=cell(row.cx,left)*TILES_PER_AXIS+cell(row.cy,low);
    let tile=tiles.get(key);
    if(!tile) tiles.set(key,tile={count:0,rows:[]});
    tile.rows.push(row.positions);
    tile.count+=6*(row.positions.count-1);
  }
  const group=new THREE.Group();
  group.name="selectedCadCurveDisplayProxy";
  group.visible=false;
  const material=new THREE.LineBasicMaterial({color:SELECTION_YELLOW,transparent:true});
  for(const {count,rows} of tiles.values()){
    const xyz=new Float32Array(count);
    let k=0;
    for(const p of rows) for(let j=0;j<p.count-1;j++) {
      // Keep exactly the existing Float32 world positions and tessellation.
      xyz[k++]=p.getX(j);xyz[k++]=p.getY(j);xyz[k++]=p.getZ(j);
      xyz[k++]=p.getX(j+1);xyz[k++]=p.getY(j+1);xyz[k++]=p.getZ(j+1);
    }
    const g=new THREE.BufferGeometry();
    g.setAttribute("position",new THREE.BufferAttribute(xyz,3));
    g.computeBoundingSphere();
    const line=new THREE.LineSegments(g,material);
    line.name="selectedCadCurveDisplayTile";
    line.renderOrder=6;
    group.add(line);
  }
  return {
    group,
    dispose(){
      group.removeFromParent();
      for(const o of group.children) (o as THREE.LineSegments).geometry.dispose();
      group.clear();
      material.dispose();
    },
  };
}

/** Display only, never a member of the model or of any hit target list.
 * A generation is immutable as long as the caller revokes before any
 * in-place edit of its curve objects. Selection transitions need no copies. */
export class SelectedCadCurveBatch {
  private source?: Source;
  private proxy?: NonNullable<ReturnType<typeof build>>;
  private selection?: readonly string[];
  private refused = false;

  replace(source?: Source) {
    this.revoke();
    this.source=source;
    this.refused=false;
  }

  revoke() {
    this.proxy?.dispose();
    this.proxy=undefined;
    this.source=undefined;
    this.selection=undefined;
  }

  // Use only after the ordinary material feedback has been applied.
  applySelection(ids: readonly string[]) {
    if (ids === this.selection) return;
    this.selection=this.source && certifySelection(this.source,ids) ? ids : undefined;
  }

  render(scene: THREE.Scene, camera: THREE.Camera, liveSelection: readonly string[], ordinary: ()=>void) {
    const source=this.source;
    if (!source || this.selection !== liveSelection || this.refused ||
        source.model.parent !== scene || !source.model.visible || !isFixedCadTopCamera(camera)) {
      ordinary();
      return false;
    }
    if (!this.proxy) {
      const built=build(source);
      if (!built) {
        this.refused=true;
        ordinary();
        return false;
      }
      scene.add(built.group);
      this.proxy=built;
    }
    const {group}=this.proxy;
    // Only this synchronous scene compilation skips the ordinary model.
    // Originals keep their parent, matrix, visible bit, IDs, and exact pick
    // ordering. Capture, pointer events, LOD, and four views use the originals.
    group.visible=true;
    source.model.visible=false;
    try { ordinary(); }
    finally { source.model.visible=true; group.visible=false; }
    return true;
  }
}
