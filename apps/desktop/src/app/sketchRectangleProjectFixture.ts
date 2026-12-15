// Synthetic inputs shared by routing tests and the isolated cloud browser replay.
import { readRetainedDxfAssets } from "../cad/retainedDxfArchive";
import { serializeOpenRhinoProjectStrict } from "../core/projectIO";
import { serializeSketchRectangleProject } from "../core/sketchRectangleProject";
import { makeBox } from "../core/geometry/meshBuilders";
import type { Pt } from "../core/geometry/math";
import { buildSketchRectangleMesh, decodeSketchRectangleOwners } from "./sketchRectangleOwners";

const corners=(d=0,z=0):[Pt,Pt,Pt,Pt]=>[[d,d,z],[4-d,d,z],[4-d,4-d,z],[d,4-d,z]];
const edges=(prefix:string)=>[0,1,2,3].map(i=>prefix+":"+i);
const box=()=>({...makeBox(1,2,3,{x:9,y:0,z:1.5}),id:"unrelated-box",name:"Unrelated Box"});
const reference={id:"neighbor-line",kind:"Line" as const,closed:false,layer:"Default",
  points:[{x:-4,y:0,z:0},{x:-4,y:5,z:0}]};
export function rectangleProjectFixture(height=0) {
  const owner={meshId:"native-sheet",
    outer:{regionId:"ring",boundary:{corners:corners(),edgeIds:edges("outer")}},
    inset:{regionId:"center",boundary:{corners:corners(.5),edgeIds:edges("seam")},distance:.5},
    ...(height?{lift:{height,top:{corners:corners(.5,height),edgeIds:edges("top")},
      wallRegionIds:edges("wall"),riserEdgeIds:edges("riser")}}:{})};
  const owners=decodeSketchRectangleOwners({format:"tomo.sketch-rectangles/"+(height?2:1),owners:[owner]});
  const mesh=buildSketchRectangleMesh(owners[0]!,{name:"Owned Rectangle",layer:"Envelope",color:[200,90,80],roughness:.5});
  const text=serializeSketchRectangleProject({name:"Authoring "+(height?"lift":"flat"),
    savedAt:"2026-12-15T00:00:00Z",activeLayer:"Envelope",meshes:[box(),mesh],curves:[reference],
    layers:[{name:"Default",color:[180,180,180]},{name:"Envelope",color:[200,90,80]}]},owners);
  return {text,mesh,owners};
}
export const ordinaryProjectFixture=()=>serializeOpenRhinoProjectStrict({name:"Ordinary Fixture",meshes:[box()],curves:[reference]});
export function retainedProjectFixture() {
  const cadLineReferences=readRetainedDxfAssets([{id:"dxfref-fixture",name:"Retained Plan.dxf",reference:{
    schema:"tomo.dxf-line-reference/1",unit:"m",
    layers:[{name:"0",color:[100,100,100],hidden:false,frozen:false,locked:false}],
    definitions:[{name:"Line",strokes:[{sourceOrdinal:0,layer:0,xy:[0,0,1,2],closed:false}],children:[]}],
    placements:[{sourceOrdinal:1,definition:0,layer:0,affine:[1,0,0,1,10,0,1,0]}],includeLayers:null,
  }}]);
  return serializeOpenRhinoProjectStrict({name:"Legacy retained Fixture",cadLineReferences,meshes:[box()],curves:[reference]});
}
