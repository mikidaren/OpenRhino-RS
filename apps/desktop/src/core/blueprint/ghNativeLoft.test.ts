import {describe, expect, it} from "vitest";
import {prepareExactBlueprintBakeV2,resolveExactBlueprintBakeTargetV2} from "./exactBlueprintBakeV2";
import {exactBlueprintPreviewRequestV2} from "./exactBlueprintPreviewV2";
import {GH_UNMAPPED_KIND,parseGhxString} from "./ghImport";

const guid=(n:number)=>`11111111-aaaa-4aaa-8aaa-${n.toString(16).padStart(12,"0")}`;
const loft=guid(90);
const output=guid(91);
const loftType="a7a41d0a-2188-4f7a-82cc-1a2c4e4ec850";
const marker=(name:string,value:string|number)=>`<Item name="${name}">${value}</Item>`;
function line(id:number, y:number, z=0, tree="") {
  return `<Object type="Line">${marker("InstanceGuid",guid(id))}${marker("Name","Line")}
    ${marker("Start",`0,${y},${z}`)}${marker("End",`4,${y},${z}`)}
    <Outputs><Param name="Line" NickName="L" InstanceGuid="${guid(id+100)}">${tree}</Param></Outputs>
  </Object>`;
}
function normalOptions(overrides="") {
  return `<Param name="Options" NickName="O" InstanceGuid="${guid(92)}"><PersistentData>
    ${marker("Adjust","False")}${marker("Closed","False")}${marker("LoftEnds",0)}
    ${marker("LoftSimp",0)}${marker("LoftType",0)}${marker("Rebuild",10)}${marker("Refit",0.01)}
  </PersistentData></Param>`.replace("LoftType\">0</Item>",`LoftType\">${overrides||0}</Item>`);
}
function loftObject(sources: number[], options="", tree="", type=loftType) {
  return `<Object><Items>${marker("GUID",type)}${marker("Name","Loft")}</Items><Container>
    ${marker("InstanceGuid",loft)}
    <Inputs><Param name="Curves" NickName="C" InstanceGuid="${guid(93)}">
      ${sources.map((source,index)=>`<Item name="Source" index="${index}">${guid(source+100)}</Item>`).reverse().join("")}
      ${tree}
    </Param>${options}</Inputs>
    <Outputs><Param name="Loft" NickName="L" InstanceGuid="${output}"/></Outputs>
  </Container></Object>`;
}
const archive=(objects:string)=>`<Archive><DefinitionObjects>${objects}</DefinitionObjects></Archive>`;
const kind=(k:string)=>k==="nurbs.loft"?["geometry","brep"]:[];
function sections(g:ReturnType<typeof parseGhxString>["graph"],node=loft,pin="curves"):string[] {
  const wire=g.wires.find(w=>w.to_node===node&&w.to_pin===pin);
  if(!wire)return [];
  const n=g.nodes.find(n=>n.id===wire.from_node);
  if(n?.kind!=="list.collect_curves")return [wire.from_node];
  return ["list_a","list_b",...Array.from({length:12},(_,i)=>`c${i}`)]
    .flatMap(input=>sections(g,n.id,input));
}

