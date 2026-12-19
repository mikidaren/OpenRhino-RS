import {expect,it} from "vitest";
import {persistedCurveGraph} from "./fixtures/curveBlueprintContracts";
// @ts-expect-error -- Shared Vite ?raw survey fixture.
import rawSquare from "../../../../crates/tomo-geom/tests/fixtures/survey-square.json?raw";

it("keeps the historical literal survey profile and Loft inputs for native refusal replay",()=>{
  const {x,y,side,height}=JSON.parse(rawSquare) as Record<string,number>;
  const legacy=persistedCurveGraph("legacySurvey"),loft=persistedCurveGraph("legacySurveyLoft");
  expect(legacy.nodes[0].kind).toBe("solid.extrude");
  expect(legacy.nodes[0].params.curve).toMatchObject({kind:"Curve",value:{closed:true,points:[
    {x,y,z:0},{x:x+side,y,z:0},{x:x+side,y:y+side,z:0},{x,y:y+side,z:0},
  ]}});
  expect(loft.nodes[0].params.b).toMatchObject({kind:"Curve",value:{closed:true,points:[
    {x,y,z:height},{x:x+side,y,z:height},{x:x+side,y:y+side,z:height},{x,y:y+side,z:height},
  ]}});
  expect(loft.nodes[0].params.cap).toEqual({kind:"Bool",value:true});
});
it("keeps a separate equivalently surveyed wired authored-polyline graph",()=>{
  const graph=persistedCurveGraph("wiredSurvey");
  expect(graph.nodes[0].kind).toBe("curve.polyline");
  expect(graph.wires).toContainEqual({id:"post-curve",from_node:"profile",from_pin:"curve",to_node:"post",to_pin:"curve"});
  expect(graph.nodes[1].params.curve).toBeUndefined();
  // Exact closure/measurements and signed/reversed profile command are verified in Rust.
});
