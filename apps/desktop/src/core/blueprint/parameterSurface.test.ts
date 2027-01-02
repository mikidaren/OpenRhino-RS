import {describe,expect,it} from "vitest";
import type {BlueprintGraph,BlueprintPublicParameter,NodeInstance,Wire} from "../../types/blueprint";
import {buildCatalog,fv,iv,bv,sv} from "./catalog";
import {describeParameterSurface,displayNumber,storageNumber,sliderDomain,withPublicParameters,reconcilePublicParameters,editableParameterPins,readParameterSurface,applyClonedParameterFormulas,snapshotFormulaValues} from "./parameterSurface";
import {duplicateBlueprintCluster,packBlueprintCluster,unpackBlueprintCluster} from "./blueprintClusters";
import {duplicateBlueprintEditorSelection} from "./duplicateBlueprintSelection";
import {deserializeTomo3DProject,serializeTomo3DProjectStrict} from "../projectIO";
import {serializeStandaloneBlueprint} from "./standaloneBlueprintFile";
const catalog=buildCatalog();
const node=(id:string,kind:string,params:NodeInstance["params"]={}):NodeInstance=>({id,kind,position:[0,0],params});
const graph=(nodes:NodeInstance[],wires:Wire[]=[]):BlueprintGraph=>({version:"1",name:"Public contract",description:"",nodes,wires});
const p=(id:string,nodeId:string,paramKey="value",pinType:BlueprintPublicParameter["pinType"]="Float",patch:Partial<BlueprintPublicParameter>={}):BlueprintPublicParameter=>({id,key:id,label:id,scope:"global",target:{nodeId,paramKey,pinDirection:"Output"},pinType,control:pinType==="Float"||pinType==="Int"?"number":pinType==="Bool"?"toggle":"text",...patch});
const read=(g:BlueprintGraph)=>{const d=describeParameterSurface(g,catalog);expect(d.ok).toBe(true);if(!d.ok)throw Error(d.error);return d.parameters;};

