import {it,expect} from "vitest";
import {exportSceneToDxf,parseDxfText} from "../cad/tomoCad";
import type {DraftingAnnotation} from "../viewport/drafting";
const annotations:DraftingAnnotation[]=[
 {id:"t",kind:"text",value:"门厅",height:.2,insertion:{x:1,y:2,z:.5}},
 {id:"p",kind:"dot",position:{x:5,y:6,z:7},radius:.1,selected:true}
];
const output=(...ids:string[])=>parseDxfText(exportSceneToDxf({meshes:[],curves:[],annotations},
 {selectedOnly:true,selectedAnnotationIds:new Set(ids)})).entities;
it("requires explicit formal annotation IDs, not persisted selection flags",()=>{
 expect(output("t")).toMatchObject([{kind:"TEXT",text:"门厅",position:[1,2,.5]}]);
 expect(output("p")).toMatchObject([{kind:"POINT",position:[5,6,7]}]);
 expect(output("stale")).toEqual([]);
 expect(output()).toEqual([]);
});
