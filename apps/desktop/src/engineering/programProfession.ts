/** Native collaboration receipts only. The renderer never estimates program
 * quantities, synthesizes anchors, or treats unopened SHA pins as geometry. */
import type { Manifest, Profession, EngineeringScope } from "./stageBridge";

export const PROFESSIONS = ["planning","architecture","landscape","construction"] as const satisfies readonly Profession[];
export const isRecord = (v:unknown):v is Record<string,unknown>=>!!v&&typeof v==="object"&&!Array.isArray(v);
export const isSha = (v:unknown):v is string=>typeof v==="string"&&/^[0-9a-f]{64}$/.test(v);
export const isOwnedId = (v:unknown):v is string=>typeof v==="string"&&/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(v);
const nonempty=(v:unknown):v is string=>typeof v==="string"&&v.trim().length>0;
const strings=(v:unknown):v is string[]=>Array.isArray(v)&&v.every(x=>typeof x==="string");
const finite=(v:unknown):v is number=>typeof v==="number"&&Number.isFinite(v);
const integer=(v:unknown):v is number=>typeof v==="number"&&Number.isSafeInteger(v)&&v>=0;
const options=<T extends string>(v:unknown,values:readonly T[]):v is T=>typeof v==="string"&&(values as readonly string[]).includes(v);

export type Metric="floorAreaM2"|"volumeM3"|"heightM"|"far"|"count";
const METRICS=["floorAreaM2","volumeM3","heightM","far","count"] as const;
const STATUSES=["pass","fail","unverified","unlanded"] as const;
export type MetricStatus=typeof STATUSES[number];
export type SpatialClass="IFCPROJECT"|"IFCSITE"|"IFCBUILDING"|"IFCBUILDINGSTOREY"|"IFCSPACE";
export type SpatialRef={sourceSha256:string;class:SpatialClass;globalId:string};
const NATIVE_KINDS=["entity","body","object","layer","group","instance","face"] as const;
const SPATIAL_CLASSES=["IFCPROJECT","IFCSITE","IFCBUILDING","IFCBUILDINGSTOREY","IFCSPACE"] as const;
export type NativeSelector={kind:typeof NATIVE_KINDS[number];id:string;bodyId?:string|null};
export type ProgramBinding={native?:NativeSelector|null;ifc?:SpatialRef|null};
export type ProgramTarget={min?:number|null;max?:number|null;tolerance?:number};
type Requirement={id:string;label:string;metric:Metric;target:ProgramTarget;bindings:ProgramBinding[];denominatorBindings?:ProgramBinding[]};
type ProgramSpace={id:string;label:string;bindings:ProgramBinding[]};
export type ProgramBrief={schema:"tomo.program-brief/1";id:string;title:string;requirements:Requirement[];spaceRegistry?:ProgramSpace[]};
export type ProgramInterval={lower:number;upper:number};
export type ProgramRow={requirementId:string;label:string;metric:Metric;target:ProgramTarget;measured:ProgramInterval|null;difference:ProgramInterval|null;status:MetricStatus;issues:string[];rootIds:string[];sourceRefs:SpatialRef[]};
export type ProgramReport={schema:"tomo.program-report/1";briefId:string;revision:number;rows:ProgramRow[];unlandedRequirements:string[];unassignedNativeRoots:string[];unassignedSpatial:SpatialRef[];unassignedSpaces:string[]};
const spatial=(v:unknown):v is SpatialRef=>isRecord(v)&&isSha(v.sourceSha256)&&options(v.class,SPATIAL_CLASSES)&&nonempty(v.globalId);
function binding(v:unknown):v is ProgramBinding {
    if(!isRecord(v)||v.native==null&&v.ifc==null)return false;
    const n=v.native;
    return (n==null||isRecord(n)&&options(n.kind,NATIVE_KINDS)&&nonempty(n.id)&&
        (n.kind==="face"?nonempty(n.bodyId):n.bodyId==null))&&(v.ifc==null||spatial(v.ifc));
}
function target(v:unknown):v is ProgramTarget{
    return isRecord(v)&&(v.min!=null||v.max!=null)&&
        (v.min==null||finite(v.min)&&v.min>=0)&&(v.max==null||finite(v.max)&&v.max>=0)&&
        !(finite(v.min)&&finite(v.max)&&v.min>v.max)&&(v.tolerance===undefined||finite(v.tolerance)&&v.tolerance>=0);
}
function requirement(v:unknown):v is Requirement{
    return isRecord(v)&&nonempty(v.id)&&nonempty(v.label)&&options(v.metric,METRICS)&&target(v.target)&&
        Array.isArray(v.bindings)&&v.bindings.every(binding)&&
        (v.denominatorBindings===undefined||Array.isArray(v.denominatorBindings)&&v.denominatorBindings.every(binding)&&
          (v.metric==="far"||v.denominatorBindings.length===0));
}
function programSpace(v:unknown):v is ProgramSpace{
    return isRecord(v)&&nonempty(v.id)&&nonempty(v.label)&&Array.isArray(v.bindings)&&v.bindings.every(binding);
}
export function decodeBrief(value:unknown):ProgramBrief{
    if(!isRecord(value)||value.schema!=="tomo.program-brief/1"||!nonempty(value.id)||!nonempty(value.title)||
       !Array.isArray(value.requirements)||!value.requirements.every(requirement)||
       (value.spaceRegistry!==undefined&&(!Array.isArray(value.spaceRegistry)||!value.spaceRegistry.every(programSpace))))
        throw Error("Expected a versioned tomo.program-brief/1 with explicit valid native/IFC bindings and targets.");
    const ids=value.requirements.map(r=>r.id);
    if(new Set(ids).size!==ids.length)throw Error("Duplicate requirement ID.");
    return value as unknown as ProgramBrief;
}
const interval=(v:unknown):v is ProgramInterval|null=>v===null||
    isRecord(v)&&finite(v.lower)&&finite(v.upper)&&v.lower<=v.upper;
