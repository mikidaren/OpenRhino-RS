import type { PreviewCalibrationRequest } from "./calibrationRawPreview";
import type { CadParsedDocument, CadSceneImportResult } from "./tomoCad";
import type { MixedCadContourEvidence } from "./mixedCadContourEvidence";

export type MixedCadCounts = Readonly<{LINE:number; ARC:number; TEXT:number}>;
export type MixedCadLayer = Readonly<{key:number; name:string}>;
export type MixedCadEligibility =
  | {eligible:true; summary:{counts:MixedCadCounts; layers:readonly MixedCadLayer[]; pageCount:number}}
  | {eligible:false; reason:string};
export type MixedCadView = {page:number; width:number; height:number};
/** CSS-unit frame identity, never computed from device pixels. */
export const sameMixedCadView = (a:MixedCadView|undefined,b:MixedCadView) =>
  !!a && a.page===b.page && a.width===b.width && a.height===b.height;
type CanvasPoint = readonly [number,number];
export type MixedCadPreview = {segments:readonly {a:CanvasPoint; b:CanvasPoint; layerKey:number}[]; pageCount:number};
export type MixedCadPick = {ok:true; witness:string; layerKey:number; marker:CanvasPoint; slot:number; end:0|1}
  | {ok:false; reason:"none"|"ambiguous"|"off-page"};
export type MixedCadReviewInput = {
  witnesses:readonly [string,string];
  known:PreviewCalibrationRequest["known"];
  layerKeys:readonly number[];
};
export type MixedCadReviewReceipt = {
  receipt:string;
  metresPerRawUnit:number;
  rawLength:number;
  knownMetres:number;
  counts:MixedCadCounts;
};

export interface MixedCadWorkerRequestMeta {
  documentLease:string;
  sourceRevision:number;
  requestId:number;
  draftRevision:number;
}
interface Commands {
  prepare:{buffer:ArrayBuffer};
  preview:{view:MixedCadView};
  pick:{view:MixedCadView} & ({x:number; y:number} | {slot:number; end:0|1});
  review:{input:MixedCadReviewInput};
  contours:{reviewReceipt:string};
  adopt:{receipt:string};
  invalidate:{};
}
interface Replies {
  prepare:{ordinary:CadParsedDocument; eligibility:MixedCadEligibility};
  preview:MixedCadPreview;
  pick:MixedCadPick;
  review:MixedCadReviewReceipt;
  contours:{reviewReceipt:string;evidence:MixedCadContourEvidence};
  adopt:CadSceneImportResult;
  invalidate:null;
}
export type MixedCadWorkerCommand = keyof Commands;
export type MixedCadPayload<K extends MixedCadWorkerCommand> = Commands[K];
export type MixedCadResult<K extends MixedCadWorkerCommand> = Replies[K];
export type MixedCadWorkerRequest = {
  [K in MixedCadWorkerCommand]: MixedCadWorkerRequestMeta & {op:K; payload:Commands[K]};
}[MixedCadWorkerCommand];
export type MixedCadWorkerReply = {
  [K in MixedCadWorkerCommand]: MixedCadWorkerRequestMeta & {op:K} &
  ({ok:true; value:Replies[K]} | {ok:false; reason:string});
}[MixedCadWorkerCommand];
