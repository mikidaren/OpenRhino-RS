import {expect,it,vi} from "vitest";
// @ts-expect-error Test-only Vite raw import of the staged synthetic fixture.
import fixture from "../../../../section-plus-unpaired-l.dxf?raw";
import {TomoAIDrawingSheetPreview} from "./TomoAIDrawingSheetPreview";
import {createImportedDrawingSheetSession} from "../ai/importedDrawingSheetSession";
import {projectPairedDrawingSheet} from "../ai/projectPairedDrawingSheet";
import {readPairedDrawing} from "../ai/paired-drawing-evidence/read-paired-drawing.mjs";
import {loadSheetPreview} from "../ai/drawingSheetReadout";
import {loadManualSectionLinkView} from "../ai/manualSectionLinkView";
import {parseDxfText,cadDocumentToScene} from "../cad/tomoCad";
import {allocateCadIds} from "../cad/allocateCadIds";
import {captureCadDrawingBatch} from "../app/aiDrawingEvidence";
import {DocumentStore} from "../app/documentStore";

const h=vi.hoisted(()=>{
  let i=0;const slots:unknown[]=[];
  const slot=(value:()=>unknown)=>{const at=i++;if(!(at in slots))slots[at]=value();return at;};
  return {render(){i=0;},reset(){i=0;slots.length=0;},
    useRef<T>(value:T){return slots[slot(()=>({current:value}))] as {current:T};},
    useState<T>(value:T){const at=slot(()=>value);return [slots[at],(next:T)=>{slots[at]=next;}];},
  };
});
vi.mock("react",async original=>({...await original<typeof import("react")>(),useRef:h.useRef,useState:h.useState}));

type Node={type?:unknown;props?:{children?:unknown;onClick?:()=>unknown}};
const all=(x:unknown):Node[]=>Array.isArray(x)?x.flatMap(all):!x||typeof x!=="object"?[]:[x as Node,...all((x as Node).props?.children)];
const content=(x:unknown):string=>typeof x==="string"||typeof x==="number"?String(x):Array.isArray(x)?x.map(content).join(""):contentLeaf(x);
const contentLeaf=(x:unknown):string=>x&&typeof x==="object"?content((x as Node).props?.children):"";
const btn=(root:unknown, re:RegExp)=>all(root).find(n=>n.type==="button"&&re.test(content(n)));
const click=(root:unknown,re:RegExp)=>{
  const node=btn(root,re);
  expect(node?.props?.onClick).toBeTypeOf("function");
  return node!.props!.onClick!();
};

it("binds a real adopted DXF section on the current card, with local cancel and Undo expiry and no write controls",async()=>{
  h.reset();
  const store=new DocumentStore(),graph={},snapshot=()=>null;
  const gate=createImportedDrawingSheetSession(()=>({session:store.session,revision:store.revision,marker:store.marker,graph}),
    async (bytes,signal)=>{
      const report=await readPairedDrawing(bytes,signal);
      return report?projectPairedDrawingSheet(report):null;
    });
  store.subscribe(gate.expireOnDocumentChange);
  const file=new File([fixture],"section.dxf");
  const ticket=gate.begin(file),doc=parseDxfText(await file.text());
  const scene=allocateCadIds(cadDocumentToScene(doc,{}),[]),activate=gate.prepareAdoption(ticket);
  expect(store.commit({sceneCurves:scene.curves},snapshot,()=>{})).toBe(true);
  const batch=gate.captureAdoptedCadBatch(activate,()=>captureCadDrawingBatch(store.session,file.name,doc,{},scene));
  const profile=scene.curves.find(c=>c.layer==="PICK-EDITABLE-L")!,ids=[profile.id!];
  const lease=await loadSheetPreview(gate.reader),loadSectionLink=vi.fn(()=>loadManualSectionLinkView(gate,()=>{
    const {session,revision,marker}=store;
    return {sessionMarker:marker,drawing:{session,revision,batch,curveIds:ids,sceneCurves:store.getSnapshot().sceneCurves,unavailable:new Set()},
      selection:{session,revision,ownerIds:ids,contour:{source:profile,standalone:true,writable:true}}};
  }));
  const before=store.getSnapshot(), revision=store.revision;
  function render(experimental=true){h.render();return TomoAIDrawingSheetPreview({lease,zh:true,onAcknowledge:()=>{},onDismiss:()=>{},loadSectionLink:experimental?loadSectionLink:undefined});}
  expect(btn(render(false),/关联所选轮廓/)).toBeUndefined();
  expect(loadSectionLink).not.toHaveBeenCalled();
  await click(render(),/关联所选轮廓/);
  expect(content(render())).toContain("未自动推断");
  click(render(),/A-A.*L01.*L02/);
  expect(content(render())).toContain("3.2 m");
  expect(content(render())).toContain("#61 · E040");
  expect(content(render())).toContain("不是模型基准");
  expect(btn(render(),/Run|Confirm|运行|确认/)).toBeUndefined();
  expect(store.getSnapshot()).toBe(before);expect(store.revision).toBe(revision);
  click(render(),/取消关联/);
  expect(content(render())).not.toContain("不是模型基准");
  await click(render(),/关联所选轮廓/);
  expect(store.undo(snapshot,()=>{})).toBe(true);
  expect(content(render())).toContain("旧关联作废");
  expect(btn(render(),/A-A.*L01.*L02/)).toBeUndefined();
});
