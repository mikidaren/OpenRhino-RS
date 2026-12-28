import {renderToStaticMarkup} from "react-dom/server";
import {describe,expect,it,vi} from "vitest";
import {CertifiedMassRows,observeInspectorMass} from "./ExactInspectorMassV2";
import {decodeInspectorMassV2,createInspectorMassReaderV2,type InspectorMassV2} from "../app/inspectorMassV2";
import type {KernelDisplayPickV2,KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
const pick:KernelDisplayPickV2={kind:"face",id:"f",bodyId:"box",documentId:"doc",revision:4};
const box:InspectorMassV2={volumeM3:24,areaM2:{method:"analytic_numeric",value:52},
  boundsM:{method:"analytic_numeric",minLo:[0,0,0],minHi:[0,0,0],maxLo:[2,3,4],maxHi:[2,3,4]}};
const wire=(prop:Partial<InspectorMassV2>={},extra:Record<string,unknown>={})=>JSON.stringify(
  {protocolVersion:2,documentId:"doc",revision:4,ok:true,result:{op:"inspect_mass_properties",entityId:"box",...box,...prop},...extra});
function promise<T>(){let resolve!:(v:T)=>void;const p=new Promise<T>(r=>resolve=r);return {p,resolve};}
describe("certified inspector",()=>{
  it("renders the actual receipt fields in the selected display unit",()=>{
    const value=decodeInspectorMassV2(wire(),pick)!;
    const html=renderToStaticMarkup(<CertifiedMassRows language="en" units="cm" value={value}/>);
    expect(html).toContain("24000000 cm³");expect(html).toContain("520000 cm²");expect(html).toContain("(200 cm, 300 cm, 400 cm)");
  });
  it("labels numerical SubD limit measurements as approximate, not analytic",()=>{
    const value=decodeInspectorMassV2(wire({volumeM3:3.2,volumeMethod:"numeric_integral",
      areaM2:{method:"numeric_integral",value:11},
      boundsM:{...box.boundsM!,method:"numeric_integral"}}),pick)!;
    const html=renderToStaticMarkup(<CertifiedMassRows language="en" units="m" value={value}/>);
    expect(html).toContain("≈ 3.2 m³");expect(html).toContain("≈ 11 m²");
    expect(html.match(/data-method="numeric_integral"/g)).toHaveLength(4);
    expect(html).not.toContain('data-method="analytic_numeric"');
  });
  it("keeps original SI interval endpoints and never renders null sheet volume as zero",()=>{
    const value=decodeInspectorMassV2(wire({volumeM3:null,areaM2:{method:"certified_interval",lower:1.234567890123456,upper:1.234567890123457}}),pick)!;
    const html=renderToStaticMarkup(<CertifiedMassRows language="en" units="mm" value={value}/>);
    expect(html).toContain("[1.234567890123456, 1.234567890123457] m²");expect(html).not.toContain("0 mm³");
    expect(html).toContain('data-method="unavailable"');
  });
  it("rejects wrong owner, revision, entity, malformed extrema and non-Rust replies",()=>{
    for(const data of [wire({}, {documentId:"former"}),wire({}, {revision:3}),wire({},{ok:false}),wire({}, {result:{op:"inspect_mass_properties",entityId:"wrong",...box}}),
      wire({boundsM:{...box.boundsM!,minHi:[1,0,0]}}),wire({areaM2:{method:"certified_interval",lower:1,upper:0}}),"null"]){
      expect(decodeInspectorMassV2(data,pick)).toBeUndefined();
    }
  });
  it("only dispatches after two frames, and drops a removed selection before a late response",async()=>{
    const frames=new Map<number,FrameRequestCallback>();let serial=0;
    const frame=(cb:FrameRequestCallback)=>{frames.set(++serial,cb);return serial;};
    const tick=()=>{const pending=[...frames.values()];frames.clear();pending.forEach(cb=>cb(0));};
    const wait=promise<InspectorMassV2>(),read=vi.fn(()=>wait.p),publish=vi.fn();
    const dwells=new Set<()=>void>(); const defer=(cb:()=>void)=>{dwells.add(cb);return ()=>{dwells.delete(cb);};};
    const observed=observeInspectorMass(pick,read,publish,frame,id=>{frames.delete(id);},defer);
    tick();expect(read).not.toHaveBeenCalled();tick();expect(read).not.toHaveBeenCalled();
    for(const run of dwells)run();dwells.clear();expect(read).toHaveBeenCalledTimes(1);
    observed();wait.resolve(box);await wait.p;expect(publish).not.toHaveBeenCalled();
    const stop=observeInspectorMass(pick,read,publish,frame,id=>{frames.delete(id);},defer);
    tick();tick();stop();expect(dwells.size).toBe(0);expect(read).toHaveBeenCalledTimes(1);
  });
  it("requires an authorized pick and drops replies after New, even at the same numerical revision",async()=>{
    const wait=promise<{kind:"reply";output:string}>();
    const send=vi.fn((_input:string)=>wait.p),owner={client:{send}},view:KernelReadProjectionV2={documentId:"doc",revision:4,caches:[],unavailable:[],undoDepth:0,redoDepth:0};
    let lease={documentId:"doc",revision:4};
    const binding={view,bodyEditSelection:(p:KernelDisplayPickV2)=>p===pick?{...lease,targets:[{kind:"body" as const,bodyId:p.bodyId}]}:undefined};
    const read=createInspectorMassReaderV2({active:()=>owner,current:()=>lease},binding);
    expect(await read({...pick},()=>false)).toBeUndefined();expect(send).not.toHaveBeenCalled();
    const current=read(pick,()=>false);await Promise.resolve();
    expect(JSON.parse(send.mock.calls[0]![0] as string)).toMatchObject({op:"inspect_mass_properties",entityId:"box",expectedRevision:4});
    lease={documentId:"new",revision:4};wait.resolve({kind:"reply",output:wire()});
    expect(await current).toBeUndefined();
  });
});
