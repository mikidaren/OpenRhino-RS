import {describe,expect,it,vi} from "vitest";
import {resolveCommandInput} from "../rhino/commands";
import {createSceneLight,SCENE_LIGHT_KINDS,type SceneLight} from "../core/sceneLightModel";
import {routeSceneLightCommand,lightFromPlacement} from "./sceneLightCommands";
import {editableSceneLight,effectiveSceneLight,replaceSceneLight,stageSceneLightRows,subscribeSceneLightSelection} from "./sceneLightHost";
import {deserializeTomo3DProject,serializeTomo3DProject} from "../core/projectIO";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {InteractiveSessionState} from "../types/blueprint";

function fixture(){
  let rows:SceneLight[]=[],selected:string|null=null;
  const begin=vi.fn(()=>({} as InteractiveSessionState)),log=vi.fn();
  const route=(command:string)=>routeSceneLightCommand(resolveCommandInput(command)!,{
    rows:()=>rows,selected:()=>selected,unit:()=>"m",editable:l=>!l.hidden&&!l.locked,select:id=>{selected=id;return true;},
    append:l=>{rows=[...rows,l];selected=l.id;return true;},commit:l=>{rows=l;return true;},begin,log
  });
  return {route,begin,log,rows:()=>rows,selected:()=>selected,setSelected:(id:string|null)=>{selected=id;},set:(value:SceneLight[])=>{rows=value;}};
}
describe("single scene light command owner",()=>{
  it.each(SCENE_LIGHT_KINDS)("routes bare %s to actual picking without creating phantom geometry",name=>{
    const f=fixture();expect(f.route(name)).toBe(true);expect(f.begin).toHaveBeenCalledWith(name,expect.any(Object),[]);expect(f.rows()).toEqual([]);
  });
  it("preserves explicit color, boolean, actual area dimensions and aim",()=>{
    const f=fixture();expect(f.route('RectangularLight Position=0,0,4 Target=0,0,0 Width=2500mm Height=1200mm Up=0,1,0 Enabled=No Color="#ff3322" Intensity=17')).toBe(true);
    expect(f.rows()[0]).toMatchObject({kind:"RectangularLight",position:[0,0,4],target:[0,0,0],width:2.5,height:1.2,up:[0,1,0],enabled:false,color:"#ff3322",intensity:17});
    expect(f.begin).not.toHaveBeenCalled();
  });
  it("retains settings through picked geometry and does not create coincident directed lights",()=>{
    const f=fixture();expect(f.route("Spotlight Intensity=10 Enabled=No")).toBe(true);
    const options=f.begin.mock.calls[0] as unknown as [string,Record<string,string>,string[]];
    expect(lightFromPlacement({kind:"Spotlight",position:[1,1,5],target:[0,0,0]},options[1],"m")).toMatchObject({intensity:10,enabled:false});
    f.route("DirectionalLight Position=0,0,0 Target=0,0,0");expect(f.rows()).toEqual([]);
  });
  it("selects, moves and deletes a lamp without falling through to native geometry commands",()=>{
    const f=fixture();f.route("PointLight Position=1,2,3 Name=lamp");
    const id=f.rows()[0].id;expect(f.selected()).toBe(id);f.route("Move Delta=1m,-2000mm,3m");
    expect(f.rows()[0].position).toEqual([2,0,6]);f.route("Delete");expect(f.rows()).toEqual([]);expect(f.selected()).toBeNull();
  });
  it("does not select or delete locked/hidden fixtures on ClearLights",()=>{
    const f=fixture();const locked=createSceneLight("PointLight",{locked:true}),hidden=createSceneLight("PointLight",{hidden:true}),open=createSceneLight("PointLight");
    f.set([locked,hidden,open]);f.route("SelLight");expect(f.selected()).toBe(open.id);f.route("ClearLights");expect(f.rows()).toEqual([locked,hidden]);
  });
  it("clears only the lamp selection on native drawing-occurrence marquee/add/toggle",()=>{
    const f=fixture(),picks=createExactInteractionSelectionV2(),view={} as KernelReadProjectionV2;
    f.route("PointLight Position=1,2,3 Name=lamp");const light=f.rows()[0];
    const off=subscribeSceneLightSelection(picks,f.selected,()=>f.setSelected(null));
    for(const mode of ["replace","add","toggle"] as const){
      picks.clear();f.setSelected(light.id);
      picks.marquee(view,{bodies:[],curves:[],drawingOccurrences:["native-instance"]},mode);
      expect(picks.get().drawingOccurrences).toEqual(["native-instance"]);expect(f.selected()).toBeNull();
      expect(f.route("Delete")).toBe(false);expect(f.route("Move Delta=1,0,0")).toBe(false);expect(f.rows()).toEqual([light]);
    }
    picks.clear();f.setSelected(light.id);picks.marquee(view,{bodies:[],curves:[]},"replace");expect(f.selected()).toBe(light.id);off();
  });
  it("restores own hidden/locked flags by name without letting recovery edit other fields",()=>{
    const f=fixture();f.route("PointLight Position=1,2,3 Name=lamp");const light=f.rows()[0];
    f.route("Hide");expect(f.rows()[0].hidden).toBe(true);
    expect(f.route("ShowLights Name=lamp")).toBe(true);expect(f.rows()[0].hidden).toBe(false);
    f.route("SelLight Name=lamp");f.route("Lock");expect(f.rows()[0].locked).toBe(true);
    expect(f.route("UnlockLights Name=lamp")).toBe(true);expect(f.rows()[0].locked).toBe(false);
    const hidden={...light,hidden:true,locked:true},shown={...hidden,hidden:false};
    expect(stageSceneLightRows([hidden],[shown],()=>false,{layer:"Default"},true)).toEqual([shown]);
    expect(stageSceneLightRows([hidden],[{...shown,intensity:5}],()=>false,{layer:"Default"},true)).toBeUndefined();
    expect(stageSceneLightRows([hidden],[shown],()=>false,{layer:"Default"})).toBeUndefined();
    expect(stageSceneLightRows([hidden],[],()=>false,{layer:"Default"},true)).toBeUndefined();
  });
  it("honors stable native layer ID even after rename and inherited masks",()=>{
    const light=createSceneLight("Spotlight",{layer:"OldName",layerId:"child"});
    const graph={status:"ready",layers:[{id:"parent",name:"Parent",parent:null,visible:false,locked:false},{id:"child",name:"Renamed",parent:"parent",visible:true,locked:true}]} as unknown as import("./kernelReadProjectionV2").KernelReadProjectionV2["documentGraph"];
    expect(effectiveSceneLight(light,[],graph)).toMatchObject({hidden:true,locked:true});
    const ordinary=createSceneLight("PointLight");delete ordinary.layer;
    const next=createSceneLight("PointLight");delete next.layer;
    expect(stageSceneLightRows([ordinary],[ordinary,next],()=>true,{layer:"Active"})?.map(l=>l.layer)).toEqual([undefined,"Active"]);
    expect(stageSceneLightRows([light],[{...light,intensity:9}],()=>false,{layer:"Default"})).toBeUndefined();
    expect(stageSceneLightRows([light],[light,light],()=>true,{layer:"Default"})).toBeUndefined();
  });
  it("roundtrips editable authored light fields and preserves ordinary layer masks",()=>{
    const light=createSceneLight("RectangularLight",{width:3,height:4,up:[0,1,0],layer:"Fixtures",layerId:"native-light-layer",hidden:false,locked:false});
    const reopened=deserializeTomo3DProject(serializeTomo3DProject({lights:[light]}));expect(reopened.ok).toBe(true);
    if(!reopened.ok)return;expect(reopened.project.lights?.[0]).toEqual(light);
    expect(editableSceneLight(light,[{name:"Fixtures",color:[1,2,3],layerHidden:{meshIds:[],curveIds:[]}}],undefined)).toBe(false);
    expect(replaceSceneLight([light],light.id,{width:0})).toBeUndefined();expect(replaceSceneLight([light],light.id,{intensity:6})?.[0].intensity).toBe(6);
  });
});
