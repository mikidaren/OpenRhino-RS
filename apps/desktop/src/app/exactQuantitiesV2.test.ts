import {expect,it} from "vitest";
import {collectQuantityTargets, formatQuantity} from "./exactQuantitiesV2";
it("keeps native face identities and mixed body, curve and occurrence selections",()=>{
  const snapshot={body:{intent:"subObject",pick:{bodyId:"wall",id:"face",kind:"face"}},group:{bodies:[{bodyId:"box"}],curves:[{entityId:"line"}]},drawingOccurrences:["block"]};
  expect(collectQuantityTargets(snapshot as never)).toEqual([{kind:"face",bodyId:"wall",id:"face"},{kind:"body",id:"box"},{kind:"curve",id:"line"},{kind:"instance",id:"block"}]);
});
it("formats dimensional values in document units",()=>{
  expect(formatQuantity({method:"analytic_numeric",value:2},2,"mm")).toBe("2000000 mm²");
  expect(formatQuantity({method:"analytic_numeric",value:1},3,"cm")).toBe("1000000 cm³");
  expect(formatQuantity({method:"analytic_numeric",value:0.3048},1,"ft")).toBe("1 ft");
  expect(formatQuantity({method:"analytic_numeric",value:0.0254},1,"in")).toBe("1 in");
});
it("pins native reports to document and revision and never publishes a late reply",async()=>{
  const {readQuantities}=await import("./exactQuantitiesV2");
  let lease={documentId:"d",revision:4};
  let finish!:(r:unknown)=>void;
  const owner={client:{send:()=>new Promise(resolve=>{finish=resolve;})}};
  const session={active:()=>owner,current:()=>lease} as never;
  const request=readQuantities(session,lease,[{kind:"body",id:"box"}]);
  lease={documentId:"d",revision:5};
  finish({kind:"reply",output:JSON.stringify({ok:true,protocolVersion:2,documentId:"d",revision:4,result:{op:"inspect_mass_properties",report:{schema:"tomo.quantities/1"}}})});
  expect(await request).toBeUndefined();
});
