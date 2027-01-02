import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {EditHit} from "./orderedExactEditV2";
import type {KernelPointCacheV2,KernelRenderCacheV2,KernelCurveRenderCacheV2,KernelDisplayPlacementV2} from "./kernelReadProjectionV2";
import type {InteractiveSessionState,CameraPreset} from "../types/blueprint";
import type {MeasurementUnit} from "../core/measurement";

export type M2Ghost=Readonly<{pencil?:boolean;lease:ExactAuthoringLeaseV2;bodies:readonly KernelRenderCacheV2[];curves:readonly KernelCurveRenderCacheV2[];points:readonly KernelPointCacheV2[];curveSeam?:string}>;
export type M2Command=Readonly<Record<string,unknown>>;
export type M2SetPtPreviewV2={kind:"projection";ghost:M2Ghost}|{kind:"unchanged"}|{kind:"rejected";message?:string};
export type M2SetPtPeekV2=(lease:ExactAuthoringLeaseV2,command:M2Command,signal:AbortSignal)=>Promise<M2SetPtPreviewV2>;
export type M2ToolPorts={
  stageBoolean?(request:import("./orderedBooleanV2").BooleanStageRequestV2):boolean;
  setBooleanSelection?(hits:readonly EditHit[]):boolean|void;
  current():ExactAuthoringLeaseV2|undefined;selected():EditHit[];selectedComponents?():EditHit[];clear():void;mint():string;
  session():InteractiveSessionState|null;setSession(s:InteractiveSessionState|null):void;
  openSubdPrimitive?(current:()=>boolean):Promise<ExactAuthoringLeaseV2|undefined>;
  peek(lease:ExactAuthoringLeaseV2,command:M2Command,refused?:(message:string)=>void):Promise<M2Ghost|undefined>;
  peekSetPt?:M2SetPtPeekV2;
  paint(ghost:M2Ghost|undefined):void;
  prepareProjectPull?(lease:ExactAuthoringLeaseV2,feature:import("../api/kernelProjectPullV2").ExactProjectPullFeatureV2):Promise<import("./exactSurfacePickToolV2").PreparedSurfaceV2>;
  execute(lease:ExactAuthoringLeaseV2,command:M2Command):Promise<{kind:string;code?:string;message?:string}>;
  report(level:"info"|"error"|"result",msg:string):void;
};
export type M2ChartReaderV2=(pane?:CameraPreset)=>KernelDisplayPlacementV2;
export type M2PickMode="replace"|"add"|"remove"|"toggle";
export type M2Tool={
  start(name:string,raw:string,units:MeasurementUnit,chart:KernelDisplayPlacementV2,authorized?:()=>boolean,creation?:import("./exactLayerCreationV2").ExactLayerCreationV2,readChart?:M2ChartReaderV2):boolean;
  pick(hit:EditHit):boolean;pickGroup?(hits:EditHit[],mode:M2PickMode):boolean;
  finish():boolean|Promise<boolean>;text(raw:string):boolean;cancel(announce?:boolean):boolean;active():boolean;managesSelection?():boolean;componentPicking?():"edge"|"face"|undefined;
};
