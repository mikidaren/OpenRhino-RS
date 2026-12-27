import {expect,it} from "vitest";
import {m2PreviewIds,m2PreviewPlan,m2PreviewRows} from "./m2PreviewV2";

const row=(entityId:string,kind="curve")=>({entityId,display:{kind,status:"ready"}});

it("reads only the native result of curve Join after both sources are retired in the draft",()=>{
  const plan=m2PreviewPlan({type:"replace_exact",edit:{operation:"join",sources:["a","b"],result:"joined"}},["curve","curve"])!;
  const expected=m2PreviewIds(plan,{upserted:["joined"],removed:["b","a"]})!;
  expect(expected).toEqual(["joined"]);
  expect(m2PreviewRows(plan,expected,[row("joined")])).toBe(true);
  expect(m2PreviewRows(plan,expected,[row("joined","body")])).toBe(false);
  expect(m2PreviewIds(plan,{upserted:["joined"],removed:["a"]})).toBeUndefined();
});

it("reads Explode segments for decomposed sources only and does not compact source indices",()=>{
  const plan=m2PreviewPlan({type:"replace_exact",edit:{operation:"explode_curves",
    sources:["line","complex","loop"],output_prefix:"parts"}})!;
  const upserted=["parts:1:0","parts:1:1","parts:2:0","parts:2:1","parts:2:2"],removed=["complex","loop"];
  expect(m2PreviewIds(plan,{upserted,removed})).toEqual(upserted);
  expect(m2PreviewRows(plan,upserted,upserted.map(id=>row(id)))).toBe(true);
  expect(m2PreviewIds(plan,{upserted:["parts:1:0","parts:1:2",...upserted.slice(2)],removed})).toBeUndefined();
  expect(m2PreviewIds(plan,{upserted,removed:["line",...removed]})).toBeUndefined();
});

it("reads the replaced Extend target and never includes a boundary in its preview",()=>{
  const plan=m2PreviewPlan({type:"curve_edit",edits:[{operation:"extend_picked",curve:"target",cutters:["blade"]}]})!;
  const expected=m2PreviewIds(plan,{upserted:["target"],removed:[]})!;
  expect(expected).toEqual(["target"]);
  expect(m2PreviewRows(plan,expected,[row("target")])).toBe(true);
  expect(m2PreviewIds(plan,{upserted:["target","blade"],removed:[]})).toBeUndefined();
});

it.each(["fillet_2d_directed","chamfer_2d_directed"])("reads all changed native %s curves for each Trim and Join combination",operation=>{
  const plan=(options:Record<string,boolean>)=>m2PreviewPlan({type:"curve_edit",edits:[{
    operation,incoming:"a",outgoing:"b",connector:"corner",...options}]})!;
  expect(m2PreviewIds(plan({}),{upserted:["a","b","corner"],removed:[]})).toEqual(["a","b","corner"]);
  expect(m2PreviewIds(plan({}),{upserted:["b","corner"],removed:[]})).toEqual(["b","corner"]); // a native no-op need not be redrawn
  expect(m2PreviewIds(plan({}),{upserted:["a","b"],removed:[]})).toBeUndefined();
  expect(m2PreviewIds(plan({connector_only:true}),{upserted:["corner"],removed:[]})).toEqual(["corner"]);
  expect(m2PreviewIds(plan({connector_only:true}),{upserted:["b","corner"],removed:[]})).toBeUndefined();
  expect(m2PreviewIds(plan({join:true}),{upserted:["corner"],removed:["a","b"]})).toEqual(["corner"]);
  expect(m2PreviewIds(plan({join:true}),{upserted:["corner"],removed:["a"]})).toBeUndefined();
});

it("admits only the receipt identities of specialist curve aliases",()=>{
  for(const operation of ["offset_2d","trim_2d"]){
    const plan=m2PreviewPlan({type:"curve_edit",edits:[{operation,curve:"a"}]})!;
    expect(m2PreviewIds(plan,{upserted:["a"],removed:[]})).toEqual(["a"]);
    expect(m2PreviewIds(plan,{upserted:["x"],removed:[]})).toBeUndefined();
  }
  const join=m2PreviewPlan({type:"curve_edit",edits:[{operation:"join_curves",pieces:["a","b"],result:"c"}]})!;
  expect(m2PreviewIds(join,{upserted:["c"],removed:[]})).toEqual(["c"]);
  expect(m2PreviewIds(join,{upserted:["c"],removed:["a","b"]})).toBeUndefined();
  for(const operation of ["fillet_2d","chamfer_2d"]){
    const plan=m2PreviewPlan({type:"curve_edit",edits:[{operation,incoming:"a",outgoing:"b",connector:"c"}]})!;
    expect(m2PreviewIds(plan,{upserted:["b","c"],removed:[]})).toEqual(["b","c"]);
    expect(m2PreviewIds(plan,{upserted:["x","c"],removed:[]})).toBeUndefined();
  }
});