function row(v:unknown):v is ProgramRow{
    return isRecord(v)&&nonempty(v.requirementId)&&nonempty(v.label)&&options(v.metric,METRICS)&&target(v.target)&&
        interval(v.measured)&&interval(v.difference)&&options(v.status,STATUSES)&&strings(v.issues)&&strings(v.rootIds)&&
        Array.isArray(v.sourceRefs)&&v.sourceRefs.every(spatial);
}
export function decodeReport(value:unknown,revision:number):ProgramReport{
    if(!isRecord(value)||value.schema!=="tomo.program-report/1"||value.revision!==revision||!nonempty(value.briefId)||
       !Array.isArray(value.rows)||!value.rows.every(row)||!strings(value.unlandedRequirements)||
       !strings(value.unassignedNativeRoots)||!strings(value.unassignedSpaces)||
       !Array.isArray(value.unassignedSpatial)||!value.unassignedSpatial.every(spatial))
        throw Error("Native program report did not match the current revision or typed quantity schema.");
    return value as unknown as ProgramReport;
}
export const unit=(metric:Metric)=>({floorAreaM2:"m²",volumeM3:"m³",heightM:"m",far:"",count:""}[metric]);
const number=(n:number)=>new Intl.NumberFormat(undefined,{maximumFractionDigits:5}).format(n);
export function intervalText(v:ProgramInterval|null,metric:Metric):string{
    if(v===null)return "—";
    return (v.lower===v.upper?number(v.lower):number(v.lower)+" – "+number(v.upper))+(unit(metric)?" "+unit(metric):"");
}
export function targetText(v:ProgramTarget,metric:Metric):string{
    const range=v.min==null?"≤ "+number(v.max!):v.max==null?"≥ "+number(v.min):
        v.min===v.max?number(v.min):number(v.min)+" – "+number(v.max);
    return range+(unit(metric)?" "+unit(metric):"")+" ±"+number(v.tolerance??0);
}
export type ScopePin={documentId:string;revision:number};
export function pin(scope:EngineeringScope|undefined,write=false):ScopePin{
    if(!scope||!isOwnedId(scope.documentId)||!integer(scope.revision)||(write&&!scope.ready))
        throw Error("No eligible live native document revision.");
    return {documentId:scope.documentId,revision:scope.revision};
}
export function samePin(expected:ScopePin,current:EngineeringScope|undefined,write=false){
    return !!current&&expected.documentId===current.documentId&&expected.revision===current.revision&&(!write||current.ready);
}
export function guardPin(expected:ScopePin,current:()=>EngineeringScope|undefined,write=false){
    if(!samePin(expected,current(),write))throw Error("Native scope changed; refresh the current receipt.");
}
export async function pinnedRead<T>(current:()=>EngineeringScope|undefined,read:(p:ScopePin)=>Promise<T>):Promise<{pin:ScopePin;value:T}>{
    const expected=pin(current());const value=await read(expected);guardPin(expected,current);return {pin:expected,value};
}

