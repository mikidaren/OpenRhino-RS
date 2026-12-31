import * as THREE from "three";
import type { CurveData, ModelingAids, RhinoOptionsState, SubObjectSelection, TriMeshData } from "../types/blueprint";
import type { WallCut } from "../app/rhino/wallHole";
import { singleExtrudeProfile } from "../app/rhino/ordinaryCurveEdits";
import { extrudeCurveLocal } from "../core/geometry/localOps";
import { disposeObject, finiteOr } from "./constants";
import { objectFrame } from "./gumballFrame";
import { canonicalizeQuaternion, resolvePrecisionGuard } from "./precisionGuard";
import type { InteractionProfile } from "./interactionProfile";
import { projectToContainer, type PaneRect } from "./osnap";
import { RhinoGumball, type RhinoGumballOptions } from "./rhinoGumball";
import { surfaceExtrudeAxisMask, type SurfaceExtrudeAxis, type SurfaceExtrudeHost } from "./surfaceExtrude";

import {exactGumballExtrudeAxisMaskV2} from "../app/exactGumballExtrudeV2";
import type {ExactBatchSelectionV2} from "../app/exactBatchTargetsV2";

type MountHost=Omit<RhinoGumballOptions,"pivot"> & {centerDragging():boolean;resetCenter():void};

/** Install before pane camera controls so handle capture keeps precedence. */
export function mountViewportGumball(host:MountHost) {
  const {centerDragging,resetCenter,onPreview,onClick,...ports}=host;
  const pivot=new THREE.Object3D();
  pivot.name="RhinoGumballPivot";
  host.scene.add(pivot);
  const gumball=new RhinoGumball({
    ...ports,pivot,
    onPreview:handle=>{
      if(handle.kind==="extrude"||(handle.kind==="center"&&centerDragging()))return;
      onPreview?.(handle);
    },
    onClick:(handle,axis,x,y)=>{
      if(handle.kind==="center"){if(!centerDragging())resetCenter();return;}
      onClick?.(handle,axis,x,y);
    },
  });
  return {pivot,gumball};
}

type ExtrudeGhostHost={
  group:THREE.Group|null;pivot:THREE.Object3D|null;
  curveIds:readonly string[];curves:readonly CurveData[];profile:InteractionProfile;
  meshIds:readonly string[];meshes:ReadonlyMap<string,TriMeshData>;
  projection?:{camera:THREE.Camera;rect:PaneRect};
};
export function clearExtrudeGhost(group:THREE.Group | null) {
  if (!group) return;
  for (const child of [...group.children]) {
    if (child.name.startsWith("gumball_extrude")) {
      group.remove(child);
      disposeObject(child);
    }
  }
}

