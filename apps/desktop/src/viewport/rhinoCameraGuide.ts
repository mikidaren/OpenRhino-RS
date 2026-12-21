import { CameraHelper, PerspectiveCamera, type Scene, type Vector3 } from "three";

export function createRhinoCameraGuide(scene:Scene) {
  const visualCamera=new PerspectiveCamera();
  const object=new CameraHelper(visualCamera);
  object.name="rhino_camera_guide";
  object.visible=false;
  object.frustumCulled=false;
  object.raycast=()=>{};
  scene.add(object);
  let enabled=false;
  return {
    object,
    prepare(show:boolean, camera:unknown, target?:Vector3) {
      enabled=show && camera instanceof PerspectiveCamera && !!target;
      if(!enabled || !(camera instanceof PerspectiveCamera) || !target)return;
      // Display the real pose and angular frustum, stopping at the orbit
      // target so the render camera's far clip doesn't dwarf the model.
      visualCamera.copy(camera,false);
      const distance=target.distanceTo(camera.position);
      visualCamera.far=Math.min(camera.far,Math.max(camera.near*2,distance));
      visualCamera.updateProjectionMatrix();
      visualCamera.updateMatrixWorld(true);
      object.update();
    },
    draw(preset:string, render:()=>void) {
      object.visible=enabled && preset!=="perspective";
      try {render();} finally {object.visible=false;}
    },
    dispose(){object.removeFromParent();object.dispose();},
  };
}
