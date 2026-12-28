import type {NativeWallThicknessBindingV1} from "../types/blueprint";
import type {KernelSessionV2TransportReceipt} from "../api/kernelSessionV2";
import {readNativeWallControlsV1} from "../core/blueprint/nativeWallControlMetadataV1";

type Lease=Readonly<{documentId:string;revision:number}>;
type Owner={documentId:string;client:{send(raw:string):Promise<KernelSessionV2TransportReceipt>};
  controller:{canSave():boolean;execute(lease:Lease,command:unknown):Promise<{kind:string;message?:string;code?:string}>}};
export type WallControlScopeV2={active():Owner|undefined;current():Lease|undefined|null};
export type WallControlStateV2={binding:NativeWallThicknessBindingV1;thickness_mm:number;affected_instances:string[]};
type Query={kind:"bind";definition:string;object:string;axis:"x"|"y"}|{kind:"read";binding:NativeWallThicknessBindingV1};
export type WallControlReadV2={state:WallControlStateV2;lease:Lease};

export async function inspectWallControlV2(scope:WallControlScopeV2, query:Query):Promise<WallControlReadV2>{
  const owner=scope.active(),lease=scope.current();
  if(!owner||!lease||owner.documentId!==lease.documentId)throw Error("Native document unavailable.");
  const response=await owner.client.send(JSON.stringify({protocolVersion:2,documentId:lease.documentId,
    expectedRevision:lease.revision,op:"inspect_definition_wall_thickness",query}));
  const current=scope.current();
  if(scope.active()!==owner||current?.documentId!==lease.documentId||current.revision!==lease.revision)throw Error("Document changed; refresh the control.");
  if(response.kind!=="reply")throw Error("Native wall control read unavailable.");
  const r=JSON.parse(response.output);
  if(r.ok!==true||r.documentId!==lease.documentId||r.revision!==lease.revision||r.result?.op!=="inspect_definition_wall_thickness")
    throw Error(r.error?.message??"Native wall control unavailable.");
  const state=r.result.state, binding=readNativeWallControlsV1([state?.binding])?.[0];
  if(!binding||!Number.isSafeInteger(state.thickness_mm)||!Array.isArray(state.affected_instances)||
    !state.affected_instances.length||!state.affected_instances.every((id:unknown)=>typeof id==="string"))
    throw Error("Invalid native wall control result.");
  return {state:{binding,thickness_mm:state.thickness_mm,affected_instances:state.affected_instances},lease};
}

/** The explicit Apply button owns a single native document edit. The model is not called. */
export async function applyWallThicknessV2(scope:WallControlScopeV2,read:WallControlReadV2,newThicknessMm:number){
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