export type Anchor={id:string;sourceProfession:Profession;sourceProjectId:string;sourceNativeId?:string|null;targetProfession:Profession;targetProjectId:string;targetNativeId:string};
function isAnchor(v:unknown):v is Anchor{
    return isRecord(v)&&nonempty(v.id)&&options(v.sourceProfession,PROFESSIONS)&&options(v.targetProfession,PROFESSIONS)&&
        v.sourceProfession!==v.targetProfession&&isOwnedId(v.sourceProjectId)&&isOwnedId(v.targetProjectId)&&
        (v.sourceNativeId==null||nonempty(v.sourceNativeId))&&nonempty(v.targetNativeId);
}
export function decodeManifest(value:unknown):Manifest{
    if(!isRecord(value)||value.schema!=="tomo.profession-project/1"||!isOwnedId(value.bundleId)||
       !integer(value.generation)||value.generation<1||!Array.isArray(value.sections)||value.sections.length!==4||
       !value.sections.every(r=>isRecord(r)&&options(r.profession,PROFESSIONS)&&isOwnedId(r.projectId)&&
         integer(r.byteLength)&&r.byteLength>0&&isSha(r.sha256))||
       new Set(value.sections.map(r=>r.profession)).size!==4||new Set(value.sections.map(r=>r.projectId)).size!==4||
       !Array.isArray(value.anchors)||!value.anchors.every(isAnchor))
       throw Error("Native profession manifest did not verify.");
    const sections=value.sections as {profession:Profession;projectId:string}[];
    const anchors=value.anchors as Anchor[];
    if(new Set(anchors.map(a=>a.id)).size!==anchors.length||anchors.some(a=>
        sections.find(s=>s.profession===a.sourceProfession)?.projectId!==a.sourceProjectId||
        sections.find(s=>s.profession===a.targetProfession)?.projectId!==a.targetProjectId))
        throw Error("Native anchor endpoints do not bind this manifest.");
    return value as unknown as Manifest;
}
export function decodeAnchorInput(text:string,sourceProjects:Record<Profession,string>):Anchor[]{
    const value:unknown=JSON.parse(text);
    if(!Array.isArray(value)||!value.every(isAnchor)||new Set(value.map(a=>a.id)).size!==value.length||
       value.some(a=>sourceProjects[a.sourceProfession]!==a.sourceProjectId||sourceProjects[a.targetProfession]!==a.targetProjectId))
        throw Error("Anchors must use explicit stable IDs and exactly the four selected source projects.");
    return value;
}
export function manifestKey(m:Manifest){
    return JSON.stringify([m.schema,m.bundleId,m.generation,m.sections.map(s=>[s.profession,s.projectId,s.byteLength,s.sha256]),
        (m.anchors as Anchor[]).map(a=>[a.id,a.sourceProfession,a.sourceProjectId,a.sourceNativeId??null,a.targetProfession,a.targetProjectId,a.targetNativeId])]);
}
export type Baseline={manifest:Manifest;manifestSha256:string};
export function decodeBaseline(value:unknown,expectedBundleId:string):Baseline{
    if(!isRecord(value)||!isSha(value.manifestSha256))throw Error("Native baseline SHA is unavailable.");
    const manifest=decodeManifest(value.manifest);
    if(manifest.bundleId!==expectedBundleId)throw Error("Native baseline belongs to another bundle.");
    return {manifest,manifestSha256:value.manifestSha256};
}
export type AnchorEndpointStatus="notLoaded"|"verified"|"stale"|"ambiguous";
const ENDPOINT_STATES=["notLoaded","verified","stale","ambiguous"] as const;
export type AnchorStatus={id:string;source:AnchorEndpointStatus;target:AnchorEndpointStatus};
export type SectionInspection={profession:Profession;projectId:string;sha256:string;revision:number;historyDepths:[number,number];bodyCount:number;vertexCount:number;edgeCount:number;faceCount:number;shellCount:number;objectCount:number;instanceCount:number;definitionCount:number};
export type Inspection={manifest:Manifest;sections:SectionInspection[];anchorEndpoints:AnchorStatus[]};
const isAnchorStatus=(v:unknown):v is AnchorStatus=>isRecord(v)&&nonempty(v.id)&&options(v.source,ENDPOINT_STATES)&&options(v.target,ENDPOINT_STATES);
export function decodeInspection(value:unknown,expected:Manifest):Inspection{
    if(!isRecord(value)||!Array.isArray(value.sections)||value.sections.length!==4||
      !Array.isArray(value.anchorEndpoints)||!value.anchorEndpoints.every(isAnchorStatus))
      throw Error("Invalid native full-inspection receipt.");
    const manifest=decodeManifest(value.manifest);
    if(manifestKey(manifest)!==manifestKey(expected))throw Error("Profession archive changed during full inspection.");
    const counters=["revision","bodyCount","vertexCount","edgeCount","faceCount","shellCount","objectCount","instanceCount","definitionCount"];
    if(!value.sections.every(row=>isRecord(row)&&options(row.profession,PROFESSIONS)&&
        counters.every(k=>integer(row[k]))&&Array.isArray(row.historyDepths)&&row.historyDepths.length===2&&row.historyDepths.every(integer)&&
        manifest.sections.some(s=>s.profession===row.profession&&s.projectId===row.projectId&&s.sha256===row.sha256))||
        new Set(value.sections.map(row=>row.profession)).size!==4)
        throw Error("Inspection does not match the pinned four native compartments.");
    const anchorIds=new Set((manifest.anchors as Anchor[]).map(anchor=>anchor.id));
    if(value.anchorEndpoints.length!==anchorIds.size||
        new Set(value.anchorEndpoints.map(row=>row.id)).size!==anchorIds.size||
        value.anchorEndpoints.some(row=>!anchorIds.has(row.id)))
        throw Error("Inspection anchor receipt does not match the pinned manifest.");
    return {manifest,sections:value.sections as SectionInspection[],anchorEndpoints:value.anchorEndpoints};
}
export function readBriefReceipt(value:unknown,revision:number){
    if(!isRecord(value)||value.revision!==revision||!isSha(value.briefSha256))throw Error("Native brief-setting receipt did not correlate.");
    return {brief:decodeBrief(value.brief),briefSha256:value.briefSha256,
        professionManifest:value.professionManifest==null?undefined:decodeManifest(value.professionManifest)};
}


