import {parseGhxString} from "./ghImport";
import {exportBlueprintToGhx} from "./ghExport";
import { describe,expect,it } from "vitest";
import { archiveEntries,archiveLabel,xmlChunk,type ArchiveNode } from "./ghListItemArchive";
import { GH_EXPRESSION_GUID,GH_EVALUATE_GUID,GH_EXPRESSION_MISSING,stockStaticFormula,readStockExpressionArchive,
  inspectStockExpression,stockExpressionPin,stockExpressionArchiveXml } from "./ghStockExpressionArchive";
const src="7e130274-20b8-432c-a7bd-44efed144d86";
const replacement="1735f4e0-1e9b-4c59-a783-09c3a0b8e509";
const instance="184311ee-7f58-40fd-ab08-3f0b4bda93f5";
const item=(name:string,text:string,type="10",index?:number):ArchiveNode=>({tag:"Item",attrs:{name,type,...(index===undefined?{}:{index:String(index)})},text,children:[]});
const chunk=(name:string,children:ArchiveNode[],index?:number):ArchiveNode=>({tag:"chunk",attrs:{name,...(index===undefined?{}:{index:String(index)})},text:"",children});
const port=(direction:string,index:number,name:string,nickname:string,extra:ArchiveNode[]=[])=>chunk(direction,
 [item("InstanceGuid","old-"+nickname,"9"),item("Name",name),item("NickName",nickname),...extra],index);
function record(evaluate:boolean,formula:string,formulaSource:string[]=[]){
 const variable=port("InputParam",evaluate?1:0,"Variable x","x",[item("Source",src,"9",0),item("SourceCount","1","3")]);
 const output=port("OutputParam",0,"Result",evaluate?"r":"R");
 return chunk("Object",[item("GUID",evaluate?GH_EVALUATE_GUID:GH_EXPRESSION_GUID,"9"),item("Name",evaluate?"Evaluate":"Expression"),
   chunk("Container",[item("InstanceGuid",instance,"9"),...(evaluate?[]:[item("Expression",formula)]),
     chunk("ParameterData",[item("InputCount",evaluate?"2":"1","3"),item("InputId","stock-type-id-for-x","9",evaluate?1:0),
       item("OutputCount","1","3"),item("OutputId","result-stock-type-id","9",0),...(evaluate?[
         port("InputParam",0,"Expression","F",[item("Equation",formula),item("SourceCount",String(formulaSource.length),"3"),
          ...formulaSource.map((s,k)=>item("Source",s,"9",k))])
       ]:[]),variable,output]),
   ]),
 ]);
}
const addr=(pin:string,dir:string)=>`${dir}-${pin}`;
describe("stock Expression/Evaluate source archives",()=>{
  it("keeps genuine distinct formula locations and offsets variable x to native v0, without evaluating",()=>{
    const text="10^-2 * x^2 + 20";
    const expression=readStockExpressionArchive({kind:"String",value:JSON.stringify(record(false,text))})!;
    const evaluate=inspectStockExpression(record(true,text))!;
    expect(expression.flavor).toBe("expression");
    expect(evaluate.flavor).toBe("evaluate");
    expect(expression.formula).toBe(text);
    expect(evaluate.formula).toBe(text);
    expect(stockStaticFormula(evaluate,false)).toBe(text);
    expect(evaluate.variables.map(v=>[v.symbol,v.pin])).toEqual([["x","v0"]]);
    expect(stockExpressionPin("evaluate",0,"in")).toBe("formula");
    expect(stockExpressionPin("evaluate",1,"in")).toBe("v0");
    expect(stockExpressionPin("expression",0,"out")).toBe("result");
  });

  it("writes changed formula and variable name only at the real stock location, without reviving old wiring",()=>{
    for(const evalMode of [false,true]){
      const archive=inspectStockExpression(record(evalMode,"x^2"))!;
      const changed="rise^3 + 0.25";
      const xml=stockExpressionArchiveXml(archive,0,instance,[0,0],addr,
        pin=>pin==="v0"?[replacement]:[],new Set(),changed,new Map([["v0","rise"]]));
      expect(xml).toContain(evalMode?GH_EVALUATE_GUID:GH_EXPRESSION_GUID);
      expect(xml).toContain(evalMode?'name="Equation"':'name="Expression"');
      expect(xml).toContain(changed);
      expect(xml).not.toContain("x^2");
      expect(xml).not.toContain(src);
      expect(xml).toContain(replacement);
      expect(xml).toContain(">Variable rise<");
      expect(xml).toContain(">rise<");
      expect(xml).toContain("stock-type-id-for-x");
      expect(xml).toContain("result-stock-type-id");
      expect(xml).toContain("out-result");
    }
  });

  it("never uses dormant Evaluate F for a real live or missing F, but deletion of a resolved wire can expose it",()=>{
    const a=inspectStockExpression(record(true,"x^2",[src]))!;
    expect(a.formulaSourceCount).toBe(1);
    expect(stockStaticFormula(a,false)).toBeUndefined();
    expect(stockStaticFormula(a,true)).toBeUndefined();
    const xml=stockExpressionArchiveXml(a,0,instance,[0,0],addr,p=>p==="formula"?[replacement]:[],new Set(),"x^4");
    expect(xml).toContain("x^2");
    expect(xml).not.toContain("x^4");
    expect(xml).toContain(replacement);
    expect(xml).not.toContain(src);
    const deleted=stockExpressionArchiveXml(a,0,instance,[0,0],addr,()=>[],new Set(),undefined);
    expect(deleted).toContain("x^2");
    expect(deleted).not.toContain(src);
    expect(deleted).not.toContain(GH_EXPRESSION_MISSING);
    const explicit=inspectStockExpression(record(true,"x^2"))!;
    expect(stockStaticFormula(explicit,true)).toBeUndefined();
    expect(stockStaticFormula(explicit,false)).toBe("x^2");
  });

  it("can preserve unsupported formula syntax without pretending it is a scalar program",()=>{
    const text='Format(x,"0.0") & "\r\n"';
    const a=inspectStockExpression(record(true,text))!;
    const xml=stockExpressionArchiveXml(a,1,instance,[0,0],addr,()=>[],new Set(["formula"]));
    expect(xml).toContain("Format(x,");
    expect(xml).toContain("&amp;");
    expect(xml).toContain("&#13;");
    expect(xml).toContain(GH_EXPRESSION_MISSING);
    const c=archiveEntries(a.root).find(n=>archiveLabel(n)==="Container")!;
    c.children.push(item(GH_EXPRESSION_MISSING,JSON.stringify({formula:[]})));
    expect(stockStaticFormula(inspectStockExpression(a.root)!,false)).toBeUndefined();
  });
});

