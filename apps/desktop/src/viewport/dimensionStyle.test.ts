import * as T from "three";
import {expect,it,vi} from "vitest";
import {applyInteractivePoint,computeInteractivePreview,finishInteractiveSession,startInteractiveSession,startDimensionBaselineEdit} from "../rhino/interactive";
import {createDimensionAnnotation} from "../app/dimensionAnnotation";
import {DocumentStore} from "../app/documentStore";
import {captureMetadata} from "../app/kernelSessionProjectHostV2";
import {deserializeTomo3DProject,serializeTomo3DProject} from "../core/projectIO";
import {translateAnnotation} from "../app/auxiliaryObjectEdit";
import {DEFAULT_DIMENSION_STYLE,dimensionChainLayout,formatDimension,makeDimensionChain} from "./dimensionStyle";
import {buildSheetSvg,buildSheetDxf,defaultLayoutSheet,type DraftingAnnotation} from "./drafting";
import {DraftingLayer} from "./draftingLayer";
import {WORLD_TOP_CPLANE,WORLD_FRONT_CPLANE} from "./cplane";
import {resolveCommandInput} from "../rhino/commands";

it("collects live references, Enter switches to baseline, and one real metadata edit creates adjacent intervals",()=>{
  const parsed=resolveCommandInput("DimContinue Direction=Horizontal");expect(parsed?.spec.name).toBe("DimContinue");
  let session=startInteractiveSession("DimContinue",parsed!.options,[],undefined,undefined,WORLD_TOP_CPLANE);
  const pick=(p:[number,number,number])=>applyInteractivePoint(session,p,"Default",[]);
  for(const pt of [[0,1,0],[3,2,0],[1.25,1,0]] as [number,number,number][]){const step=pick(pt);expect(step.status).toBe("continue");session=step.session!;}
  expect(pick([1.25,1,0]).session?.pickedPoints).toHaveLength(3);
  expect(session.canFinishWithEnter).toBe(true);
  session=finishInteractiveSession(session,"Default").session!;expect(session.dimensionChainPlacing).toBe(true);
  const preview=computeInteractivePreview(session,[0,-1,0],[]);expect(preview.dimensionLabel).toBe("1250 | 1750");expect(preview.guideLines.length).toBeGreaterThan(6);
  const outcome=pick([0,-1,0]);expect(outcome.status).toBe("commit");
  const annotation=createDimensionAnnotation(outcome.createAction!,"chain")!;expect(annotation.kind).toBe("dim_chain");
  if(annotation.kind!=="dim_chain")throw Error("chain");
  expect(annotation.points.map(p=>p.x)).toEqual([0,1.25,3]);expect(annotation.baseline.y).toBe(-1);
  const metres=dimensionChainLayout(annotation,DEFAULT_DIMENSION_STYLE).labels.map(v=>v.metres);expect(metres).toEqual([1.25,1.75]);
  const style={...DEFAULT_DIMENSION_STYLE,unit:"m" as const,decimals:2,trailingZeros:true,showUnits:true};
  expect(dimensionChainLayout(annotation,style).labels.map(v=>v.text)).toEqual(["1.25 m","1.75 m"]);
  const store=new DocumentStore<DraftingAnnotation[]>();let rows:DraftingAnnotation[]=[];
  const capture=()=>structuredClone(rows),restore=(a:DraftingAnnotation[])=>{rows=a;};
  expect(store.commit({annotations:[annotation]},capture,()=>restore([annotation]))).toBe(true);
  expect(store.undo(capture,restore)).toBe(true);expect(rows).toEqual([]);expect(store.redo(capture,restore)).toBe(true);expect(rows).toEqual([annotation]);
  const edited=applyInteractivePoint(startDimensionBaselineEdit(annotation.id,annotation,style),[0,4,0],"Default",[]);expect(edited.createAction?.editDimensionId).toBe(annotation.id);expect(edited.createAction?.dimensionGeometry).toMatchObject({points:annotation.points,baseline:{x:0,y:4,z:0},side:{x:0,y:1,z:0}});
  const moved=translateAnnotation(annotation,[1,2,3]);expect(moved).toMatchObject({baseline:{x:1,y:1,z:3},points:[{x:1,y:3,z:3},{x:2.25,y:3,z:3},{x:4,y:4,z:3}]});
  const sheet={...defaultLayoutSheet(),dimensionStyle:style};
  const state={name:"Dimension project",meshes:[],curves:[],annotations:[annotation],layoutSheet:sheet};
  const saved=deserializeTomo3DProject(serializeTomo3DProject(state));expect(saved.ok).toBe(true);
  if(saved.ok){expect(saved.project.annotations).toEqual([annotation]);expect(saved.project.layoutSheet?.dimensionStyle).toEqual(style);}
  expect(captureMetadata(state)).toMatchObject({annotations:[annotation],layoutSheet:{dimensionStyle:style}});
  const svg=buildSheetSvg(sheet,[],[],[annotation]);expect(svg).toContain('font-size="2.5"');expect(svg).toContain('>1.25 m</text>');expect(svg).toContain('>1.75 m</text>');
  expect(buildSheetDxf(sheet,[],[],[annotation])).toContain("1.75 m");
  const fillText=vi.fn();vi.stubGlobal("document",{createElement:()=>({getContext:()=>({fillText,measureText:(s:string)=>({width:s.length*32})})})});
  try{const scene=new T.Scene(),layer=new DraftingLayer();layer.replace(scene,[annotation],null,"mm",style);expect(fillText.mock.calls.map(([s])=>s)).toEqual(["1.25 m","1.75 m"]);expect(layer.group?.children[0].children.some(o=>o instanceof T.LineSegments)).toBe(true);layer.clear();}finally{vi.unstubAllGlobals();}
});

it("preserves true oblique and elevation-plane measurements, explicit spacing and printed precision",()=>{
  const p=(x:number,y:number,z=0)=>({x,y,z});
  const aligned=makeDimensionChain([p(0,0),p(3,4),p(6,8)],p(-1,2),WORLD_TOP_CPLANE,"aligned")!;
  for(const l of dimensionChainLayout(aligned,DEFAULT_DIMENSION_STYLE).labels)expect(l.metres).toBeCloseTo(5,12);
  const elevation=makeDimensionChain([p(0,7,0),p(1,7,2),p(0,7,5)],p(-2,7,0),WORLD_FRONT_CPLANE,"vertical")!;
  expect(dimensionChainLayout(elevation,DEFAULT_DIMENSION_STYLE).labels.map(l=>l.metres)).toEqual([2,3]);
  expect(makeDimensionChain([p(1,0),p(1,2)],p(2,0),WORLD_TOP_CPLANE,"horizontal")).toBeUndefined();
  expect(formatDimension(.3048,{...DEFAULT_DIMENSION_STYLE,unit:"ft",decimals:2,trailingZeros:true,showUnits:true})).toBe("1.00 ft");
  const first=dimensionChainLayout(aligned,DEFAULT_DIMENSION_STYLE,.1),second=dimensionChainLayout(aligned,DEFAULT_DIMENSION_STYLE,.2);
  expect(second.textHeight).toBe(first.textHeight*2);expect(second.labels.map(l=>l.text)).toEqual(first.labels.map(l=>l.text));
});
