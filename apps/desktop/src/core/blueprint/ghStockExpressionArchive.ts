import type { PinValue } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_EXPRESSION_GUID = "9df5e896-552d-4c8c-b9ca-4fc147ffa022";
export const GH_EVALUATE_GUID = "cc2b626f-6eff-4d08-9829-2877560693f4";
export const GH_EXPRESSION_MISSING = "TomoMissingStockExpressionSources";
type Flavor = "expression"|"evaluate";
type Direction = "in"|"out";
const key=(n:ArchiveNode)=>archiveLabel(n).toLowerCase();
const match=(n:ArchiveNode,name:string)=>archiveEntries(n).find(f=>key(f)===name);
const item=(name:string,type:string,text:string,index?:number):ArchiveNode=>({
  tag:"item",attrs:{name,type,...(index===undefined?{}:{index:String(index)})},text,children:[],
});
const ordinal=(n:ArchiveNode,i:number)=>/^\d+$/.test(n.attrs.index??"")?Number(n.attrs.index):i;
function portDirection(port:ArchiveNode):Direction|undefined {
  const name=key(port);
  if(name==="inputparam"||name==="param_input")return "in";
  if(name==="outputparam"||name==="param_output")return "out";
}

export function stockExpressionPin(flavor:Flavor, index:number, dir:Direction):string {
  if(dir==="out")return index===0?"result":`out_${index}`;
  if(flavor==="evaluate"&&index===0)return "formula";
  return `v${index-(flavor==="evaluate"?1:0)}`;
}
const sources=(port:ArchiveNode|undefined)=>port?archiveEntries(port).filter(n=>key(n)==="source")
  .map(n=>n.text.toLowerCase()):[];
const expected=(port:ArchiveNode|undefined)=>{
  const n=port&&match(port,"sourcecount")?.text.trim();
  return n&&/^\d+$/.test(n)?Math.max(Number(n),sources(port).length):sources(port).length;
};
function textItem(node:ArchiveNode|undefined) {
  return node&&!node.children.length&&((node.attrs.type_code??node.attrs.type)==="10"||node.attrs.type_name==="gh_string")?node.text:undefined;
}

export function inspectStockExpression(root:ArchiveNode) {
  const container=match(root,"container"), guid=match(root,"guid")?.text.toLowerCase();
  const flavor:Flavor|undefined=guid===GH_EVALUATE_GUID?"evaluate":guid===GH_EXPRESSION_GUID?"expression":undefined;
  if(!container||!flavor)return;
  const section=match(container,"parameterdata")??container;
  const entries=archiveEntries(section);
  const inputs=new Map(entries.filter(n=>portDirection(n)==="in")
    .map((n,i)=>[stockExpressionPin(flavor,ordinal(n,i),"in"),n]));
  const outputs=new Map(entries.filter(n=>portDirection(n)==="out")
    .map((n,i)=>[stockExpressionPin(flavor,ordinal(n,i),"out"),n]));
  const formulaPort=inputs.get("formula");
  const formulaNode=flavor==="expression"?match(container,"expression"):formulaPort&&match(formulaPort,"equation");
  const formula=textItem(formulaNode);
  const variables=[...inputs].filter(([id])=>id!=="formula").sort((a,b)=>Number(a[0].slice(1))-Number(b[0].slice(1)))
    .map(([pin,n])=>({pin,symbol:(match(n,"nickname")?.text||match(n,"name")?.text.replace(/^Variable\s+/i,"")||"").trim(),node:n}));
  const missing=new Set<string>();
  const marker=match(container,GH_EXPRESSION_MISSING.toLowerCase());
  if(marker) {
    try {
      const prior:unknown=JSON.parse(marker.text);
      if(prior&&typeof prior==="object")for(const [pin,wires] of Object.entries(prior)) {
        if(inputs.has(pin)&&Array.isArray(wires)&&JSON.stringify(sources(inputs.get(pin)).sort())===JSON.stringify(wires))
          missing.add(pin);
      }
    }catch{/* Invalid archive metadata is not a permanent execution gate. */}
  }
  return {root,container,section,flavor,inputs,outputs,variables,formula,formulaNode,
    formulaSources:sources(formulaPort),formulaSourceCount:expected(formulaPort),missing};
}

export function readStockExpressionArchive(value:PinValue|undefined) {
  if(value?.kind!=="String")return;
  try{return inspectStockExpression(JSON.parse(value.value));}
  catch{/* Not a valid original Expression or Evaluate archive. */}
}