const panel=(uuid:string,text:string)=>chunk("Object",[item("GUID","59e0b89a-e487-49f8-bab8-b5bab16be14c","9"),
 chunk("Container",[item("InstanceGuid",uuid,"9"),item("Name","Panel"),item("UserText",text)])]);
const load=(...objects:ArchiveNode[])=>parseGhxString(`<Archive><chunk name="DefinitionObjects">${objects.map(xmlChunk).join("")}</chunk></Archive>`).graph;
const cold=(g:ReturnType<typeof load>)=>parseGhxString(exportBlueprintToGhx(g).xml).graph;
const find=(g:ReturnType<typeof load>)=>g.nodes.find(n=>n.params.gh_expression_original)!;
describe("registered Expression and Evaluate stock exchange",()=>{
 it("keeps live F opaque without replacing it by the dormant formula; explicit wire removal restores native scalar",()=>{
   const initial=load(panel(src,"2"),panel(replacement,"x+100"),record(true,"x^2",[replacement]));
   const r=cold(cold(initial)), e=find(r);
   expect(e.kind).toBe("gh.unmapped");
   expect(e.params.expression).toEqual({kind:"String",value:"x^2"});
   expect(r.wires.filter(w=>w.to_node===e.id).map(w=>w.to_pin).sort()).toEqual(["expression","v0"]);
   r.wires=r.wires.filter(w=>w.to_node!==e.id||w.to_pin!=="expression");
   const recovered=cold(cold(r)), n=find(recovered);
   expect(n.kind).toBe("math.expression_scalar");
   expect(n.params.expression).toEqual({kind:"String",value:"x^2"});
   expect(recovered.wires.filter(w=>w.to_node===n.id).map(w=>w.to_pin)).toEqual(["v0"]);
 });
 it("does not wake dormant F if an unrelated variable is edited while F is genuinely missing",()=>{
   const initial=load(panel(src,"2"),record(true,"x^2",[replacement]));
   const r=cold(cold(initial)), e=find(r);
   expect(e.kind).toBe("gh.unmapped");
   expect(readStockExpressionArchive(e.params.gh_expression_original)?.missing.has("formula")).toBe(true);
   const source=r.nodes.find(n=>n.params.user_text)!;
   source.params.user_text={kind:"String",value:"7"};
   const reopened=cold(r), unready=find(reopened);
   expect(unready.kind).toBe("gh.unmapped");
   expect(readStockExpressionArchive(unready.params.gh_expression_original)?.missing.has("formula")).toBe(true);
 });
 it("does not suppress an existing numeric Panel promotion for another native Float consumer",()=>{
   const g=load(panel(src,"2"),record(true,"x^2"));
   const source=g.nodes.find(n=>n.id===src)!;
   g.nodes.push({id:"native-unit-test",kind:"math.make_vec3",label:"Unit Z",params:{},position:[0,0]});
   g.wires.push({id:"native-consumer",from_node:source.id,from_pin:"panel",to_node:"native-unit-test",to_pin:"z"});
   const r=cold(g), e=find(r);
   expect(e.kind).toBe("math.expression_scalar");
   expect(r.nodes.some(n=>n.kind==="input.float_literal")).toBe(true);
   expect(r.wires.some(w=>w.to_node===e.id&&w.from_pin==="value"&&w.to_pin==="v0")).toBe(true);
 });
 it("exports actual edited symbol names and formula without freezing their mathematical value",()=>{
   const g=load(panel(src,"2"),record(false,"x+3"));
   const n=find(g);expect(n.kind).toBe("math.expression_scalar");
   n.params.expression={kind:"String",value:"rise^3-2"};
   n.params.variable_slots={kind:"String",value:'["rise"]'};
   const r=cold(cold(g));
   expect(find(r).kind).toBe("math.expression_scalar");
   expect(find(r).params.expression).toEqual({kind:"String",value:"rise^3-2"});
   expect(find(r).params.variable_slots).toEqual({kind:"String",value:'["rise"]'});
   expect(r.wires.some(w=>w.to_node===find(r).id&&w.to_pin==="v0")).toBe(true);
 });
});
