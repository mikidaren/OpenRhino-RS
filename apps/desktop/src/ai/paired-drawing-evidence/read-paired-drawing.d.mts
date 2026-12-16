export type DrawingReference=Readonly<{handle:string;ordinal:number}>;
export type PairedView=Readonly<{
  id:string;kind:"plan"|"section"|"elevation";space:"model";title:DrawingReference;
  outline:readonly DrawingReference[];extentsM:readonly [number,number]|null;
}>;
export type PairedLevel=Readonly<{
  id:string;status:"confirmed"|"review";reason:string|null;elevationM:number|null;aboveBaseM:number|null;
  witnesses:readonly DrawingReference[];
}>;
export type PairedSection=Readonly<{
  id:string;kind:"section";space:"model";building:string|null;status:"confirmed"|"review";
  titles:readonly Readonly<{building:string;source:DrawingReference}>[];
  cuts:readonly Readonly<{id:string;centerline:DrawingReference;
    arrowheads:readonly DrawingReference[];endNames:readonly DrawingReference[]}>[];
  outline:readonly DrawingReference[];interior:readonly DrawingReference[];extentsM:readonly [number,number]|null;
  levels:readonly Omit<PairedLevel,"status"|"reason">[];
  question:Readonly<{code:string;scope:string;buildings:readonly string[];evidence:readonly DrawingReference[]}>|null;
}>;
export type PairedDrawingReport=Readonly<{
  schema:"tomo-cad-wish-multiview-v1";
  units:Readonly<{status:"confirmed"|"review";source:string;unit:string|null;metresPerRawUnit:number|null}>;
  /** The actual disagreeing source pair; no scale is certified in this case. */
  unitConflict?:Readonly<{header:boolean;records:readonly DrawingReference[]}>;
  unitProvenance:Readonly<{kind:"dxf-header";tag:"$INSUNITS"}>|
    Readonly<{kind:"verified-dimstyle";records:readonly DrawingReference[]}>|null;
  views:readonly PairedView[];levels:readonly PairedLevel[];section?:PairedSection;
  ignoredPaper:readonly DrawingReference[];effects:Readonly<{documentWrites:0;historyWrites:0;editableObjects:0;commands:readonly []}>;
}>;
/** Inject only the trusted, local and versioned portable sheet-normalizer. */
export function createReadPairedDrawing(normalizer:Readonly<{
  analyze:(text:string)=>unknown;raw:(text:string)=>unknown;space:(...args:never[])=>unknown;
  get:(...args:never[])=>unknown;at:(...args:never[])=>unknown;
}>):(bytes:ArrayBuffer,signal:AbortSignal)=>Promise<PairedDrawingReport|null>;
export function readPairedDrawing(bytes:ArrayBuffer,signal:AbortSignal):Promise<PairedDrawingReport|null>;
