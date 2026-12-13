import {expect,it} from "vitest";
import type {LayerState} from "./types";
import {setLayerMask,trimLayerOwners} from "./layerMasks";
import {deserializeOpenRhinoProject} from "../core/projectIO";

it.each(["layerHidden","layerLocked"] as const)("round trips %s ownership without releasing independent marks",key=>{
  const layer:LayerState={name:"Roof",color:[11,22,33]};
  const members={meshIds:[],curveIds:["manual","panel"]};
  const marks={meshIds:new Set<string>(),curveIds:new Set(["manual","other"])};
  setLayerMask(layer,key,members,marks,true);
  expect(layer[key]?.curveIds).toEqual(["panel"]);
  const field=key==="layerHidden"?"hiddenCurveIds":"lockedCurveIds";
  const curves=["manual","panel","other"].map(id=>({id,layer:id==="other"?"Site":"Roof",kind:"Line",closed:false,points:[{x:0,y:0,z:1},{x:1,y:0,z:1}]}));
  const read=(l:LayerState)=>deserializeOpenRhinoProject(JSON.stringify({schemaVersion:2,layers:[l,{name:"Site"}],curves,[field]:[...marks.curveIds]}));
  const old=read({name:"Roof",color:layer.color});
  expect(old.ok&&old.project.layers[0][key]).toBeUndefined();
  const result=read({...layer,[key]:{meshIds:[],curveIds:["panel","other","missing"]}});
  if(!result.ok)throw Error(result.error);
  const reopened=result.project.layers[0];
  expect(reopened[key]).toEqual(layer[key]);
  expect(result.project[field]).toEqual([...marks.curveIds]);
  const changed=curves.map(c=>({...c,layer:"Site"}));
  expect(trimLayerOwners([reopened],[],changed,[],["panel"],[],["panel"])[0][key]).toBeUndefined();
  expect(trimLayerOwners([reopened],[],curves,[],[],[],[])[0][key]).toBeUndefined();
  setLayerMask(reopened,key,members,marks,false);
  expect([...marks.curveIds]).toEqual(["manual","other"]);
});
