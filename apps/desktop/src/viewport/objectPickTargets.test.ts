import { it, expect, vi } from "vitest";
import { BufferGeometry, Line, LineLoop, Object3D, PerspectiveCamera, Raycaster, Vector2, Vector3 } from "three";
import { meshPickTargets, curvePickTargets } from "./objectPickTargets";
import { registerCurvePickIndex } from "./curvePickSpatialIndex";
import { applyGumballDeltaToOriginals, buildGumballSnapshot } from "./gumball";
import { createGumballCopyPreview } from "./gumballCopyPreview";

it("keeps exact target identities and hit tie order for every ordinary/SubD/curve mask", () => {
  const records = ["a","subd-1","b","locked","hidden","subd-2","a"].map(id => {
    const object = new Object3D();
    object.visible = id !== "hidden";
    object.userData.curveId = id;
    return {id, object};
  });
  const curves = records.map(r => r.object);
  const locked = new Set(["locked"]);
  for (let mask = 0; mask < 8; mask++) {
    const ordinary = !!(mask & 1), subd = !!(mask & 2), curve = !!(mask & 4);
    const passes = (id: string) => id.includes("subd") ? subd : ordinary;
    const expected = records.filter(r => r.object.visible && !locked.has(r.id) && passes(r.id)).map(r => r.object);
    const expectedCurves = curves.filter(o => o.visible && !locked.has(o.userData.curveId) && curve);
    expect(meshPickTargets(records, locked, ordinary, subd, passes)).toEqual(expected);
    expect(curvePickTargets(curves, locked, curve)).toEqual(expectedCurves);
  }
});

it("annotation-only picking avoids visiting dense mesh and CAD layers", () => {
  const object = new Object3D();
  object.userData.curveId = "line";
  let reads = 0;
  Object.defineProperty(object, "visible", {get() { reads++; return true; }});
  const records = Array(20000).fill({object, id: "panel"});
  const curves = Array(20000).fill(object);
  const locked = new Set<string>();
  const passes = () => false;
  const before = records.filter(r => r.object.visible && !locked.has(r.id) && passes()).map(r => r.object);
  const beforeCurves = curves.filter(o => o.visible && !locked.has(o.userData.curveId) && passes());
  expect(reads).toBe(40000);
  reads = 0;
  expect(meshPickTargets(records, locked, false, false, passes)).toEqual(before);
  expect(curvePickTargets(curves, locked, false)).toEqual(beforeCurves);
  expect(reads).toBe(0);
});


function line(id:string, a:Vector3, b:Vector3) {
  const object = new Line(new BufferGeometry().setFromPoints([a,b]));
  object.userData.curveId=id;
  return object;
}

function lineHitRecords(ray:Raycaster, curves:Object3D[]) {
  return ray.intersectObjects(curves,false).map(hit => ({
    object:hit.object, point:hit.point.toArray(), distance:hit.distance, index:hit.index,
  }));
}

it("narrows actual 5,000-line CAD picks across moving Perspective cameras without changing Three hit receipts", () => {
  const size=72;
  const curves=Array.from({length:size*size},(_,i)=>{
    const x=(i%size)*3, y=Math.floor(i/size)*3;
    return line(`cad-${i}`,new Vector3(x-1,y,0),new Vector3(x+1,y,0));
  });
  // Also check coincident/source ordering, hidden/locked exclusion and an
  // ordinary closed polyline in the same document.
  curves.push(
    line("coincident-a",new Vector3(20,27,0),new Vector3(22,27,0)),
    line("coincident-b",new Vector3(20,27,0),new Vector3(22,27,0)),
    line("locked",new Vector3(20,27,0),new Vector3(22,27,0)),
    new LineLoop(new BufferGeometry().setFromPoints([
      new Vector3(20,27,1),new Vector3(22,27,1),new Vector3(21,28,1),
    ])),
  );
  curves[9*size+7].visible=false;
  const locked=new Set(["locked"]);
  registerCurvePickIndex(curves);
  const camera=new PerspectiveCamera(43,1.5,.1,200);
  const ray=new Raycaster();
  ray.params.Line.threshold=.25;
  for(const eye of [[22,34,16],[38,13,26],[13,33,5]]){
    camera.position.fromArray(eye);
    camera.lookAt(21,27.12,0);
    camera.updateMatrixWorld(true);
    ray.setFromCamera(new Vector2(0,0),camera);
    const expected=lineHitRecords(ray,curvePickTargets(curves,locked,true));
    const candidates=curvePickTargets(curves,locked,true,ray);
    const actual=lineHitRecords(ray,candidates);
    expect(actual).toEqual(expected);
    expect(actual.map(hit=>hit.object.userData.curveId).filter(Boolean)).toEqual(["coincident-a","coincident-b"]);
    expect(candidates.length).toBeLessThan(40);
  }
});

it("picks the newly moved original before a new scene generation and the same original after cancel",()=>{
  const moved=line("moved",new Vector3(19,0,0),new Vector3(21,0,0));
  const curves=[moved,...Array.from({length:512},(_,i)=>
    line(`other-${i}`,new Vector3(40+i,5,0),new Vector3(41+i,5,0)))];
  registerCurvePickIndex(curves);
  const ray=new Raycaster(new Vector3(0,0,5),new Vector3(0,0,-1));
  ray.params.Line.threshold=.1;
  const locked = new Set<string>();
  const hits=()=>lineHitRecords(ray,curvePickTargets(curves,locked,true,ray));
  expect(hits()).toHaveLength(0);
  const pivot=new Object3D();
  const snapshot=buildGumballSnapshot({mode:"translate",pivot,pickedMeshes:[],pickedCurves:[{id:"moved",object:moved}]});
  pivot.position.x=-20;
  applyGumballDeltaToOriginals(pivot,snapshot);
  expect(hits().map(h=>h.object)).toEqual([moved]);
  createGumballCopyPreview().restore(snapshot);
  expect(hits()).toHaveLength(0);
});

it("prewarms only the live renderer generation and reuses it on first click",()=>{
  const jobs: IdleRequestCallback[]=[];
  vi.stubGlobal("requestIdleCallback", (cb:IdleRequestCallback)=>{jobs.push(cb);return jobs.length;});
  try {
    function generation(x:number){
      return Array.from({length:512},(_,i)=>line(String(i),new Vector3(x+i*3-1,0,0),new Vector3(x+i*3+1,0,0)));
    }
    const old=generation(0), current=generation(0);
    const ref={current:old};
    const oldBuild=vi.spyOn(old[0],"updateWorldMatrix");
    const newBuild=vi.spyOn(current[0],"updateWorldMatrix");
    registerCurvePickIndex(old,ref);
    ref.current=current;
    registerCurvePickIndex(current,ref);
    expect(jobs).toHaveLength(2);
    const idle={didTimeout:false,timeRemaining:()=>50};
    jobs[0](idle);
    expect(oldBuild).not.toHaveBeenCalled();
    jobs[1](idle);
    expect(newBuild).toHaveBeenCalledTimes(1);
    const ray=new Raycaster(new Vector3(0,0,5),new Vector3(0,0,-1));
    ray.params.Line.threshold=.1;
    expect(lineHitRecords(ray,curvePickTargets(current,new Set(),true,ray)).map(h=>h.object)).toEqual([current[0]]);
    expect(newBuild).toHaveBeenCalledTimes(1);
  } finally { vi.unstubAllGlobals(); }
});
