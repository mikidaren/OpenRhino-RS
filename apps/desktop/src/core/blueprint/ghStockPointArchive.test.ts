import { describe, expect, it } from "vitest";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";
import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";
import {
  GH_STOCK_POINT_GUID, GH_POINT_MISSING_SOURCE, inspectStockPoint, readStockPointArchive, typedStockPoint,
  stockPointArchiveXml, stockPointCoordinate, stockPointParams,
} from "./ghStockPointArchive";

const i = (name: string, text: string, type = "10", children: ArchiveNode[] = []): ArchiveNode =>
  ({tag:"Item",attrs:{name,type},children,text});
const c = (tag: string, children: ArchiveNode[], index?: string): ArchiveNode =>
  ({tag,attrs:index === undefined ? {} : {index},children,text:""});
const coordinate = (text: string, name="Coordinate", type="51") => i(name,text,type);
const xyz = (x: string, y: string, z: string): ArchiveNode =>
  i("Coordinate","","51",[...["Z","X","Y"].map((tag,j)=>({tag,attrs:{},children:[],text:[z,x,y][j]}))]);
const branch = (path: string, j: number, rows: ArchiveNode[]) => c("Branch",[
  i("Count",String(rows.length),"3"),i("Path",path),...rows.map((r,k)=>c("Item",[r],String(k))),
],String(j));
const data = (...branches: ArchiveNode[]) => c("PersistentData",[i("Count",String(branches.length),"3"),...branches]);
const one = (datum: ArchiveNode,path="{0}") => data(branch(path,0,[datum]));
const pid = "f9fe6540-bd8a-4c9d-ac72-4fcfd1052c9f";
const source = "8c3c1073-618a-4038-93ce-72c7d9c9c0a2";
const other = "66bd0381-403e-4392-a9ee-f90920b03cf7";
const stock = (fields: ArchiveNode[], guid=GH_STOCK_POINT_GUID) => c("Object",[
  i("GUID",guid,"9"),i("Name","Point"),c("Container",[i("InstanceGuid",pid,"9"),i("NickName","Pt"),
    c("Attributes",[i("Pivot","4,3","31")]),...fields]),
]);