// This does not evaluate or fold anything. Live F must reach a true string
// evaluator; only the genuine dormant equation of an unconnected F is static.
export function stockStaticFormula(archive:NonNullable<ReturnType<typeof inspectStockExpression>>,liveFormula:boolean) {
  if(archive.flavor==="evaluate"&&(liveFormula||archive.formulaSourceCount||archive.missing.has("formula")))return;
  return archive.formula;
}

export function stockExpressionArchiveXml(archive:NonNullable<ReturnType<typeof inspectStockExpression>>,
  index:number,instance:string,position:readonly[number,number],
  portGuid:(pin:string,dir:Direction)=>string,sourcesFor:(pin:string)=>string[],
  missing:ReadonlySet<string>,editedFormula?:string,editedVariables?:ReadonlyMap<string,string>,
  editedLiterals?:ReadonlyMap<string,number>):string {
  const {root,container,section,flavor}=archive;
  let inIndex=0,outIndex=0;
  const liveF=flavor==="evaluate"&&(sourcesFor("formula").length>0||missing.has("formula"));
  const edited=liveF?undefined:editedFormula;
  const rewrite=(port:ArchiveNode)=>{
    const dir=portDirection(port);
    if(!dir)return port;
    const pin=stockExpressionPin(flavor,ordinal(port,dir==="in"?inIndex++:outIndex++),dir);
    const wires=dir==="in"?sourcesFor(pin):[];
    let contents=archiveEntries(port).filter(f=>!["instanceguid","source","sourcecount"].includes(key(f)));
    if(pin==="formula"&&edited!==undefined) {
      contents=contents.filter(f=>key(f)!=="equation");
      contents.push(item("Equation","10",edited));
    }
    const editedNumber=dir==="in"&&/^v\d+$/.test(pin)?editedLiterals?.get(pin):undefined;
    if(editedNumber!==undefined&&Number.isFinite(editedNumber)){
      const data=match(port,"persistentdata"),branch=data&&match(data,"branch"),row=branch&&match(branch,"item");
      const value=row&&match(row,"number");
      if(!value||!Object.is(Number(value.text),editedNumber)){
        const literal=item("number","6",Object.is(editedNumber,-0)?"-0":String(editedNumber));
        const chunk=(name:string,children:ArchiveNode[],index?:number):ArchiveNode=>(
          {tag:"chunk",attrs:{name,...(index===undefined?{}:{index:String(index)})},text:"",children});
        const path=branch&&match(branch,"path");
        contents=contents.filter(f=>key(f)!=="persistentdata");
        contents.push(chunk("PersistentData",[item("Count","3","1"),chunk("Branch",[
          item("Count","3","1"),path??item("Path","10","{0}"),chunk("Item",[literal],0),
        ],0)]));
      }
    }
    const symbol=dir==="in"&&/^v\d+$/.test(pin)?editedVariables?.get(pin):undefined;
    if(symbol!==undefined) {
      const originalName=match(port,"name")?.text;
      contents=contents.filter(f=>key(f)!=="nickname"&&!(key(f)==="name"&&originalName?.startsWith("Variable ")));
      contents.push(item("NickName","10",symbol));
      if(originalName?.startsWith("Variable "))contents.push(item("Name","10",`Variable ${symbol}`));
    }
    return {...port,children:[...contents,item("InstanceGuid","9",portGuid(pin,dir)),item("SourceCount","3",String(wires.length)),
      ...wires.map((src,i)=>item("Source","9",src,i))]};
  };
  const fields=archiveEntries(container).flatMap(n=>{
    const name=key(n);
    if(name===GH_EXPRESSION_MISSING.toLowerCase()||(flavor==="expression"&&edited!==undefined&&name==="expression"))return[];
    if(name==="instanceguid")return[{...n,text:instance}];
    if(name==="attributes")return[{...n,children:archiveEntries(n).map(attr=>key(attr)==="pivot"
      ? {...attr,children:[],text:position.join(",")} : attr)}];
    if(section!==container&&n===section)return[{...n,children:archiveEntries(n).map(rewrite)}];
    return[section===container?rewrite(n):n];
  });
  if(flavor==="expression"&&edited!==undefined)fields.push(item("Expression","10",edited));
  if(missing.size)fields.push(item(GH_EXPRESSION_MISSING,"10",JSON.stringify(Object.fromEntries(
    [...missing].map(pin=>[pin,sourcesFor(pin).map(s=>s.toLowerCase()).sort()])))));
  return xmlChunk({...root,attrs:{...root.attrs,index:String(index)},children:archiveEntries(root)
    .map(n=>n===container?{...container,children:fields}:n)}).replace(/\r/g,"&#13;");
}
