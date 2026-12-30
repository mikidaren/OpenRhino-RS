import type {invoke} from "@tauri-apps/api/core";
import type {EngineeringScope,EngineeringStageSource,Manifest} from "./stageBridge";

export type EngineeringLauncherProps={
  language:string;
  current:()=>EngineeringScope|undefined;
  openStage:(source:EngineeringStageSource)=>Promise<boolean>;
  saveStage:(expected?:{documentId:string;revision:number})=>Promise<string>;
  highlight?:(scope:{documentId:string;revision:number},ids:readonly string[])=>boolean|Promise<boolean>;
  invoke?:typeof invoke;
};
export type EngineeringTabProps=EngineeringLauncherProps & {
  manifest?:Manifest;
  manifestSha256?:string;
  onManifest:(manifest:Manifest,manifestSha256?:string)=>void;
};
