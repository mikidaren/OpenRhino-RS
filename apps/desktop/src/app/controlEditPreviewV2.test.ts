import {describe,expect,it} from "vitest";
import {m2PreviewIds,m2PreviewPlan,m2PreviewRows} from "./m2PreviewV2";
import type {NativeControlEditCommandV2} from "./controlEditCommandV2";
describe("native control-net draft receipts",()=>{
  const action={operation:"move",edit_points:false,points:[{index:1,point:{x:1.25,y:2.1,z:3}}]} as const;
  const cmd:NativeControlEditCommandV2={type:"control_edit",edits:[{target:{entity:"rail"},action},{target:{entity:"sheet",face:"surface:f"},action}]};
  const plan=m2PreviewPlan(cmd)!;
  const row=(entityId:string,kind:"curve"|"body")=>({entityId,display:{kind,status:"ready"}});
  it("renders actual native curve and body drafts in one ordered receipt",()=>{
    expect(m2PreviewIds(plan,{upserted:["sheet","rail"],removed:[]})).toEqual(["sheet","rail"]);
    expect(m2PreviewRows(plan,["sheet","rail"],[row("sheet","body"),row("rail","curve")])).toBe(true);
    expect(m2PreviewRows(plan,["sheet","rail"],[row("sheet","curve"),row("rail","curve")])).toBe(false);
  });
  it("permits an unchanged selected entity without inventing a draft",()=>{
    expect(m2PreviewIds(plan,{upserted:["rail"],removed:[]})).toEqual(["rail"]);
    expect(m2PreviewIds(plan,{upserted:["foreign"],removed:[]})).toBeUndefined();
    expect(m2PreviewIds(plan,{upserted:["rail"],removed:["sheet"]})).toBeUndefined();
  });
  it("certifies native vertex-deformation output bodies without authorizing foreign or removed entities",()=>{
    const command={type:"transform_subobjects",targets:[{kind:"vertex",body:"box",vertex:"v1"},{kind:"vertex",body:"box",vertex:"v2"}],transform:{kind:"move",world_displacement:{x:1,y:0,z:0}}};
    const plan=m2PreviewPlan(command)!;
    expect(m2PreviewIds(plan,{upserted:["box"],removed:[]})).toEqual(["box"]);
    expect(m2PreviewRows(plan,["box"],[row("box","body")])).toBe(true);
    expect(m2PreviewIds(plan,{upserted:["other"],removed:[]})).toBeUndefined();
    expect(m2PreviewIds(plan,{upserted:["box"],removed:["box"]})).toBeUndefined();
    expect(m2PreviewPlan({...command,targets:[command.targets[0],command.targets[0]]})).toBeUndefined();
  });
});
