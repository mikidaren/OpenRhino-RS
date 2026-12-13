import { expect,it } from "vitest";
import { Object3D,Scene,Vector2,OrthographicCamera,PerspectiveCamera } from "three";
import { RhinoGumball } from "./rhinoGumball";

function probe(camera:OrthographicCamera|PerspectiveCamera,extrude=false){
  camera.lookAt(0,0,0);
  camera.updateMatrixWorld(true);
  const g=new RhinoGumball({
    scene:new Scene(),domElement:new EventTarget() as HTMLElement,pivot:new Object3D(),
    getCamera:()=>camera,toNdc:(x,y)=>new Vector2(x/400,-y/300),isCopy:()=>false,
  });
  g.setEnabled(true);g.setCanExtrude(extrude);g.update(camera);
  return g;
}
it("keeps the center draggable through collapsed axis projections in Top, Front and Right",()=>{
  for (const [x,y,z] of [[0,0,1000],[0,-1000,0],[1000,0,0]] as const) {
    const camera=new OrthographicCamera(-400,400,300,-300,.1,5000);
    camera.position.set(x,y,z);
    if(!z) camera.up.set(0,0,1);
    for(const extrude of [false,true]) {
      const g=probe(camera,extrude);
      expect(g.pick(0,0)?.kind).toBe("center");
      if(z) {
        expect(g.pick(27,-48)).toMatchObject({kind:"rotate",axisIndex:2});
        expect(g.pick(74,0)).toMatchObject({kind:"move",axisIndex:0});
      }
    }
  }
});
it("does not reprioritize depth hits in perspective",()=>{
  const camera=new PerspectiveCamera(50,4/3,.1,5000);
  camera.position.z=1000;
  expect(probe(camera).pick(0,0)).toMatchObject({kind:"move",axisIndex:2});
});