describe("standalone stock Point archive",()=>{
  it("reads precise Tower-style binary Coord and tightly adjacent structured GHX fields with independent scalar values",()=>{
    const actual = {x:-2.61180579741526,y:-25.3991687227753,z:0};
    const binary = inspectStockPoint(stock([one(coordinate("-2.61180579741526,-25.3991687227753,0"))]))!;
    expect(binary.stored?.point).toEqual(actual);
    const xml = inspectStockPoint(stock([one(xyz("3.5","-4.25","2.75"))]))!;
    expect(xml.stored?.point).toEqual({x:3.5,y:-4.25,z:2.75});
    const edited = {x:3.5,y:-0,z:-7.000000125};
    const archive = inspectStockPoint(stock([one(xyz("3.5","-4.25","2.75"),"{3;7}")]))!;
    expect(stockPointCoordinate(stockPointParams(edited))).toEqual(edited);
    const written = stockPointArchiveXml(archive,0,pid,[0,0],[],false,edited);
    expect(written).toContain("<X>3.5</X><Y>-0</Y><Z>-7.000000125</Z>");
    expect(written).toContain("{3;7}");
    expect(archive.stored?.point.y).toBe(-4.25);
  });

  it("does not turn different point types, Vector, missing or malformed coordinates into a valid singleton",()=>{
    expect(inspectStockPoint(stock([one(coordinate("1,2,3"))],other))).toBeUndefined();
    expect(inspectStockPoint(stock([]))?.stored).toBeUndefined();
    expect(readStockPointArchive({kind:"String",value:"null"})).toBeUndefined();
    for(const datum of [coordinate("1,2,3","Vector"),coordinate("1,2,3","Coordinate","50"),
      coordinate("1,2,NaN"),coordinate("1,2"),coordinate("1,2,3,4"),coordinate("1,,3"),
      xyz("3.5","-4.25 2.75","2.75"),i("Coordinate","","51",[c("X",[]),c("Y",[]),c("Z",[])])])
      expect(typedStockPoint(datum)).toBeUndefined();
    expect(stockPointCoordinate(stockPointParams({x:-0,y:1e-19,z:5}))).toEqual({x:-0,y:1e-19,z:5});
  });

  it("roundtrips typed entries, explicit paths, the empty branch and duplicates without first-item projection",()=>{
    const a=coordinate("3.5,-4.25,2.75"),b=coordinate("0,-0.25,9");
    const raw=stock([data(branch("{2;4}",0,[a,coordinate("-6,0,0")]),branch("{3}",1,[]),branch("{7;1}",2,[b,b]))]);
    const archive=readStockPointArchive({kind:"String",value:JSON.stringify(raw)})!;
    expect(archive.stored).toBeUndefined();
    const written=stockPointArchiveXml(archive,1,pid,[15,7],[],false);
    for(const path of ["{2;4}","{3}","{7;1}"])expect(written).toContain(path);
    expect(written.match(/type_code="51"/g)).toHaveLength(4);
    expect(written.match(/<X>0<\/X><Y>-0.25<\/Y><Z>9<\/Z>/g)).toHaveLength(2);
    expect(written).toContain('<X>15</X><Y>7</Y>');
    expect(archiveEntries(archive.container).map(archiveLabel)).toContain("PersistentData");
  });

  it("uses edited live relay relations, no stale source or invented coordinate even with no sources",()=>{
    const original=stock([i("SourceCount","1","3"),i("Source",source,"9")]);
    const relay=inspectStockPoint(original)!;
    expect(relay.declared).toBe(1);
    expect(relay.sources).toEqual([source]);
    expect(relay.stored).toBeUndefined();
    const replaced=stockPointArchiveXml(relay,0,pid,[0,0],[other],false);
    expect(replaced).not.toContain(source);
    expect(replaced).toContain(other);
    expect(replaced).not.toContain("Coordinate");
    const removed=stockPointArchiveXml(relay,0,pid,[0,0],[],false);
    expect(removed).not.toContain(source);
    expect(removed).not.toContain(other);
    expect(removed).not.toContain("Coordinate");
    expect(removed).not.toContain(GH_POINT_MISSING_SOURCE);
    const partial=stockPointArchiveXml(relay,0,pid,[0,0],[other],true);
    expect(partial).toContain(GH_POINT_MISSING_SOURCE);
    expect(partial).not.toContain(source);
  });
});

const changeInstance = (object: ArchiveNode, id: string) => {
  const container = archiveEntries(object).find(n=>archiveLabel(n)==="Container")!;
  archiveEntries(container).find(n=>archiveLabel(n)==="InstanceGuid")!.text=id;
  return object;
};
const parse = (...records: ArchiveNode[]) => parseGhxString(
  `<Archive><chunk name="DefinitionObjects">${records.map(xmlChunk).join("")}</chunk></Archive>`).graph;
const cold = (graph: ReturnType<typeof parse>) => parseGhxString(exportBlueprintToGhx(graph).xml).graph;
const pointNodes = (graph: ReturnType<typeof parse>) => graph.nodes.filter(n=>n.kind==="input.vec3"||n.params.gh_stock_point_original);
const arc = (graph: ReturnType<typeof parse>) => graph.wires.map(w=>[w.from_node,w.from_pin,w.to_node,w.to_pin]);