describe("stock Grasshopper Loft import",()=>{
  it("connects ordered sections, honoring native Source indices rather than XML or node order",()=>{
    const source=archive(line(1,4)+line(3,8,1)+line(2,0)+loftObject([2,1,3],normalOptions("5")));
    const parsed=parseGhxString(source);
    expect(parsed.warnings).toEqual([]);
    expect(parsed.graph.nodes.find(n=>n.id===loft)).toMatchObject({
      kind: "nurbs.loft", params: { chord_length: { kind: "Bool", value: false } },
    });
    expect(sections(parsed.graph)).toEqual([guid(2),guid(1),guid(3)]);
    expect(parsed.graph.wires.filter(w=>w.to_node===loft&&w.to_pin==="curves")).toHaveLength(1);
    const result=exactBlueprintPreviewRequestV2(parsed.graph,kind,0.001);
    expect(result).toMatchObject({ok:true,value:{outputs:[{node:loft,port:"geometry"}]}});
  });

  it("keeps all sections when the graph needs more than one existing 12-slot collector",()=>{
    const ids=Array.from({length:14},(_,i)=>i+1);
    const parsed=parseGhxString(archive(ids.map(id=>line(id,id)).join("")+loftObject(ids,normalOptions("5"))));
    expect(sections(parsed.graph)).toEqual(ids.map(guid));
    expect(parsed.graph.nodes.filter(n=>n.kind==="list.collect_curves")).toHaveLength(2);
  });

  it("allows an absent options port and explicit flat mapping for singleton section sources",()=>{
    const result=parseGhxString(archive(line(1,0)+line(2,4)+loftObject([1,2],"",marker("DataMapping",1))));
    expect(result.graph.nodes.find(n=>n.id===loft)?.kind).toBe("nurbs.loft");
    expect(sections(result.graph)).toEqual([guid(1),guid(2)]);
  });

  it("uses exact chord length for default or explicit Normal on three unequal sections",()=>{
    for(const options of ["",normalOptions()]){
      const g=parseGhxString(archive(line(1,0)+line(2,2,2)+line(3,12)+loftObject([1,2,3],options)));
      expect(g.warnings).toEqual([]);
      expect(g.graph.nodes.find(n=>n.id===loft)).toMatchObject({
        kind: "nurbs.loft", params: { chord_length: { kind: "Bool", value: true } },
      });
      expect(g.graph.wires.filter(w=>w.to_node===loft&&w.to_pin==="curves")).toHaveLength(1);
      expect(sections(g.graph)).toEqual([guid(1),guid(2),guid(3)]);
      expect(exactBlueprintPreviewRequestV2(g.graph,kind,0.001))
        .toMatchObject({ok:true,value:{outputs:[{node:loft,port:"geometry"}]}});
    }
  });

  it.each([
    ["non-default Loft Type",normalOptions("3"),"", "non-default options"],
    ["grafted Curves","",marker("DataMapping",2),"not flattened"],
    ["two explicit branch paths","",marker("Path","{0}")+marker("Path","{1}"),"not flattened"],
    ["live Options",`<Param name="Options" NickName="O"><Item name="Source">${guid(105)}</Item></Param>`,"","Live Loft Options"],
  ])("preserves %s instead of evaluating a different surface",(_case,options,tree,message)=>{
    const parsed=parseGhxString(archive(line(1,0)+line(2,4)+line(5,8)+loftObject([1,2],options,tree)));
    expect(parsed.graph.nodes.find(n=>n.id===loft)?.kind).toBe(GH_UNMAPPED_KIND);
    expect(parsed.warnings.some(w=>w.includes(message))).toBe(true);
    expect(parsed.graph.wires.filter(w=>w.to_node===loft&&w.to_pin==="curves").map(w=>w.from_node))
      .toEqual([guid(1),guid(2)]);
    expect(parsed.graph.nodes.some(n=>n.kind==="list.collect_curves")).toBe(false);
    if(message.startsWith("Live")) expect(parsed.graph.wires.some(w=>w.to_node===loft&&w.to_pin==="options")).toBe(true);
  });

  it("preserves a definition-level Options wire without converting it to a section",()=>{
    const input=archive(line(1,0)+line(2,4)+line(3,8)+loftObject([1,2],normalOptions())+
      `<Wire From="${guid(103)}" To="${guid(92)}" />`);
    const parsed=parseGhxString(input);
    expect(parsed.warnings.some(w=>w.includes("Live Loft Options"))).toBe(true);
    expect(parsed.graph.nodes.find(n=>n.id===loft)?.kind).toBe(GH_UNMAPPED_KIND);
    expect(parsed.graph.wires.some(w=>w.from_node===guid(3)&&w.to_node===loft&&w.to_pin==="options")).toBe(true);
  });

  it("keeps distinct authored singleton paths separate unless the artist explicitly flattened them",()=>{
    const sources=line(1,0,0,marker("Path","{0}"))+line(2,4,0,marker("Path","{1}"));
    const separate=parseGhxString(archive(sources+loftObject([1,2])));
    expect(separate.graph.nodes.find(n=>n.id===loft)?.kind).toBe(GH_UNMAPPED_KIND);
    expect(separate.warnings.some(w=>w.includes("different Grasshopper branch paths"))).toBe(true);
    const flat=parseGhxString(archive(sources+loftObject([1,2],"",marker("DataMapping",1))));
    expect(sections(flat.graph)).toEqual([guid(1),guid(2)]);
  });

  it("does not infer a single branch from the absence of a Graft tag on a dynamic list",()=>{
    const divide=`<Object type="DivideCurve">${marker("InstanceGuid",guid(5))}${marker("Name","Divide Curve")}
      <Outputs><Param name="Points" NickName="P" InstanceGuid="${guid(105)}"/></Outputs></Object>`;
    const result=parseGhxString(archive(line(1,0)+line(2,4)+divide+loftObject([1,2,5],normalOptions("5"))));
    expect(result.graph.nodes.find(n=>n.id===loft)?.kind).toBe(GH_UNMAPPED_KIND);
    expect(result.warnings.some(w=>w.includes("upstream list or unknown Grasshopper data shape"))).toBe(true);
    expect(result.graph.wires.filter(w=>w.to_node===loft&&w.to_pin==="curves")).toHaveLength(3);
  });

  it("does not substitute the remaining sections if an upstream wire is missing or grafted",()=>{
    for(const source of [
      archive(line(1,0)+line(2,4)+loftObject([1,2,5],normalOptions("5"))),
      archive(line(1,0)+line(2,4,0,marker("Mapping",2))+loftObject([1,2])),
    ]){
      const result=parseGhxString(source);
      expect(result.graph.nodes.find(n=>n.id===loft)?.kind).toBe(GH_UNMAPPED_KIND);
      expect(result.graph.nodes.some(n=>n.kind==="list.collect_curves")).toBe(false);
      expect(result.graph.wires.filter(w=>w.to_node===loft&&w.to_pin==="curves")).toHaveLength(2);
    }
  });
});

