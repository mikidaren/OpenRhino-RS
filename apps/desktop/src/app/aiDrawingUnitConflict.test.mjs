import {expect,it,vi} from "vitest";
import {parseDxfText,cadDocumentToScene} from "../cad/tomoCad";
import {allocateCadIds} from "../cad/allocateCadIds";
import {captureCadDrawingBatch,prepareDrawingExtrusion} from "./aiDrawingEvidence";

const note="MODEL COORDINATE UNITS: ";
const fixture=(declaration,header=4,tags=[],repeatHeader=false)=>[0,"SECTION",2,"HEADER",9,"$INSUNITS",70,header,
  ...(repeatHeader?[9,"$INSUNITS",70,header]:[]),0,"ENDSEC",0,"SECTION",2,"ENTITIES",
  0,"LWPOLYLINE",5,"1A",8,"PLAN",90,4,70,1,
  10,0,20,0,10,6000,20,0,10,6000,20,4000,10,0,20,4000,
  ...(declaration?[0,"TEXT",5,"1B",8,"UNITS",1,declaration,10,10,20,10,40,3,...tags]:[]),
  0,"ENDSEC",0,"EOF"].join("\n");

function useFile(text,options={}){
  const doc=parseDxfText(text);
  const scene=allocateCadIds(cadDocumentToScene(doc,options),[]);
  const session={},batch=captureCadDrawingBatch(session,"synthetic.dxf",doc,options,scene);
  const state={session,revision:7,batch,curveIds:[scene.curves[0].id],sceneCurves:scene.curves,unavailable:new Set()};
  const publish=vi.fn(()=>true);
  return {doc,scene,state,publish,prepare:()=>prepareDrawingExtrusion("3 m",()=>state,publish)};
}

it.each([[[]],[[67,0,410,"Model"]]])("blocks the selected-profile shortcut for a real header vs model note contradiction (%j)",tags=>{
  const result=useFile(fixture(note+"cm",4,tags));
  expect(result.scene.curves).toHaveLength(1); // ordinary import still available
  expect(result.prepare()).toEqual({kind:"blocked",reason:"units"});
  expect(result.publish).not.toHaveBeenCalled();
});

it.each([[note+"mm",[]],[null,[]],[note+"unsupported",[]],[note+"cm",[67,1]], [note+"cm",[410,"Layout1"]], [note+"cm",[330,"AB"]], [note+"cm",[1,note+"mm"]]])(
  "retains the existing declared scale for agreeing, missing or out-of-scope notes (%s, %j)", (declaration,tags)=>{
    const result=useFile(fixture(declaration,4,tags));
    expect(result.prepare()).toMatchObject({kind:"ready",heightMetres:3,volume:72});
  });

it("does not promote a unitless file or a user-import override to drawing authority",()=>{
  expect(useFile(fixture(note+"cm",0)).prepare()).toEqual({kind:"blocked",reason:"units"});
  const override=useFile(fixture(note+"cm"),{unitScaleOverride:.01});
  expect(override.scene.stats.scaleApplied).toBe(.01);
  expect(override.scene.curves).toHaveLength(1);
  expect(override.prepare()).toEqual({kind:"blocked",reason:"units"});
});

it("leaves duplicate consistent header handling unchanged in the direct parser",()=>{
  const result=useFile(fixture(note+"cm",4,[],true));
  expect(result.prepare()).toMatchObject({kind:"ready",heightMetres:3,volume:72});
});

it("expires an old good preview when the source batch is replaced by conflicted evidence, even with old IDs retained",()=>{
  const result=useFile(fixture(note+"mm"));
  const staged=result.prepare();
  expect(staged.kind).toBe("ready");
  const replaced=useFile(fixture(note+"cm"));
  result.state.batch={...replaced.state.batch,session:result.state.session};
  expect(staged.confirm()).toBe(false);
  expect(result.prepare()).toEqual({kind:"blocked",reason:"units"});
  expect(result.publish).not.toHaveBeenCalled();
});