export function buildGumballExtrudeGhost(host:ExtrudeGhostHost,distance:number,axisWorld:THREE.Vector3) {
  const {group,pivot}=host;
  if (!group || Math.abs(distance) <= 1e-4) return;
  /* Dashed amber guide from the gumball along the extrude axis. */
  if (pivot) {
    pivot.updateMatrixWorld(true);
    const from = new THREE.Vector3().setFromMatrixPosition(pivot.matrixWorld);
    const to = from.clone().addScaledVector(axisWorld, distance);
    const dash = THREE.MathUtils.clamp(Math.abs(distance) / 12, 0.25, 2);
    const guide = new THREE.Line(
      new THREE.BufferGeometry().setFromPoints([from, to]),
      new THREE.LineDashedMaterial({
        color: 0xffd84d,
        transparent: true,
        opacity: 0.95,
        depthTest: false,
        dashSize: dash,
        gapSize: dash * 0.6,
      }),
    );
    guide.name = "gumball_extrude_guide";
    guide.renderOrder = 998;
    guide.computeLineDistances();
    group.add(guide);
  }
  // Match the curve commit: Rhino Gumball previews open sidewalls.
  const curveIds = new Set(host.curveIds);
  const curve = curveIds.size ? host.curves.find((c, idx) => curveIds.has(c.id ?? `curve_${idx}`)) : undefined;
  if (curve && Math.abs(axisWorld.z) > 0.999 && curve.points.length > 1) {
    try {
      const cap = host.profile !== "rhino";
      const ghostData = extrudeCurveLocal(curve, distance, cap);
      const geo = new THREE.BufferGeometry();
      const pos = new Float32Array(ghostData.positions.length * 3);
      ghostData.positions.forEach((p, i) => {
        pos[i * 3] = p[0];
        pos[i * 3 + 1] = p[1];
        pos[i * 3 + 2] = p[2];
      });
      geo.setAttribute("position", new THREE.BufferAttribute(pos, 3));
      if (ghostData.indices && ghostData.indices.length > 0) geo.setIndex(ghostData.indices.slice());
      geo.computeVertexNormals();
      geo.computeBoundingSphere();
      const ghostMesh = new THREE.Mesh(
        geo,
        new THREE.MeshStandardMaterial({
          color: 0xffd84d,
          roughness: 0.4,
          metalness: 0.05,
          transparent: true,
          opacity: 0.24,
          depthWrite: false,
          side: THREE.DoubleSide,
        }),
      );
      ghostMesh.name = "gumball_extrude_ghost";
      ghostMesh.renderOrder = 997;
      group.add(ghostMesh);
      const edges = new THREE.LineSegments(
        new THREE.EdgesGeometry(geo, 30),
        new THREE.LineBasicMaterial({
          color: 0xffe9a1,
          transparent: true,
          opacity: 0.95,
          depthTest: false,
        }),
      );
      edges.name = "gumball_extrude_ghost_edges";
      edges.renderOrder = 998;
      group.add(edges);
    } catch {
      /* ghost extrusion unavailable — guide line + pill still show */
    }
  } else {
    /* Planar surface: shifted wireframe ghost along the extrude axis. */
    // Read the current selection on each sample. Multi-picks keep scene order.
    const ids = host.meshIds;
    const meshes = host.meshes;
    let meshData = ids.length === 1 ? meshes.get(ids[0]) : undefined;
    if (ids.length > 1) {
      const selected = new Set(ids);
      for (const mesh of meshes.values()) {
        if (selected.has(mesh.id)) { meshData = mesh; break; }
      }
    }
    if (meshData && meshData.edges.length > 0 && meshData.edges.length <= 4000) {
      const pts: THREE.Vector3[] = [];
      for (const p of meshData.edges) {
        pts.push(new THREE.Vector3(p[0], p[1], p[2]).addScaledVector(axisWorld, distance));
      }
      const wire = new THREE.LineSegments(
        new THREE.BufferGeometry().setFromPoints(pts),
        new THREE.LineBasicMaterial({
          color: 0xffd84d,
          transparent: true,
          opacity: 0.8,
          depthTest: false,
        }),
      );
      wire.name = "gumball_extrude_wire";
      wire.renderOrder = 998;
      group.add(wire);
    }
  }
  /* Floating distance pill at the extrude tip. */
  if (host.projection && pivot) {
    const anchor=new THREE.Vector3().setFromMatrixPosition(pivot.matrixWorld).addScaledVector(axisWorld,distance);
    const screen=projectToContainer(anchor,host.projection.camera,host.projection.rect);
    return {distance,x:screen?.x??24,y:screen?.y??24,label:"Extrude"};
  }
}

export function gumballSelectionKey(
  picked: readonly { id: string }[],
  pickedCurves: readonly { id: string }[],
): string {
  return [
    ...picked.map((r) => `m:${r.id}`),
    ...pickedCurves.map((r) => `c:${r.id}`),
  ].join("|");
}