it("renders and bakes one Loft from both exact alias sinks without exposing a duplicate intermediate",()=>{
  const g={
    nodes:[{id:loft,kind:"nurbs.loft"},{id:"g",kind:"output.viewport"},{id:"b",kind:"output.nurbs_brep"}],
    wires:[
      {from_node:loft,from_pin:"geometry",to_node:"g",to_pin:"geometry"},
      {from_node:loft,from_pin:"brep",to_node:"b",to_pin:"brep"},
    ],
  };
  const result=exactBlueprintPreviewRequestV2(g,kind,0.001);
  if(!result.ok)throw Error(result.error.message);
  expect(result.value.outputs).toHaveLength(1);
  const ready=result.value.outputs.map(({node,port})=>({node,port,status:"ready" as const}));
  for(const node of ["g","b"]) expect(resolveExactBlueprintBakeTargetV2(g,ready,node))
    .toEqual({kind:"pin",node:loft,port:ready[0].port});
  const publication={graph:g,evaluationRevision:1,complete:true,pins:ready};
  const bake=prepareExactBlueprintBakeV2(publication,publication,{kind:"all"},{documentId:"one",revision:0},()=>"solid");
  expect(bake.kind==="ready"&&bake.request.outputs).toHaveLength(1);
  const internal={nodes:g.nodes.map(n=>n.id==="g"?{...n,kind:"solid.offset"}:n),wires:g.wires.slice(0,1)};
  expect(exactBlueprintPreviewRequestV2(internal,kind,.001)).toMatchObject({ok:false,error:{code:"noExactOutputs"}});
});
