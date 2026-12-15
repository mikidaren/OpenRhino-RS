import { afterEach, expect, it, vi } from "vitest";
import { Object3D, PerspectiveCamera, Scene, Vector2, Vector3 } from "three";
import { RhinoGumball } from "./rhinoGumball";

afterEach(() => vi.unstubAllGlobals());

function fixture(kind: "cut" | "scale") {
  const camera = new PerspectiveCamera(50, 4/3, .1, 5000);
  camera.position.z = 10;
  camera.updateMatrixWorld(true);
  const pivot = new Object3D();
  const target = Object.assign(new EventTarget(), {style:{}}) as unknown as HTMLElement;
  const events = new EventTarget();
  vi.stubGlobal("window", events);
  const tool = new RhinoGumball({
    scene:new Scene(), domElement:target, pivot, getCamera:()=>camera,
    toNdc:(x,y)=>new Vector2(x/400,-y/300), isCopy:()=>false,
  });
  const cancel = vi.fn(()=>true), release = vi.fn();
  const begin = vi.fn(()=>({sample:()=>true, cancel, release}));
  tool.setEnabled(true);
  tool.setCut({axis:0,id:"outline",current:()=>true,thickness:.2,inwardDistance:d=>d,begin});
  tool.update(camera);
  vi.spyOn(tool,"pick").mockReturnValue({kind,axisIndex:0,axisLocal:new Vector3(1,0,0)});
  function send(type:string, shiftKey=false) {
    const down = type==="pointerdown";
    (down ? target : events).dispatchEvent(Object.assign(new Event(type,{cancelable:true}),{
      button:0,pointerId:1,clientX:down ? 60 : 100,clientY:0,shiftKey,
    }));
  }
  return {tool,pivot,begin,cancel,release,send};
}

it.each(["press","move","release","plain"])("one-sided Cut guards Shift at %s", phase => {
  const {tool,begin,cancel,release,send} = fixture("cut");
  send("pointerdown",phase==="press");
  send("pointermove",phase==="move");
  send("pointerup",phase==="release");
  expect(tool.dragging).toBe(false);
  expect(begin).toHaveBeenCalledTimes(phase==="press" ? 0 : 1);
  expect(cancel).toHaveBeenCalledTimes(phase==="move" || phase==="release" ? 1 : 0);
  expect(release).toHaveBeenCalledTimes(phase==="plain" ? 1 : 0);
});

it("still scales uniformly when Shift-dragging a normal axis handle", () => {
  const {pivot,send} = fixture("scale");
  send("pointerdown",true);
  send("pointermove",true);
  expect(pivot.scale.x).toBeGreaterThan(1);
  expect(pivot.scale.toArray()).toEqual([pivot.scale.x,pivot.scale.x,pivot.scale.x]);
  send("pointerup",true);
});