// Narrow typed native boundary adapters. They intentionally accept the real
// Tauri invoke function as a port so asynchronous stale receipt behavior can
// be tested without a real project or a manufactured geometry result.
type NativeInvoke=typeof import("@tauri-apps/api/core").invoke;
export async function requestProgramReport(current:()=>EngineeringScope|undefined,call:NativeInvoke){
    return pinnedRead(current,async(expected)=>decodeReport(
        await call("project_library_program_report_v1",{documentId:expected.documentId,expectedRevision:expected.revision}),expected.revision));
}
export async function requestProgramBriefSet(current:()=>EngineeringScope|undefined,call:NativeInvoke,
    expected:ScopePin,brief:ProgramBrief,priorSha?:string){
    guardPin(expected,current,true);
    if(priorSha!==undefined&&!isSha(priorSha))throw Error("Invalid prior native brief digest.");
    const receipt=readBriefReceipt(await call("project_library_program_brief_set_v1",{
        documentId:expected.documentId,expectedRevision:expected.revision,expectedBriefSha256:priorSha??null,brief,
    }),expected.revision);
    guardPin(expected,current,true);
    if(receipt.brief.id!==brief.id)throw Error("Native brief-setting receipt belongs to a different brief.");
    return receipt;
}
export async function requestBaseline(id:string,call:NativeInvoke):Promise<Baseline>{
    if(!isOwnedId(id))throw Error("Use an app-owned profession bundle UUID.");
    return decodeBaseline(await call("project_library_discipline_baseline_v1",{bundleId:id}),id);
}
export async function requestInspection(expected:Manifest,call:NativeInvoke):Promise<Inspection>{
    return decodeInspection(await call("project_library_profession_inspect_v1",{bundleId:expected.bundleId}),expected);
}
export async function highlightNativeRoots(current:()=>EngineeringScope|undefined,expected:ScopePin,ids:readonly string[],
    highlight:(scope:ScopePin,ids:readonly string[])=>boolean|Promise<boolean>):Promise<boolean>{
    guardPin(expected,current);
    if(!ids.length)return false;
    const result=await highlight(expected,ids);
    guardPin(expected,current);
    return result;
}
