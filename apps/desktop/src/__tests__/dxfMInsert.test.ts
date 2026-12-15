import {expect,it} from "vitest";
import {parseDxfText,cadDocumentToScene,CAD_INSERT_BUDGET_ERROR} from "../cad/tomoCad";

const ref = (tags:(string|number)[] = [], name="Bay") => [0,"INSERT",2,name,8,"Furniture",10,100,20,200,30,5,...tags];
const grid = [70,3,71,2,44,20,45,15];
function load(insert:(string|number)[], moreDefs:(string|number)[] = []) {
  return parseDxfText([0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"Bay",10,10,20,20,
    0,"LINE",8,"0",10,10,20,20,11,11,21,20,0,"ENDBLK",...moreDefs,0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",...insert,
    0,"LINE",8,"Loose",10,100,20,200,11,101,21,201,
    0,"ENDSEC",0,"EOF"].join("\n"));
}
const opts={unitScaleOverride:1,centerToOrigin:false};
const round = (n:number)=> Math.round(n*1e8)/1e8;

it("expands columns/rows about their insertion origin; rotation applies to spacing, scale only to the block",()=>{
  const doc=load(ref([...grid,41,2,42,2,43,3,50,90]));
  expect(doc.layers.find(l=>l.name==="Furniture")?.entityCount).toBe(6);
  const scene=cadDocumentToScene(doc,opts);
  const bay=scene.curves.filter(c=>c.layer==="Furniture").map(c=>c.points.map(p=>[round(p.x),round(p.y),round(p.z)]));
  expect(bay).toEqual([
    [[100,200,5],[100,202,5]], [[100,220,5],[100,222,5]], [[100,240,5],[100,242,5]],
    [[85,200,5],[85,202,5]], [[85,220,5],[85,222,5]], [[85,240,5],[85,242,5]],
  ]);
  expect(scene.curves).toHaveLength(7);
  expect(cadDocumentToScene(doc,{...opts,centerToOrigin:true}).originOffset).toEqual([93,221,0]);
});

it("composes parent placement with a nested grid without applying the child scale twice",()=>{
  const child=ref([70,2,71,2,44,4,45,-3,41,2,42,2,43,2,50,90]);
  const defs=[0,"BLOCK",2,"Row",10,100,20,200,30,5,...child,0,"ENDBLK"];
  const scene=cadDocumentToScene(load(ref([41,3,42,3,43,3,50,90],"Row"),defs),opts);
  expect(scene.curves.filter(c=>c.layer==="Furniture").map(c=>c.points.map(p=>[round(p.x),round(p.y),round(p.z)]))).toEqual([
    [[100,200,5],[94,200,5]], [[88,200,5],[82,200,5]],
    [[100,209,5],[94,209,5]], [[88,209,5],[82,209,5]],
  ]);
});

it("collapses exact coincident offsets but makes budget failures atomic",()=>{
  const doc=load(ref([70,30000,71,2,44,0,45,3]));
  expect(cadDocumentToScene(doc,opts).curves).toHaveLength(3);
  expect(()=>cadDocumentToScene(load(ref(grid)),opts,4)).toThrow(CAD_INSERT_BUDGET_ERROR);
});

it.each([[70,"not-a-count"],[70,2,44,"NaN"],[...grid,41,1,42,2],[...grid,210,1,220,0,230,0]])(
  "reports an unsupported array, never a lone first occurrence (%s)", (...tags) => {
    const doc=load(ref(tags));
    const scene=cadDocumentToScene(doc,opts);
    expect(scene.curves.map(c=>c.layer)).toEqual(["Loose"]);
    expect(doc.skippedMInsert).toBe(true);
    expect(scene.skippedMInsert).toBe(true);
    expect(scene.warnings.join(" ")).toMatch(/Skipped MINSERT/i);
  }
);

it("records conversion-only precision refusal separately from static preview",()=>{
  const doc=load(ref([70,2,44,1]));
  doc.entities[0]!.insertion=[1e20,0,0];
  expect(doc.skippedMInsert).toBeUndefined();
  const scene=cadDocumentToScene(doc,opts);
  expect(scene.skippedMInsert).toBe(true);
  expect(scene.curves.map(c=>c.layer)).toEqual(["Loose"]);
});
