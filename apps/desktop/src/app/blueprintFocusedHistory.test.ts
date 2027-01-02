import ts from "typescript";
import {expect,it,vi} from "vitest";
import {createBlueprintEditorHistory,pushEditorSnapshot,stepEditorHistory} from "../core/blueprint/documentHistory";
import type {BlueprintGraph} from "../types/blueprint";

const fsSpecifier:string="node:fs";
const {readFileSync}=await import(/* @vite-ignore */fsSpecifier) as {readFileSync(path:URL,encoding:"utf8"):string};
const source=ts.createSourceFile("App.tsx",readFileSync(new URL("../App.tsx",import.meta.url),"utf8"),
  ts.ScriptTarget.ESNext,true,ts.ScriptKind.TSX);
function callbacks(env:Record<string,unknown>){
  const found:Record<string,string>={};
  function visit(node:ts.Node){
    if(ts.isVariableDeclaration(node)&&ts.isIdentifier(node.name)&&["doUndo","doRedo"].includes(node.name.text)&&
      node.initializer&&ts.isCallExpression(node.initializer))found[node.name.text]=node.initializer.arguments[0]!.getText(source);
    ts.forEachChild(node,visit);
  }
  visit(source);
  const text=ts.transpileModule(`const doUndo=${found.doUndo};const doRedo=${found.doRedo};`,
    {compilerOptions:{target:ts.ScriptTarget.ES2020,module:ts.ModuleKind.None}}).outputText;
  return new Function(...Object.keys(env),text+"\nreturn {doUndo,doRedo};")(...Object.values(env)) as {
    doUndo:(fromBlueprint?:boolean)=>void;doRedo:(fromBlueprint?:boolean)=>void;
  };
}
const graph=(width:number):BlueprintGraph=>({version:"1",name:"Width",description:"",nodes:[
  {id:"width",kind:"input.float_slider",position:[0,0],params:{value:{kind:"Float",value:width}}},
],wires:[]});
function fixture(){
  const store={session:{},revision:4,canTravelBlueprint:()=>false,canTravelNativeAnnotations:()=>false,canRedoNativeHistoryV2:()=>true};
  const focus={current:true},graphRef={current:graph(7)};
  const journal={current:createBlueprintEditorHistory()};
  const travel=vi.fn((direction:"undo"|"redo")=>{
    const result=stepEditorHistory(journal.current,graphRef.current,[],direction);
    if(result.history===journal.current||!result.state.graph)return false;
    journal.current=result.history;
    graphRef.current=result.state.graph;
    return true;
  });
  const bridge={current:{travel} as {travel:typeof travel}|null};
  let paused=false;
  const queued:(()=>void)[]=[];
  const history=vi.fn((_direction:string)=>true);
  const native={history,active:()=>({controller:{canSave:()=>true}}),deferHistory:(resume:()=>void)=>{
    if(!paused)return false;
    queued.push(resume);return true;
  }};
  const linked=vi.fn<(_direction:"undo"|"redo",_scope:boolean)=>boolean|undefined>(()=>undefined);
  const log=vi.fn();
  const commands=callbacks({blueprintFocusRef:focus,blueprintMoveTravel:{current:linked},blueprintMoveHistory:bridge,graphRef,
    documentStore:store,exactV2:native,assets:{undoLatest:()=>false},takeSnapshot:()=>{},applySnapshot:()=>{},
    defaultKernelCommand:{current:null},log});
  return {...commands,store,focus,bridge,travel,linked,history,log,journal,graphRef,
    get width(){const pin=graphRef.current.nodes[0]?.params.value;if(pin?.kind!=="Float")throw Error("Missing width");return pin.value;},
    edit:(width:number)=>{journal.current=pushEditorSnapshot(journal.current,graphRef.current,[],"graph");graphRef.current=graph(width);},
    pause:()=>{paused=true;},
    settle:()=>{paused=false;for(const resume of queued.splice(0))resume();}};
}

it("uses the live focused Blueprint journal for U and Redo without undoing an independent model edit",()=>{
  const f=fixture();f.edit(8.5);
  f.doUndo();
  expect(f.width).toBe(7);
  f.doRedo();
  expect(f.width).toBe(8.5);
  expect(f.travel.mock.calls).toEqual([["undo"],["redo"]]);
  expect(f.history).not.toHaveBeenCalled();
});

it("an empty owned Blueprint journal never falls through to independent native bodies",()=>{
  const f=fixture();f.doUndo();f.doRedo();
  expect(f.travel.mock.calls).toEqual([["undo"],["redo"]]);
  expect(f.history).not.toHaveBeenCalled();
  expect(f.log.mock.calls).toEqual([["info","Undo: no Blueprint change."],["info","Redo: no Blueprint change."]]);
});

it("retains the linked viewport lane's existing handled and empty results",()=>{
  const f=fixture();f.edit(8.5);
  f.linked.mockReturnValueOnce(true).mockReturnValueOnce(false);
  f.doUndo();f.doRedo();
  expect(f.travel).not.toHaveBeenCalled();
  expect(f.history).not.toHaveBeenCalled();
  expect(f.log).toHaveBeenCalledWith("info","Redo: no Blueprint change.");
});

it("keeps normal Rhino history for model focus and when no Blueprint Canvas owns the command",()=>{
  const f=fixture();f.edit(8.5);
  f.focus.current=false;f.doUndo();
  f.focus.current=true;f.bridge.current=null;f.doRedo();
  expect(f.travel).not.toHaveBeenCalled();
  expect(f.history.mock.calls).toEqual([["undo"],["redo"]]);
});

it("revalidates deferred Blueprint work when native revision advances without changing the graph owner",()=>{
  const f=fixture();f.edit(8.5);f.pause();f.doUndo();
  expect(f.travel).not.toHaveBeenCalled();
  f.store.revision++;
  // A native refresh can rerender the same Canvas and republish its bridge.
  f.bridge.current={travel:f.travel};
  f.settle();
  expect(f.width).toBe(7);
  expect(f.history).not.toHaveBeenCalled();
});

it.each(["document","graph","focus","bridge"] as const)("retires an earlier deferred graph command after %s changes",change=>{
  const f=fixture();f.edit(8.5);f.pause();f.doUndo();
  if(change==="document")f.store.session={};
  if(change==="graph")f.graphRef.current=graph(11);
  if(change==="focus")f.focus.current=false;
  if(change==="bridge")f.bridge.current=null;
  f.settle();
  expect(f.travel).not.toHaveBeenCalled();
  expect(f.history).not.toHaveBeenCalled();
});

it("keeps an already queued model Undo in the model lane when a Blueprint gains focus",()=>{
  const f=fixture();f.focus.current=false;f.pause();f.doUndo();
  f.focus.current=true;f.edit(8.5);f.settle();
  expect(f.history).toHaveBeenCalledWith("undo");
  expect(f.travel).not.toHaveBeenCalled();
});

it("does not replay a deferred model command in a replacement document",()=>{
  const f=fixture();f.focus.current=false;f.pause();f.doUndo();
  f.store.session={};f.settle();
  expect(f.history).not.toHaveBeenCalled();
  expect(f.travel).not.toHaveBeenCalled();
});
