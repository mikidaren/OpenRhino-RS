import type {NativeWallThicknessBindingV1} from "../types/blueprint";
import type {KernelSessionV2TransportReceipt} from "../api/kernelSessionV2";
import {readNativeWallControlsV1} from "../core/blueprint/nativeWallControlMetadataV1";

type Lease=Readonly<{documentId:string;revision:number}>;
type Owner={documentId:string;client:{send(raw:string):Promise<KernelSessionV2TransportReceipt>};
  controller:{canSave():boolean;execute(lease:Lease,command:unknown):Promise<{kind:string;message?:string;code?:string}>}};
export type WallControlScopeV2={active():Owner|undefined;current():Lease|undefined|null};
export type WallControlStateV2={binding:NativeWallThicknessBindingV1;thickness_mm:number;affected_instances:string[]};
type Query={kind:"bind";definition:string;object:string;axis:"x"|"y"}|{kind:"read";binding:NativeWallThicknessBindingV1}|
  {kind:"preview";binding:NativeWallThicknessBindingV1;expected_instances:string[];new_thickness_mm:number};
export type WallControlReadV2={state:WallControlStateV2;lease:Lease};

export async function inspectWallControlV2(scope:WallControlScopeV2, query:Query):Promise<WallControlReadV2>{
  const owner=scope.active(),lease=scope.current();
  if(!owner||!lease||owner.documentId!==lease.documentId)throw Error("Native document unavailable.");
  const response=await owner.client.send(JSON.stringify({protocolVersion:2,documentId:lease.documentId,
    expectedRevision:lease.revision,op:"inspect_definition_wall_thickness",query}));
  const current=scope.current();
  if(scope.active()!==owner||current?.documentId!==lease.documentId||current.revision!==lease.revision)throw Error("Document changed; refresh the control.");
  if(response.kind!=="reply")throw Error(`Native wall control read unavailable: ${response.code}.`);
  const r=JSON.parse(response.output);
  if(r.ok!==true||r.documentId!==lease.documentId||r.revision!==lease.revision||r.result?.op!=="inspect_definition_wall_thickness")
    throw Error(r.error?.message??"Native wall control unavailable.");
  const state=r.result.state, binding=readNativeWallControlsV1([state?.binding])?.[0];
  if(!binding||!Number.isSafeInteger(state.thickness_mm)||!Array.isArray(state.affected_instances)||
    !state.affected_instances.length||!state.affected_instances.every((id:unknown)=>typeof id==="string"))
    throw Error("Invalid native wall control result.");
  return {state:{binding,thickness_mm:state.thickness_mm,affected_instances:state.affected_instances},lease};
}

export type WallControlPreviewV2={base:WallControlReadV2;candidate:WallControlReadV2};
export async function previewWallThicknessV2(scope:WallControlScopeV2,base:WallControlReadV2,newThicknessMm:number):Promise<WallControlPreviewV2>{
  if(!Number.isSafeInteger(newThicknessMm)||newThicknessMm===base.state.thickness_mm)throw Error("Choose a different whole-millimetre thickness.");
  const {binding,affected_instances}=base.state;
  const candidate=await inspectWallControlV2(scope,{kind:"preview",binding,expected_instances:affected_instances,new_thickness_mm:newThicknessMm});
  if(candidate.lease.documentId!==base.lease.documentId||candidate.lease.revision!==base.lease.revision||
    candidate.state.thickness_mm!==newThicknessMm||
    JSON.stringify(candidate.state.binding)!==JSON.stringify(binding)||
    JSON.stringify(candidate.state.affected_instances)!==JSON.stringify(affected_instances))
    throw Error("Native candidate differs from the current control.");
  return {base,candidate};
}

/** Apply one explicitly reviewed native candidate to the same live revision. */
export async function applyWallThicknessV2(scope:WallControlScopeV2,preview:WallControlPreviewV2){
  const read=preview.base,newThicknessMm=preview.candidate.state.thickness_mm;
  const owner=scope.active(),lease=scope.current();
  if(!owner||!lease||lease.documentId!==read.lease.documentId||lease.revision!==read.lease.revision||
    owner.documentId!==lease.documentId||!owner.controller.canSave())
    throw Error("Document changed; refresh the wall control.");
  const {binding,affected_instances}=read.state;
  if(!Number.isSafeInteger(newThicknessMm)||newThicknessMm===read.state.thickness_mm)throw Error("Choose a different whole-millimetre thickness.");
  const reply=await owner.controller.execute(lease,{type:"document_edit",edit:{kind:"block",edit:{
    operation:"set_wall_thickness",binding,expected_instances:affected_instances,new_thickness_mm:newThicknessMm}}});
  if(reply.kind!=="published")throw Error(reply.message??reply.code??"Native wall edit not confirmed.");
}