describe("registered stock Point import and GHX exchange",()=>{
  it("reads independent XYZ axes without downstream context and cold-reopens an actual edit",()=>{
    const g = parse(stock([one(xyz("3.5","-4.25","2.75"),"{3;7}")]));
    const node = g.nodes.find(n=>n.id===pid)!;
    expect(node.kind).toBe("input.vec3");
    expect(stockPointCoordinate(node.params)).toEqual({x:3.5,y:-4.25,z:2.75});
    node.params.y = {kind:"Float",value:-0};
    const [again] = pointNodes(cold(cold(g)));
    expect(stockPointCoordinate(again.params)).toEqual({x:3.5,y:-0,z:2.75});
    expect(readStockPointArchive(again.params.gh_stock_point_original)?.stored?.point).toEqual({x:3.5,y:-0,z:2.75});
    expect(exportBlueprintToGhx(g).xml).toContain("{3;7}");
  });

  it("preserves all tree coordinates and raw Point identity without inventing an origin for distinct empty Point",()=>{
    const q=coordinate("0,-0.25,9");
    const tree=stock([data(branch("{2;4}",0,[coordinate("-6,0,0")]),branch("{3}",1,[]),branch("{7;1}",2,[q,q]))]);
    const g = parse(tree,changeInstance(stock([]),other));
    const r=cold(cold(g)), [multi,empty]=pointNodes(r);
    expect(multi.kind).toBe("gh.unmapped");
    expect(empty.kind).toBe("gh.unmapped");
    expect(empty.params.x).toBeUndefined();
    const xml=exportBlueprintToGhx(r).xml;
    expect(xml.split(GH_STOCK_POINT_GUID)).toHaveLength(3);
    expect(xml.match(/type_code="51"/g)).toHaveLength(3);
    expect(xml.match(/<X>0<\/X><Y>-0.25<\/Y><Z>9<\/Z>/g)).toHaveLength(2);
    expect(xml).toContain("{3}");
  });

  it("keeps Point-to-Point references on one Vec3 socket, and promotes an explicitly exposed dormant point after wire deletion",()=>{
    const producer=stock([one(coordinate("1.75,-2.25,3"))]);
    const relay=changeInstance(stock([i("SourceCount","1","3"),i("Source",pid,"9"),one(coordinate("-7,0,8.5"))]),other);
    const g=parse(producer,relay);
    expect(arc(g)).toEqual([[pid,"vec",other,"vec"]]);
    const r=cold(cold(g)),[sourceNode, relayNode] = pointNodes(r);
    expect(relayNode.kind).toBe("gh.unmapped");
    expect(arc(r)).toEqual([[sourceNode.id,"vec",relayNode.id,"vec"]]);
    r.wires=[];
    const recovered=cold(r);
    expect(recovered.wires).toHaveLength(0);
    const nodes=pointNodes(recovered);
    expect(nodes.every(n=>n.kind==="input.vec3")).toBe(true);
    expect(stockPointCoordinate(nodes[1].params)).toEqual({x:-7,y:0,z:8.5});
  });

  it("uses ordinary Construct Point for independently rewired native XYZ, without replaying the stock literal",()=>{
    const graph = parse(stock([one(coordinate("2,3,4"),"{3;7}")]));
    graph.nodes.push({id:"value",kind:"input.float_literal",params:{value:{kind:"Float",value:17}},position:[0,0]});
    graph.wires.push({id:"axis",from_node:"value",from_pin:"value",to_node:pid,to_pin:"y"});
    const xml = exportBlueprintToGhx(graph).xml;
    expect(xml).not.toContain(GH_STOCK_POINT_GUID);
    expect(xml).toContain("3581f42a-9592-4549-bd6b-1c0fc39d067b");
    const r = cold(graph);
    const out = r.nodes.find(n=>n.kind==="math.make_vec3")!;
    expect(stockPointCoordinate(out.params)).toEqual({x:2,y:3,z:4});
    expect(r.wires.some(w=>w.to_node===out.id&&w.to_pin==="y")).toBe(true);
  });

  it("keeps a genuinely missing old reference distinct from a deleted live line",()=>{
    const g=parse(stock([i("SourceCount","1","3"),i("Source",source,"9"),one(coordinate("4,5,6"))]));
    const r=cold(cold(g));
    const [node] = pointNodes(r);
    expect(node.kind).toBe("gh.unmapped");
    expect(node.params.x).toBeUndefined();
    expect(node.params.gh_stock_point_missing?.kind).toBe("String");
    expect(exportBlueprintToGhx(r).xml).not.toContain(source);
  });
});
