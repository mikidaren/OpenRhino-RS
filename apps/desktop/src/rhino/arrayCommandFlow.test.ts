import {executeGapFillR6Command} from "../app/commands/gapFillR6Commands";
import {expect,it} from "vitest";
import {startInteractiveSession as start, applyInteractivePoint, applyInteractiveTextInput, computeInteractivePreview, finishInteractiveSession, updateInteractiveSelection} from "./interactive";
import type {CurveData,InteractiveSessionState as S} from "../types/blueprint";
import {WORLD_FRONT_CPLANE} from "../viewport/cplane";
const curve:CurveData={id:"line",closed:false,kind:"Line",points:[{x:0,y:0,z:0},{x:1,y:0,z:0}]};
const pt=(s:S,p:[number,number,number])=>applyInteractivePoint(s,p,"Default",[]);
const key=(s:S,k:string)=>applyInteractiveTextInput(s,k,[0,0,0],"Default",[]);
it("locks the linear count before two reference points; separate confirmation uses the frozen vector",()=>{
 let s=start("ArrayLinear",{},["line"]);
 expect(pt(s,[30,0,0]).session!.pickedPoints).toEqual([]);
 for(const bad of ["0","1","3.5"])expect(key(s,bad).session!.pickedPoints).toEqual([]);
 s=key(s,"3").session!;s=pt(s,[4,2,8]).session!;
 expect(pt(s,[4,2,8]).transformAction).toBeUndefined();
 const move=computeInteractivePreview(s,[6,2,7],[],[curve]);expect(move.curves.map(c=>c.points[0])).toEqual([{x:2,y:0,z:-1},{x:4,y:0,z:-2}]);
 const second=pt(s,[6,2,7]);expect(second.status).toBe("continue");s=second.session!;
 expect(computeInteractivePreview(s,[123,32,6],[],[curve]).curves).toEqual(move.curves);
 expect(finishInteractiveSession(s,"Default").transformAction).toMatchObject({arrayCount:3,arrayVector:[2,0,-1],targetIds:["line"]});
});
it("bare rectangular Array uses all three counts, CPlane diagonal and signed height before confirmation",async()=>{
 let staged:S|undefined;
 const handled=await executeGapFillR6Command({
  hoverPointRef:{current:[0,0,0]},selectedMeshIdsRef:{current:[]},selectedCurveIdsRef:{current:["line"]},
  cplaneRef:{current:WORLD_FRONT_CPLANE},arraySources:()=>({meshes:[],curves:[curve]}),
  applyInteractiveOutcome:(out:{session:S})=>{staged=out.session;},
 },"Array","",{},false);
 expect(handled).toBe(true);
 let s=staged!;
 expect(pt(s,[30,0,0]).session!.pickedPoints).toEqual([]);
 for(const v of ["2","1","2"])s=key(s,v).session!;
 s=pt(s,[0,0,0]).session!;s=pt(s,[4,0,7]).session!;
 s=key(s,"-3m").session!;
 const preview=computeInteractivePreview(s,[24,33,52],[],[curve]);
 expect(preview.curves.map(c=>c.points[0])).toEqual([{x:0,y:3,z:0},{x:4,y:0,z:0},{x:4,y:3,z:0}]);
 expect(finishInteractiveSession(s,"Default").cellEdit?.offsets).toEqual([[0,3,0],[4,0,0],[4,3,0]]);
});
it("requires postselection confirmation before consuming a count and retains the exact requested selection",()=>{
 let s=start("ArrayLinear",{},[]);s=updateInteractiveSelection(s,["A","B"]);s=updateInteractiveSelection(s,["B"]);
 expect(key(s,"3").session!.options.__selecting).toBe("Yes");s=key(s,"").session!;expect(s.selectedTargetIds).toEqual(["B"]);expect(s.prompt).toMatch(/count|number/i);
});
