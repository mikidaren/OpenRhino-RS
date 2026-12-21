import * as THREE from "three";
import type {PaneState} from "./cameraController";

const arrows = {
  panLeft:[-1,0],panRight:[1,0],panUp:[0,1],panDown:[0,-1],
  rotateLeft:[-1,0],rotateRight:[1,0],rotateUp:[0,1],rotateDown:[0,-1],
} as const;
type Arrow=keyof typeof arrows;
export type RhinoCameraKeyAction=Arrow|"zoomIn"|"zoomOut"|"dollyIn"|"dollyOut"|"lensIn"|"lensOut"|"tiltLeft"|"tiltRight";
type Result={changed:boolean;focalLengthMm?:number};
const unchanged:Result={changed:false};
const step=THREE.MathUtils.degToRad(6);
const zoomStep=1.12;
const finite=(p:THREE.Vector3)=>[p.x,p.y,p.z].every(Number.isFinite);
const isArrow=(action:RhinoCameraKeyAction):action is Arrow=>Object.prototype.hasOwnProperty.call(arrows,action);

/** Rhino distinguishes orbit around target, forward pan of the full camera
 * rig, projection zoom, and a pure perspective lens change. */
export function applyRhinoCameraKey(pane:PaneState,action:RhinoCameraKeyAction):Result|undefined{
  const {camera,controls}=pane;
  const perspective=camera instanceof THREE.PerspectiveCamera;
  if(!perspective&&["dollyIn","dollyOut","lensIn","lensOut"].includes(action))return;
  const position=camera.position.clone(),target=controls.target.clone(),up=camera.up.clone();
  const back=position.clone().sub(target),distance=back.length();
  if(!Number.isFinite(distance)||distance<=0)return unchanged;
  const right=new THREE.Vector3(1,0,0).applyQuaternion(camera.quaternion),screenUp=new THREE.Vector3(0,1,0).applyQuaternion(camera.quaternion);
  const height=perspective?2*distance*Math.tan(THREE.MathUtils.degToRad(camera.fov/2))/camera.zoom
    :(camera.top-camera.bottom)/camera.zoom;
  let zoom=camera.zoom,focalLengthMm:number|undefined;
  if(isArrow(action)){
    const [x,y]=arrows[action];
    if(perspective&&action.startsWith("rotate")){
      const axis=x?screenUp:right,angle=(x||-y)*step;
      position.copy(target).add(back.applyAxisAngle(axis,angle));
      up.copy(screenUp).applyAxisAngle(axis,angle);
    }else{
      const delta=right.clone().multiplyScalar(x*height*.06).addScaledVector(screenUp,y*height*.06);
      position.add(delta);target.add(delta);
    }
  }else if(action==="tiltLeft"||action==="tiltRight"){
    // A left tilt rotates the visible model anti-clockwise, i.e. rolls
    // the camera in the opposite screen-space direction.
    up.copy(screenUp).applyAxisAngle(back.normalize(),action==="tiltLeft"?-step:step);
  }else if(action==="zoomIn"||action==="zoomOut"){
    const factor=action==="zoomIn"?zoomStep:1/zoomStep;
    if(perspective){
      const next=THREE.MathUtils.clamp(distance/factor,Math.max(camera.near*2,controls.minDistance),controls.maxDistance);
      if(next===distance||!(next>0&&Number.isFinite(next)))return unchanged;
      position.copy(target).addScaledVector(back,next/distance);
    }else{
      zoom=THREE.MathUtils.clamp(zoom*factor,controls.minZoom,controls.maxZoom);
      if(zoom===camera.zoom||!(zoom>0&&Number.isFinite(zoom)))return unchanged;
    }
  }else if(action==="dollyIn"||action==="dollyOut"){
    const delta=back.multiplyScalar(action==="dollyIn"?-.1:.1);
    position.add(delta);target.add(delta);
  }else if(perspective){
    const previous=camera.getFocalLength(),factor=action==="lensIn"?zoomStep:1/zoomStep;
    focalLengthMm=THREE.MathUtils.clamp(previous*factor,Math.min(1,previous),Math.max(2000,previous));
    if(!Number.isFinite(focalLengthMm)||previous===focalLengthMm)return unchanged;
  }
  if(!finite(position)||!finite(target)||!finite(up))return unchanged;

  // Discard any old OrbitControls inertia before publishing this discrete
  // pose; a key stroke must not drag the centre along a previous orbit.
  const damping=controls.enableDamping;
  controls.enableDamping=false;
  try{
    controls.update();
    camera.position.copy(position);
    camera.up.copy(up);
    controls.target.copy(target);
    pane.target.copy(target);
    camera.zoom=zoom;
    if(perspective&&focalLengthMm!==undefined)camera.setFocalLength(focalLengthMm);
    camera.lookAt(target);
    camera.updateProjectionMatrix();
    camera.updateMatrixWorld();
  }finally{controls.enableDamping=damping;}
  return focalLengthMm===undefined?{changed:true}:{changed:true,focalLengthMm};
}
