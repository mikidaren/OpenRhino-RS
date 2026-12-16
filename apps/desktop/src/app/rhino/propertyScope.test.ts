import {expect,it} from "vitest";
import {planPropertyScope} from "./propertyScope";
const box={id:"box"}, sphere={id:"sphere"}, curve={id:"arc"};
const scene={meshes:[box,sphere],curves:[curve],selectedMeshIds:[],selectedCurveIds:["arc"],blockedMeshIds:[],blockedCurveIds:[]};
it("What never appends a scene overview to valid curve detail",()=>{
  expect(planPropertyScope("What",scene)).toMatchObject({kind:"measure",meshes:[],curves:[curve]});
});
it.each(["Volume","Area","BoundingBox"] as const)("%s never falls back to an unselected solid from a curve pick",command=>{
  expect(planPropertyScope(command,scene)).toMatchObject({kind:"curvesUnsupported",curveCount:1});
});
it("reports only the selected solid and explicitly skips mixed-in curves for Area/Volume",()=>{
  for(const command of ["Area","Volume"] as const)
    expect(planPropertyScope(command,{...scene,selectedMeshIds:["sphere"]})).toMatchObject({
      kind:"measure",meshes:[sphere],excludedCurves:1,
    });
  expect(planPropertyScope("BoundingBox",{...scene,selectedMeshIds:["sphere"]})).toMatchObject({kind:"curvesUnsupported"});
  expect(planPropertyScope("What",{...scene,selectedMeshIds:["sphere"]})).toMatchObject({kind:"measure",meshes:[sphere],curves:[curve]});
});
it("does not authorize a scene-wide measurement from a stale or protected selection",()=>{
  expect(planPropertyScope("Volume",{...scene,selectedMeshIds:["missing","box"],blockedMeshIds:["box"],blockedCurveIds:["arc"]})).toMatchObject({kind:"unavailable"});
});
it("preserves explicit no-selection overview and scene mesh measurements",()=>{
  const none={...scene,selectedCurveIds:[]};
  expect(planPropertyScope("What",none)).toMatchObject({kind:"overview",meshCount:2,curveCount:1});
  expect(planPropertyScope("What",{...none,meshes:[]})).toMatchObject({kind:"overview",meshCount:0,curveCount:1});
  expect(planPropertyScope("Volume",none)).toMatchObject({kind:"measure",meshes:[box,sphere],curves:[]});
});

it("filters actual protected objects in a mixed selection without broadening it",()=>{
  expect(planPropertyScope("What",{...scene,selectedMeshIds:["box","sphere"],blockedMeshIds:["box"],blockedCurveIds:["arc"]})).toMatchObject({
    kind:"measure",meshes:[sphere],curves:[],
  });
  expect(planPropertyScope("Area",{...scene,selectedMeshIds:["box"],blockedMeshIds:["box"]})).toMatchObject({
    kind:"curvesUnsupported",
  });
});
