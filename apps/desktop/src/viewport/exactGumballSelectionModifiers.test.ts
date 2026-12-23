import {expect,it,vi} from "vitest";
import {Object3D,PerspectiveCamera,Scene,Vector2,Vector3} from "three";
import {RhinoGumball,type RhinoGumballOptions} from "./rhinoGumball";

function pointer(ctrlKey:boolean,altKey:boolean,shiftKey=false,metaKey=false) {
  return Object.assign(new Event("pointerdown",{cancelable:true}),{button:0,pointerId:1,clientX:60,clientY:0,ctrlKey,altKey,shiftKey,metaKey});
}
it.each([
  {exact:true,ctrl:true,alt:false,shift:false,meta:false,claim:false},
  {exact:true,ctrl:false,alt:false,shift:false,meta:true,claim:false},
  {exact:true,ctrl:true,alt:true,shift:false,meta:false,claim:true},
  {exact:true,ctrl:false,alt:false,shift:false,meta:false,claim:true},
  {exact:true,ctrl:true,alt:false,shift:true,meta:false,claim:false},
  {exact:false,ctrl:true,alt:false,shift:false,meta:false,claim:true},
])("preserves selection and drag ownership for $exact/$ctrl/$alt/$shift/$meta",args=>{
  const dom=Object.assign(new EventTarget(),{style:{}}) as unknown as HTMLElement;
  const window=new EventTarget();vi.stubGlobal("window",window);
  const camera=new PerspectiveCamera(50,4/3,.1,5000);camera.position.z=10;camera.updateMatrixWorld(true);
  const onDragStart=vi.fn(),pivot=new Object3D();
  const opts={scene:new Scene(),domElement:dom,pivot,getCamera:()=>camera,toNdc:(x:number,y:number)=>new Vector2(x/400,-y/300),
    isCopy:()=>false,onDragStart,exactRootSelectionActive:()=>args.exact} as RhinoGumballOptions;
  const tool=new RhinoGumball(opts);
  try {
    tool.setEnabled(true);tool.update(camera);
    vi.spyOn(tool,"pick").mockReturnValue({kind:"move",axisIndex:0,axisLocal:new Vector3(1,0,0)});
    const subsequent=vi.fn();dom.addEventListener("pointerdown",subsequent);
    const event=pointer(args.ctrl,args.alt,args.shift,args.meta);dom.dispatchEvent(event);
    expect(subsequent).toHaveBeenCalledTimes(args.claim?0:1);
    expect(event.defaultPrevented).toBe(args.claim);
    expect(onDragStart).toHaveBeenCalledTimes(args.claim?1:0);
  } finally {tool.dispose();vi.unstubAllGlobals();}
});
