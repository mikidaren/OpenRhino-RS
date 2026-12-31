import * as THREE from "three";
import {orbitDeltaAngles,panCameraByDelta,type PaneState} from "./cameraController";

export type RhinoAdvancedCameraDragKind = "parallelOrbit"|"rotateCamera"|"tiltView"|"lens"|"pan";
type MouseChord = Pick<MouseEvent,"button"|"ctrlKey"|"shiftKey"|"altKey"|"metaKey"> &
  Partial<Pick<MouseEvent,"getModifierState">>;
type DragStart = Readonly<{x:number;y:number;width:number;height:number;left?:number}>;
type DragReadout = Readonly<{focalLengthMm?:number}>;
export type RhinoAdvancedCameraDrag = {
  update(x:number,y:number,shiftKey?:boolean):DragReadout|undefined;
  restore():void;
};

/** Only the Rhino chords described in McNeel's view navigation shortcuts.
 * Never eat ordinary pan/orbit/dolly, a middle-click popup or AltGraph. */
export function rhinoAdvancedCameraDragKind(e:MouseChord,pane:Pick<PaneState,"camera">):RhinoAdvancedCameraDragKind|undefined {
  if(e.button!==2||e.metaKey||e.getModifierState?.("AltGraph"))return;
  if(e.ctrlKey&&e.shiftKey&&e.altKey)
    return pane.camera instanceof THREE.PerspectiveCamera?"lens":undefined;
  if(e.ctrlKey&&e.shiftKey)
    return pane.camera instanceof THREE.OrthographicCamera?"parallelOrbit":undefined;
  if(e.ctrlKey&&e.altKey)return "rotateCamera";
  if(e.shiftKey&&e.altKey)return "tiltView";
}

/** Evaluate every sample against the pressed pose, not a frame-by-frame
 * integration. Returning to the start is exact, and cancellation cannot
 * leave a different aim, roll or focal length in the camera/history. */
export function beginRhinoAdvancedCameraDrag(kind:RhinoAdvancedCameraDragKind,pane:PaneState,start:DragStart):RhinoAdvancedCameraDrag|undefined {
  const {camera,controls}=pane;
  const perspective=camera instanceof THREE.PerspectiveCamera?camera:undefined;
  if((kind==="lens"&&!perspective)||(kind==="parallelOrbit"&&perspective))return;
  const left=start.left??0;
  if(![left,start.x,start.y,start.width,start.height].every(Number.isFinite)||start.width<=0||start.height<=0)return;
  const position=camera.position.clone(), target=controls.target.clone(), originalPaneTarget=pane.target.clone();
  const rotation=camera.quaternion.clone(), up=camera.up.clone(), offset=position.clone().sub(target);
  const right=new THREE.Vector3(1,0,0).applyQuaternion(rotation).normalize();
  const screenUp=new THREE.Vector3(0,1,0).applyQuaternion(rotation).normalize();
  const focal=perspective?.getFocalLength(), fov=perspective?.fov;
  const radiusSq=offset.lengthSq();
  if(![...position.toArray(),...target.toArray(),...rotation.toArray(),...up.toArray(),radiusSq].every(Number.isFinite)||
      radiusSq<1e-16||(kind==="lens"&&(focal===undefined||!(focal>0)||!Number.isFinite(focal))))return;
  const forward=offset.clone().normalize().negate();
  const step=Math.PI/36, edge=Math.min(20,start.width*.05);
  let live=true, releasedStartShift=false;
  const restorePose=()=>{
    camera.position.copy(position);
    camera.up.copy(up);
    camera.quaternion.copy(rotation);
    pane.target.copy(originalPaneTarget);
    controls.target.copy(target);
    if(perspective&&fov!==undefined&&perspective.fov!==fov){perspective.fov=fov;perspective.updateProjectionMatrix();}
    camera.updateMatrixWorld();
  };
  return {
    update(x,y,shiftKey=false){
      if(!live)return;
      let dx=x-start.x,dy=y-start.y;
      if(!Number.isFinite(dx)||!Number.isFinite(dy))return;
      if(kind==="parallelOrbit"&&!shiftKey)releasedStartShift=true;
      if(shiftKey&&(kind==="rotateCamera"||(kind==="parallelOrbit"&&releasedStartShift))){
        if(Math.abs(dx)>=Math.abs(dy))dy=0;else dx=0;
      }
      if((!dx||kind==="lens"||kind==="tiltView")&&!dy){
        restorePose();
        return kind==="lens"?{focalLengthMm:focal}:{};
      }
      if(kind==="pan"){
        restorePose();
        panCameraByDelta(camera,controls.target,dx,dy,start.height,controls.panSpeed);
        pane.target.copy(controls.target);
        camera.updateMatrixWorld();
        return {};
      }
      if(kind==="lens"&&perspective&&focal!==undefined){
        const mm=THREE.MathUtils.clamp(focal*Math.exp(-2.4*dy/start.height),Math.min(1,focal),Math.max(2000,focal));
        perspective.setFocalLength(mm);
        return {focalLengthMm:perspective.getFocalLength()};
      }
      const change=new THREE.Quaternion();
      if(kind==="tiltView"){
        let angle=2*Math.PI*(dy/start.height);
        if(!Number.isFinite(angle))return;
        if(x<=left+edge||x>=left+start.width-edge)angle=Math.round(angle/step)*step;
        change.setFromAxisAngle(forward,angle);
      }else{
        const {theta,phi}=orbitDeltaAngles(dx,dy,start.height,controls.rotateSpeed);
        if(!Number.isFinite(theta)||!Number.isFinite(phi))return;
        change.setFromAxisAngle(screenUp,theta).multiply(new THREE.Quaternion().setFromAxisAngle(right,phi));
        const turned=offset.clone().applyQuaternion(change);
        if(kind==="parallelOrbit")camera.position.copy(target).add(turned);
        else{
          const aim=position.clone().sub(turned);
          controls.target.copy(aim);
          pane.target.copy(aim);
        }
      }
      camera.up.copy(screenUp).applyQuaternion(change);
      camera.quaternion.copy(change).multiply(rotation);
      camera.updateMatrixWorld();
      return {};
    },
    restore(){if(live){live=false;restorePose();}},
  };
}