type RecordBounds={id:string;object:THREE.Object3D;box:THREE.Box3};
type GeometryHost={
  g:RhinoGumball|null;pivot:THREE.Object3D|null;aids:ModelingAids;options?:RhinoOptionsState;
  interactiveSession:unknown;dragging:boolean;settings:{space:string;resetVersion:number};
  resetVersion:{current:number};customPivot:{current:{ids:string;position:THREE.Vector3}|null};
  subObjectSelection?:SubObjectSelection|null;
  selectedMeshIds:readonly string[];lockedMeshIds:readonly string[];
  selectedCurveIds:readonly string[];lockedCurveIds:readonly string[];
  records:readonly RecordBounds[];curves:readonly RecordBounds[];
  blockAxisDeg?:number;surfaceExtrude?:SurfaceExtrudeHost|null;wallCut?:WallCut;
  cplane?:{origin:readonly [number,number,number];xAxis:readonly [number,number,number];yAxis:readonly [number,number,number]}|null;
  exactSubGrip?:import("../app/exactSubGripFrameV2").ExactSubGripFrameV2;
  auxiliaryExtrudeSelection?:ExactBatchSelectionV2;
  auxiliaryQuaternion?:()=>THREE.Quaternion|undefined;
  auxiliaryKey?:string;
  auxiliary():readonly [number,number,number]|undefined;
};
function cplaneQuaternion(cp:GeometryHost["cplane"]):THREE.Quaternion|undefined {
  if(!cp)return;
  const x=new THREE.Vector3(...cp.xAxis),y=new THREE.Vector3(...cp.yAxis);
  const z=new THREE.Vector3().crossVectors(x,y);
  if(![x,y,z].every(v=>v.lengthSq()>1e-12))return;
  return new THREE.Quaternion().setFromRotationMatrix(new THREE.Matrix4().makeBasis(x.normalize(),y.normalize(),z.normalize()));
}
/** Reflect live selection in the visual pivot; no authoring selection can be minted here. */
export function syncGumballGeometry(host:GeometryHost) {
  const {g,pivot,aids,interactiveSession,subObjectSelection,selectedMeshIds,lockedMeshIds,
    selectedCurveIds,lockedCurveIds,blockAxisDeg,surfaceExtrude,wallCut}=host;
  if (!g || !pivot) return;
  const gumballSizeOpt = finiteOr(host.options?.modelingAids.gumballSize, 0);
  g.setSize(gumballSizeOpt > 0 ? THREE.MathUtils.clamp(gumballSizeOpt, 0.4, 1.8) : 1);
  g.setTranslateSnap(aids.gridSnap && aids.gridSnapStep > 0 ? aids.gridSnapStep : null);
  const rawOrthoDeg = finiteOr(host.options?.modelingAids.orthoAngleDeg, 45);
  const rotSnapDeg = rawOrthoDeg > 0 ? rawOrthoDeg : 45;
  g.setRotateSnap(aids.ortho ? THREE.MathUtils.degToRad(rotSnapDeg) : null);
  // Default persisted orthoAngleDeg is 30°, which misses 45°. Shift-rotate
  // snaps to 45°/90° by default while honoring explicit 90°/45°/15° choices.
  const shiftRotDeg = rotSnapDeg === 90 || rotSnapDeg === 45 || rotSnapDeg === 15 ? rotSnapDeg : 45;
  g.setShiftRotateSnap(THREE.MathUtils.degToRad(shiftRotDeg));
  const guard = resolvePrecisionGuard(host.options);
  g.setPrecisionGuard(guard);

  if (interactiveSession) {
    g.setEnabled(false);
    return;
  }
  if (!aids.gumball) {
    g.setEnabled(false);
    return;
  }
  if (g.dragging || host.dragging) return;
  g.setCut(undefined);

  if (host.resetVersion.current !== host.settings.resetVersion) {
    host.resetVersion.current = host.settings.resetVersion;
    host.customPivot.current = null;
  }

  /* Sub-object Gumball: seat at the face centroid, Z along the face
     normal — the extrude dot extrudes the face along that normal. */
  const sub = subObjectSelection ?? null;
  let canExtrude = false;
  let surfaceAxes: number | undefined;
  g.setSubGripAxes?.(undefined);
  const cpQuat = host.settings.space==="cplane" ? cplaneQuaternion(host.cplane) : undefined;
  if(host.exactSubGrip){
    pivot.position.set(...host.exactSubGrip.center);
    if(host.settings.space==="object"){
      const normal=new THREE.Vector3(...host.exactSubGrip.normal);
      if(host.exactSubGrip.tangent){
        const x=new THREE.Vector3(...host.exactSubGrip.tangent),y=normal.clone().cross(x).normalize();
        pivot.quaternion.setFromRotationMatrix(new THREE.Matrix4().makeBasis(x,y,normal));
      }else pivot.quaternion.setFromUnitVectors(new THREE.Vector3(0,0,1),normal);
      if (guard.enabled) pivot.quaternion.copy(canonicalizeQuaternion(pivot.quaternion, guard.angleDeg));
    }else if(cpQuat)pivot.quaternion.copy(cpQuat);
    else pivot.quaternion.identity();
    pivot.scale.set(1,1,1);pivot.updateMatrixWorld(true);g.setCanExtrude(false);g.setEnabled(true);return;
  }
  if (sub) {
    canExtrude = true;
    pivot.position.set(sub.centroid[0], sub.centroid[1], sub.centroid[2]);
    pivot.quaternion.identity();
    if (host.settings.space === "object") {
      const nrm = new THREE.Vector3(...sub.normal);
      if (nrm.lengthSq() > 1e-14) {
        nrm.normalize();
        pivot.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), nrm);
      }
      if (guard.enabled) pivot.quaternion.copy(canonicalizeQuaternion(pivot.quaternion, guard.angleDeg));
    } else if (cpQuat) {
      pivot.quaternion.copy(cpQuat);
    }
    pivot.scale.set(1, 1, 1);
    pivot.updateMatrixWorld(true);
  } else {
    const selected = new Set(selectedMeshIds);
    const locked = new Set(lockedMeshIds);
    const picked = host.records.filter((r) => selected.has(r.id) && !locked.has(r.id));
    const selectedCurves = new Set(selectedCurveIds);
    const lockedCurves = new Set(lockedCurveIds);
    const pickedCurves = host.curves.filter(
      (r) => selectedCurves.has(r.id) && !lockedCurves.has(r.id),
    );
    if (picked.length === 0 && pickedCurves.length === 0) {
      const auxiliary=host.auxiliary();
      if(auxiliary){
        const customPivot=host.customPivot.current;
        if(host.auxiliaryKey&&customPivot&&customPivot.ids===host.auxiliaryKey){
          pivot.position.copy(customPivot.position);
        }else{
          if(customPivot&&(!host.auxiliaryKey||customPivot.ids!==host.auxiliaryKey))host.customPivot.current=null;
          pivot.position.set(...auxiliary);
        }
        if(host.settings.space==="object"){
          const q=host.auxiliaryQuaternion?.();
          if(q)pivot.quaternion.copy(q);else pivot.quaternion.identity();
          if (guard.enabled) pivot.quaternion.copy(canonicalizeQuaternion(pivot.quaternion, guard.angleDeg));
        }else if(cpQuat)pivot.quaternion.copy(cpQuat);
        else pivot.quaternion.identity();
        pivot.scale.set(1,1,1);
        pivot.updateMatrixWorld(true);
        const axes:SurfaceExtrudeAxis[]=[0,1,2].map(i=>new THREE.Vector3().setComponent(i,1).applyQuaternion(pivot.quaternion).toArray());
        const mask=exactGumballExtrudeAxisMaskV2(host.auxiliaryExtrudeSelection,axes);
        if(mask)g.setExactExtrudeAxes(mask);else g.setCanExtrude(false);
        g.setEnabled(true);
        return;
      }
      host.customPivot.current = null;
      g.setEnabled(false);
      return;
    }
    const union = new THREE.Box3();
    let first = true;
    for (const rec of picked) {
      rec.object.updateWorldMatrix(true, false);
      const b = rec.box.clone().applyMatrix4(rec.object.matrixWorld);
      if (first) union.copy(b);
      else union.union(b);
      first = false;
    }
    for (const rec of pickedCurves) {
      rec.object.updateWorldMatrix(true, false);
      const b = rec.box.clone().applyMatrix4(rec.object.matrixWorld);
      if (first) union.copy(b);
      else union.union(b);
      first = false;
    }
    const center = union.getCenter(new THREE.Vector3());
    /* Custom center-relocated pivot lasts only for the same selection. */
    const selectionKey = gumballSelectionKey(picked, pickedCurves);
    const customPivot = host.customPivot.current;
    if (customPivot && customPivot.ids === selectionKey) {
      pivot.position.copy(customPivot.position);
    } else {
      if (customPivot) host.customPivot.current = null;
      pivot.position.copy(center);
    }
    pivot.scale.set(1, 1, 1);
    // Preserve the transform frame; the standalone extrusion dots follow
    // the actual arrows within that frame, not a substitute normal.
    if (host.settings.space === "object") {
      pivot.quaternion.identity();
      const firstRec = picked[0] ?? pickedCurves[0];
      if (blockAxisDeg !== undefined) {
        pivot.quaternion.setFromAxisAngle(new THREE.Vector3(0, 0, 1), THREE.MathUtils.degToRad(blockAxisDeg));
      } else if (firstRec) {
        firstRec.object.updateWorldMatrix(true, false);
        pivot.quaternion.copy(objectFrame(firstRec.object));
      }
      if (guard.enabled) pivot.quaternion.copy(canonicalizeQuaternion(pivot.quaternion, guard.angleDeg));
    } else if (cpQuat) {
      pivot.quaternion.copy(cpQuat);
    } else {
      pivot.quaternion.identity();
    }
    pivot.updateMatrixWorld(true);
    canExtrude = !!singleExtrudeProfile(selectedCurveIds, selectedMeshIds, pickedCurves);
    if (surfaceExtrude && picked.length === 1 && picked[0].id === surfaceExtrude.sourceId && !pickedCurves.length) {
      const axes: SurfaceExtrudeAxis[] = [0, 1, 2].map(i =>
        new THREE.Vector3().setComponent(i, 1).applyQuaternion(pivot.quaternion).toArray());
      surfaceAxes = surfaceExtrudeAxisMask(surfaceExtrude.normal, axes);
    }
    if (wallCut && !host.customPivot.current && host.settings.space === "world" &&
        !picked.length && pickedCurves.length === 1 && pickedCurves[0].id === wallCut.id) g.setCut(wallCut);
  }
  if (surfaceAxes !== undefined) g.setSurfaceExtrudeAxes(surfaceAxes);
  else g.setCanExtrude(canExtrude);
  g.setEnabled(true);
}
