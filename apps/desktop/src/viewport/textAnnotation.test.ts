import {expect,it,vi} from "vitest";
import * as THREE from "three";
import {applyInteractivePoint,computeInteractivePreview,startInteractiveSession} from "../rhino/interactive";
import {resolveCommandInput} from "../rhino/commands";
import {buildDraftingGroup,createStyledTextPreview} from "./drafting";
import {WORLD_FRONT_CPLANE,normalizeCPlane} from "./cplane";
import {textPlacementOptions,type TextAnnotationContent} from "./textAnnotation";

const content:TextAnnotationContent={value:"一层平面\nGround floor",height:0.006,textStyle:{font:"Microsoft YaHei",bold:true,italic:true,horizontal:"right",vertical:"bottom"},plane:normalizeCPlane(WORLD_FRONT_CPLANE)};
it("passes the complete dialog content through the actual text picker, preview and commit",()=>{
  const session=startInteractiveSession("Text",textPlacementOptions(content),[]);
  const point:[number,number,number]=[2,3,4];
  expect(session.prompt).toBe("Pick point to place Text:");
  const preview=computeInteractivePreview(session,point,[]);
  expect(preview.textAnnotation).toEqual({...content,insertion:{x:2,y:3,z:4}});
  const result=applyInteractivePoint(session,point,"Default",[]);
  expect(result.status).toBe("commit");
  expect(result.createAction).toMatchObject({kind:"text",points:[point],textContent:content});
  expect(resolveCommandInput("-Text")?.scriptedText).toBe(true);
  expect(resolveCommandInput('Text Text="A B" Point=1,2,3')?.options.Text).toBe("A B");
});

it("renders real font and multiline alignment on the captured world plane with matching preview dimensions",()=>{
  const lines:{value:string;font:string;align:string}[]=[];
  vi.stubGlobal("document",{createElement:()=>({getContext:()=>({
    font:"",textAlign:"",measureText:(str:string)=>({width:str.length*30}),
    fillText(value:string){lines.push({value,font:this.font,align:this.textAlign});}
  })})});
  try {
    const note={...content,insertion:{x:2,y:3,z:4}};
    const group=buildDraftingGroup([{kind:"text",id:"note",...note}],null,()=>{});
    const committed=group.children[0].children[0] as THREE.Mesh;
    const preview=createStyledTextPreview(note) as THREE.Mesh;
    expect(committed).toBeInstanceOf(THREE.Mesh);
    expect(preview).toBeInstanceOf(THREE.Mesh);
    expect(committed.position.toArray()).toEqual([2,3,4]);
    expect(committed.quaternion.toArray()).toEqual(preview.quaternion.toArray());
    expect(new THREE.Vector3(0,1,0).applyQuaternion(committed.quaternion).toArray()).toEqual(expect.arrayContaining([0,expect.closeTo(0,8),expect.closeTo(1,8)]));
    expect(committed.geometry.getAttribute("position").array).toEqual(preview.geometry.getAttribute("position").array);
    expect(lines.slice(0,2)).toEqual([{value:"一层平面",font:'italic 700 64px "Microsoft YaHei", sans-serif',align:"right"},{value:"Ground floor",font:'italic 700 64px "Microsoft YaHei", sans-serif',align:"right"}]);
    expect(committed.userData.annotationId).toBe("note");
  } finally {vi.unstubAllGlobals();}
});
import {deserializeTomo3DProject,serializeTomo3DProjectStrict} from "../core/projectIO";
import {exportSceneToDxf,parseDxfText} from "../cad/tomoCad";

it("saves exact styled annotation metadata with unchanged ID, text and world placement; DXF emits real MTEXT",()=>{
  const note={...content,kind:"text" as const,id:"stable-annotation",insertion:{x:2,y:3,z:4}};
  const exported=serializeTomo3DProjectStrict({name:"Note",annotations:[note]});
  const reopened=deserializeTomo3DProject(exported);
  expect(reopened.ok).toBe(true);
  if(reopened.ok)expect(reopened.project.annotations).toEqual(JSON.parse(JSON.stringify([note])));
  const dxf=exportSceneToDxf({meshes:[],curves:[],annotations:[note]},{});
  expect(parseDxfText(dxf).entities[0]).toMatchObject({kind:"MTEXT",text:content.value});
  const pairs=dxf.trim().split(/\r?\n/).map(s=>s.trim());
  const group=(code:string,value:string)=>pairs.some((v,i)=>v===code&&pairs[i+1]===value);
  expect(group("71","9")).toBe(true);
  expect(group("11","1")).toBe(true);
  expect(group("220","-1")).toBe(true);
  expect(dxf).toContain("\\fMicrosoft YaHei|b1|i1;一层平面\\PGround floor");
});