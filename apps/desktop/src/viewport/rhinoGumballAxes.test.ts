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
it("exposes the two visible shafts in Top/Front/Right after switching cameras",()=>{
  for(const [x,y,z,h,v] of [[0,0,1000,0,1],[0,-1000,0,0,2],[1000,0,0,1,2]] as const){
    const camera=new OrthographicCamera(-400,400,300,-300,.1,5000);
    camera.position.set(x,y,z);
    if(!z) camera.up.set(0,0,1);
    const g=probe(camera);
    for(const d of [32,44,53,68]){
      expect(g.pick(d,0)).toMatchObject({kind:"move",axisIndex:h});
      expect(g.pick(0,-d)).toMatchObject({kind:"move",axisIndex:v});
    }
    if (!y) expect(g.pick(32,-32)?.kind, String([x,y,z])).toBe("plane");
    expect(g.pick(27,-48)?.kind).toBe("rotate");
    const perspective=new PerspectiveCamera(50,4/3,.1,5000);
    perspective.position.z=1000;
    g.update(perspective);
    g.update(camera);
    expect(g.pick(0,-44)?.kind).toBe("move");
  }
});

it("picks Top at its rendered scale and plane after Right drew the final quad pane", () => {
  const top = new OrthographicCamera(-400,400,300,-300,.1,5000);
  top.position.z = 1000;
  const g = probe(top);
  const right = top.clone();
  right.position.set(1000,0,0);
  right.up.set(0,0,1);
  right.lookAt(0,0,0);
  right.zoom = 2;
  right.updateProjectionMatrix();
  right.updateMatrixWorld(true);
  g.update(right);
  expect(g.pick(79,0)).toMatchObject({kind:"move",axisIndex:0});
  g.update(right);
  expect(g.pick(32,-32)?.kind).toBe("plane");
});

it("propagates once during render but immediately before an intervening pick", () => {
  const camera=new OrthographicCamera(-400,400,300,-300,.1,5000);
  camera.position.z=1000;
  const g=probe(camera);
  const scene=g.root.parent as Scene;
  let walks=0;
  const original=g.root.updateMatrixWorld.bind(g.root);
  g.root.updateMatrixWorld=force=>{ walks++; original(force); };
  g.update(camera);
  scene.updateMatrixWorld(); // WebGLRenderer before projection
  expect(walks).toBe(1);
  camera.zoom=2;
  camera.updateProjectionMatrix();
  expect(g.pick(44,0)).toMatchObject({kind:"move",axisIndex:0});
  expect(walks).toBe(2);
  expect(g.root.matrixWorld.elements[0]).toBeCloseTo(42);
  scene.matrixWorldAutoUpdate=false;
  camera.zoom=1;
  g.update(camera);
  expect(g.root.matrixWorld.elements[0]).toBeCloseTo(84);
  expect(walks).toBe(3);
});