describe("public Blueprint parameter surface",()=>{
  it("reads only canonical scalar values and catalog defaults; soft bounds and units never clamp",()=>{
    const g=withPublicParameters(graph([node("slider","input.float_slider",{value:fv(2.5),min:fv(0),max:fv(2)}),node("flag","input.bool_toggle"),node("text","output.viewport",{name:sv("窗")})]),[
      p("width","slider","value","Float",{control:"slider",storageUnit:"m",displayUnit:"mm",min:0,max:2,step:.05}),p("enabled","flag","value","Bool"),p("label","text","name","String",{target:{nodeId:"text",paramKey:"name",pinDirection:"Input"}})]);
    const rows=read(g);expect(rows[0]).toMatchObject({current:fv(2.5),outsideRecommendedRange:true});expect(rows[1].current).toEqual(bv(false));expect(rows[2].current).toEqual(sv("窗"));
    expect(displayNumber(2.5,rows[0])).toBe(2500);expect(storageNumber(3700,rows[0])).toEqual(fv(3.7));expect(sliderDomain(rows[0],g.nodes[0])).toEqual([0,2000]);
    expect(g.nodes[0].params.value).toEqual(fv(2.5));
  });
  it("rejects duplicate aliases and wired targets but leaves original graph untouched",()=>{
    const base=graph([node("n","input.float_literal",{value:fv(4)}),node("box","solid.box",{width:fv(2)})],[{id:"w",from_node:"n",from_pin:"value",to_node:"box",to_pin:"width"}]);
    const bad=p("width","box","width","Float",{target:{nodeId:"box",paramKey:"width",pinDirection:"Input"}});
    expect(describeParameterSurface(withPublicParameters(base,[bad]),catalog).ok).toBe(false);
    const same=p("id1","n");expect(readParameterSurface(withPublicParameters(base,[same,{...bad,key:"id1"}]).parameterSurface).ok).toBe(false);
    expect(base.wires.length).toBe(1);expect(base.nodes[1].params.width).toEqual(fv(2));
  });
  it("shares native alias and legacy-default migration; a canonical target cannot expose an aliased incoming wire",()=>{
    const old=node("old","solid.truncated_pyramid",{bottom_radius:fv(8),top_radius:fv(2),sides:iv(5)}),sample=node("sample","solid.paraboloid",{u_steps:iv(32)});
    const a=p("radius","old","radius","Float",{target:{nodeId:"old",paramKey:"radius",pinDirection:"Input"}}),b=p("height","sample","height","Float",{target:{nodeId:"sample",paramKey:"height",pinDirection:"Input"}});
    const g=withPublicParameters(graph([old,sample]),[a,b]);expect(read(g).map(r=>r.current)).toEqual([fv(8),fv(3)]);expect(old.params.bottom_radius).toEqual(fv(8));
    const wired=withPublicParameters(graph([old,sample,node("source","input.float_literal",{value:fv(3)})],[{id:"w",from_node:"source",from_pin:"value",to_node:"old",to_pin:"bottom_radius"}]),[a]);
    expect(describeParameterSurface(wired,catalog).ok).toBe(false);
    expect(editableParameterPins(wired,old,catalog.find(n=>n.kind===old.kind)!).some(x=>x.pin.id==="radius")).toBe(false);
  });
  it("supports authored enum values, portable integers, and out-of-options existing values",()=>{
    const g=graph([node("count","input.int_literal",{value:iv(7)})]);const row=p("count","count","value","Int",{control:"enum",options:[{label:"Three",value:{kind:"Int",value:3}},{label:"Five",value:{kind:"Int",value:5}}]});
    expect(read(withPublicParameters(g,[row]))[0].currentInOptions).toBe(false);
    expect(describeParameterSurface(withPublicParameters(g,[{...row,defaultValue:{kind:"Int",value:7}}]),catalog).ok).toBe(false);
    expect(storageNumber(1.5,row)).toBeUndefined();expect(storageNumber(9007199254740992,row)).toBeUndefined();
  });
  it("absorbs only genuine Int unit-conversion roundoff and rejects ambiguous cluster ownership",()=>{
    const angle=p("angle","n","value","Int",{storageUnit:"deg",displayUnit:"rad"});
    for(const degrees of [15,29]){expect(storageNumber(displayNumber(degrees,angle),angle)).toEqual(iv(degrees));expect(storageNumber(degrees,{...angle,displayUnit:"deg"})).toEqual(iv(degrees));}
    expect(storageNumber(displayNumber(15.5,angle),angle)).toBeUndefined();expect(storageNumber(1.0000000000000002,{...angle,storageUnit:"unitless",displayUnit:"unitless"})).toBeUndefined();
    expect(storageNumber(Infinity,angle)).toBeUndefined();expect(storageNumber(displayNumber(9007199254740992,angle),angle)).toBeUndefined();
    const base=graph([node("n","input.int_literal",{value:iv(15)})]);let g=packBlueprintCluster(base,["n"],catalog,"owner","Module");g=withPublicParameters(g,[{...angle,scope:"cluster",clusterId:"owner"}]);
    expect(read(g)[0].id).toBe(angle.id);expect(describeParameterSurface({...g,clusters:[...g.clusters!,{...g.clusters![0],id:"other"}]},catalog).ok).toBe(false);
    const promoted=withPublicParameters(g,[angle]);expect(read(promoted)[0]).toMatchObject({id:angle.id,scope:"global",current:iv(15)});expect(promoted.nodes).toBe(g.nodes);
  });
  it("duplicates module parameter identities and target node remapping without touching original values; unpack promotes scope",()=>{
    const base=graph(Array.from({length:240},(_,i)=>node("n"+i,"input.float_literal",{value:fv(i)})));
    let g=packBlueprintCluster(base,base.nodes.slice(0,120).map(n=>n.id),catalog,"mod1","Module 1");g=packBlueprintCluster(g,base.nodes.slice(120).map(n=>n.id),catalog,"mod2","Module 2");
    const pub=p("height","n1","value","Float",{scope:"cluster",clusterId:"mod1"});g=withPublicParameters(g,[pub,p("depth","n130","value","Float",{scope:"cluster",clusterId:"mod2"})]);
    let id=0;const cloned=duplicateBlueprintCluster(g,"mod1",kind=>kind+"_"+ ++id)!;
    const rows=read(cloned.graph);expect(rows).toHaveLength(3);expect(rows[2]).toMatchObject({clusterId:cloned.clusterId,scope:"cluster",current:fv(1)});expect(rows[2].id).not.toBe(pub.id);expect(rows[2].key).not.toBe(pub.key);expect(rows[2].target.nodeId).not.toBe(pub.target.nodeId);
    const unpacked=reconcilePublicParameters(cloned.graph,unpackBlueprintCluster(cloned.graph,cloned.clusterId),catalog);expect(read(unpacked)[2]).toMatchObject({scope:"global",id:rows[2].id});expect(read(unpacked)[2].clusterId).toBeUndefined();expect(g.nodes).toHaveLength(240);expect(cloned.graph.nodes).toHaveLength(360);
  });
  it("removes a newly wired backing exposure and a deleted target in the same graph edit",()=>{
    const g=withPublicParameters(graph([node("n","input.float_literal",{value:fv(4)}),node("box","solid.box",{width:fv(2)})]),[p("source","n"),p("width","box","width","Float",{target:{nodeId:"box",paramKey:"width",pinDirection:"Input"}})]);
    const connected=reconcilePublicParameters(g,{...g,wires:[{id:"w",from_node:"n",from_pin:"value",to_node:"box",to_pin:"width"}]},catalog);expect(read(connected).map(p=>p.id)).toEqual(["source"]);
    const deleted=reconcilePublicParameters(connected,{...connected,nodes:[],wires:[]},catalog);expect(read(deleted)).toEqual([]);expect(read(g)).toHaveLength(2);
  });
  it("preserves authored formulas and rejects nonnumeric formula metadata without evaluating in JS",()=>{
    const base=graph([node("n","input.float_literal",{value:fv(3)}),node("flag","input.bool_toggle")]);
    const row=p("height","n","value","Float",{storageUnit:"m",formula:"2.8m + thickness"});
    const g=withPublicParameters(base,[row]);
    expect(read(g)[0].formula).toBe(row.formula);
    // This UI snapshot is not the formula evaluator; Rust will materialize it.
    expect(read(g)[0].current).toEqual(fv(3));
    for(const payload of [serializeStandaloneBlueprint(g,[]),serializeTomo3DProjectStrict({blueprint:g})]){
      const opened=deserializeTomo3DProject(payload);expect(opened.ok).toBe(true);
      if(opened.ok)expect(opened.project.blueprint.parameterSurface).toEqual(g.parameterSurface);
    }
    expect(readParameterSurface(withPublicParameters(base,[p("bad","flag","value","Bool",{formula:"1"})]).parameterSurface).ok).toBe(false);
    expect(readParameterSurface(withPublicParameters(base,[{...row,formula:" "}]).parameterSurface).ok).toBe(false);
  });
  it("formula cluster copies require a complete parser-backed rewrite receipt before publication",()=>{
    const base=graph([node("a","input.float_literal",{value:fv(200)}),node("b","input.float_literal",{value:fv(3)}),node("external","input.float_literal",{value:fv(2)})]);
    let g=packBlueprintCluster(base,["a","b"],catalog,"mod","Module");
    const thickness=p("thickness","a","value","Float",{scope:"cluster",clusterId:"mod",storageUnit:"mm"});
    const height=p("height","b","value","Float",{scope:"cluster",clusterId:"mod",storageUnit:"m",formula:"2.8m + thickness + external"});
    g=withPublicParameters(g,[thickness,height,p("external","external")]);
    let k=0;const allocate=(kind:string)=>kind+"_copy_"+ ++k;
    expect(()=>duplicateBlueprintCluster(g,"mod",allocate)).toThrow("native reference remapper");
    const copies=new Map<string,string>();const draft=duplicateBlueprintCluster(g,"mod",allocate,{formulaDraftCopies:copies})!;
    expect(copies.size).toBe(2);
    expect(()=>applyClonedParameterFormulas(draft.graph,copies,{})).toThrow("Incomplete");
    const h=copies.get(height.id)!,t=copies.get(thickness.id)!;
    const reply={[h]:"2.8m + ${"+t+"} + external"};
    const final=applyClonedParameterFormulas(draft.graph,copies,reply);
    expect(read(final).find(p=>p.id===h)?.formula).toBe(reply[h]);
    expect(read(final).find(p=>p.id===height.id)?.formula).toBe(height.formula);
    expect(g.nodes).toHaveLength(3);
    const resolved=read(final).map(p=>p.id===h?{...p,current:{kind:"Float" as const,value:3.2}}:p);
    const snap=snapshotFormulaValues(final,resolved),target=read(final).find(p=>p.id===h)!.target;
    expect(snap.nodes.find(n=>n.id===target.nodeId)?.params[target.paramKey]).toEqual(fv(3.2));
    expect(final.nodes.find(n=>n.id===target.nodeId)?.params[target.paramKey]).toEqual(fv(3));
  });
  it("remaps a mixed cluster and ordinary selection as one parameter/wire draft",()=>{
    const nodes=[node("a","input.float_literal",{value:fv(200)}),node("b","input.float_literal",{value:fv(3)}),node("outside","input.float_literal",{value:fv(0.5)}),node("leave","input.float_literal",{value:fv(1)}),node("consumer","math.add",{b:fv(0)})];
    const wire:Wire={id:"cross",from_node:"b",from_pin:"value",to_node:"consumer",to_pin:"a"};
    let g=packBlueprintCluster(graph(nodes,[wire]),["a","b"],catalog,"module","Module");
    g=withPublicParameters(g,[p("thickness","a","value","Float",{scope:"cluster",clusterId:"module"}),p("height","b","value","Float",{scope:"cluster",clusterId:"module",formula:"thickness + outside + leave"}),p("outside","outside"),p("leave","leave")]);
    let serial=0;const uid=(kind:string)=>kind+"_mixed_"+ ++serial;
    const copies=new Map<string,string>(),draft=duplicateBlueprintEditorSelection(g,["module","outside","consumer"],null,uid,copies);
    expect([...copies.keys()]).toEqual(["thickness","height","outside"]);expect(draft.graph.wires).toHaveLength(2);
    const h=copies.get("height")!,a=copies.get("thickness")!,b=copies.get("outside")!;
    const remapped="${"+a+"} + ${"+b+"} + leave";
    const result=applyClonedParameterFormulas(draft.graph,copies,{[h]:remapped});
    const rows=read(result);expect(rows.find(r=>r.id===h)?.formula).toBe(remapped);
    expect(rows.find(r=>r.id==="height")?.formula).toBe("thickness + outside + leave");
    const cloneNode=rows.find(r=>r.id===h)!.target.nodeId;
    expect(result.wires[1].from_node).toBe(cloneNode);
    expect(result.wires[1].to_node).toBe(draft.copiedIds[draft.copiedIds.length-1]);
  });
  it("round-trips valid and future/invalid metadata without altering old graphs",()=>{
    const base=graph([node("x","input.float_literal",{value:fv(12)})]);
    for(const raw of [undefined,{schema:"future/9",parameters:[{opaque:9}]},{schema:"tomo.blueprint.parameter-surface/1",parameters:[p("a","x")]}]){
      const g:BlueprintGraph={...base,...(raw===undefined?{}:{parameterSurface:raw})};
      for(const payload of [serializeStandaloneBlueprint(g,[]),serializeTomo3DProjectStrict({blueprint:g})]){
        const opened=deserializeTomo3DProject(payload);expect(opened.ok).toBe(true);if(opened.ok)expect(opened.project.blueprint.parameterSurface).toEqual(raw);
      }
    }
  });
});
