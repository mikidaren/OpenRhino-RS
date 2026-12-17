import type {Vec3} from "../../types/blueprint";
import type {DocumentStore} from "../documentStore";
import {describeSketchRectangleBoxShape} from "./sketchRectangleExactPullScaffold";
import {currentSketchRectangleBirth,type SketchRectangleBirth} from "./sketchRectanglePlaneBirth";

/** Preflight only the existing isolated exact-P target before assigning
 * Rectangle ownership. It does not issue a ticket or change either P tool. */
export function reserveSketchRectangleTicket(input:{
  scene:ReturnType<DocumentStore<unknown>["getSnapshot"]>;session:object;
  birth?:SketchRectangleBirth;plane:SketchRectangleBirth["plane"];hasExtras:boolean;
  corners:readonly Vec3[];layer:string;normal:readonly number[]|undefined;
}) {
  const {scene,birth,session,plane,normal}=input;
  return !input.hasExtras&&!!input.layer&&normal?.length===3&&normal[0]===0&&normal[1]===0&&normal[2]===1&&
    currentSketchRectangleBirth(birth,session,plane)&&!scene.exactRegistry&&!scene.sceneMeshes.length&&
    !scene.sceneCurves.length&&!scene.sketchRectangleOwners.length&&!scene.cadLineReferences.length&&
    !!describeSketchRectangleBoxShape(input.corners.map(({x,y,z})=>[x,y,z]));
}

/** Assign a fresh Rectangle once. A reserved exact source must not fall
 * through to the region or generic display when ticket creation refuses. */
export function routeSketchRectangleAuthoring(input:Parameters<typeof reserveSketchRectangleTicket>[0],actions:{
  region?:()=>boolean|undefined;
  explicitRegionPilot:boolean;
  ticket(retainSplitRim:boolean):unknown;
}):"region"|"ticket"|"ordinary"|"refused" {
  if(actions.region&&!actions.explicitRegionPilot&&reserveSketchRectangleTicket(input))
    return actions.ticket(true)?"ticket":"refused";
  if(actions.region)return actions.region()?"region":"ordinary";
  return actions.ticket(false)?"ticket":"ordinary";
}
