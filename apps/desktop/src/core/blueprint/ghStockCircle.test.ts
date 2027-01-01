import { describe, expect, it } from "vitest";
import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";
import { GH_CIRCLE_PLANE_GUID } from "./ghStockCircle";

const id=(n:number)=>`be427d67-ce0b-4144-8734-${String(n).padStart(12,"0")}`;
const item=(key:string,text:string|number,type=10)=>`<item name="${key}" type_code="${type}">${text}</item>`;
const ch=(name:string,body:string,index?:number)=>
  `<chunk name="${name}"${index===undefined?"":` index="${index}"`}>${body}</chunk>`;
const pin=(dir:string,i:number,n:number,name:string,nick:string,s="")=>
  ch("param_"+dir,item("InstanceGuid",id(n),9)+item("Name",name)+item("NickName",nick)+s,i);
const source=(n:number)=>item("Source",id(n),9)+item("SourceCount",1,3);
const stored=(value:string)=>ch("PersistentData",item("Count",1,3)+ch("Branch",item("Path","{0}")+item("Count",1,3)+ch("Item",value,0),0));
const plane=stored(item("plane",["Ox","Oy","Oz","Xx","Xy","Xz","Yx","Yy","Yz"].map((x,i)=>
  `<${x}>${[3,-4,2,0,0,1,1,0,0][i]}</${x}>`).join(""),72));
const obj=(n:number,guid:string,name:string,contents:string)=>ch("Object",item("GUID",guid,9)+item("Name",name)+
  ch("Container",item("InstanceGuid",id(n),9)+item("Name",name)+item("NickName",name)+contents));
const circle=(p=plane,r=stored(item("number",3,6)))=>obj(1,GH_CIRCLE_PLANE_GUID,"Circle",
  pin("input",0,11,"Plane","P",p)+pin("input",1,12,"Radius","R",r)+pin("output",0,13,"Circle","C"));
const slider=(n:number)=>obj(n,"57da07bd-ecab-415d-9d86-af36d7073abc","Number Slider",
  ch("Slider",item("Interval",0,3)+item("Digits",4,3)+item("Min",1,6)+item("Max",6,6)+item("Value",4,6)));
const load=(s:string)=>parseGhxString(`<Archive>${ch("DefinitionObjects",s)}</Archive>`).graph;
const cold=(g:ReturnType<typeof load>)=>parseGhxString(exportBlueprintToGhx(g).xml).graph;
const expected={origin:{x:3,y:-4,z:2},x_axis:{x:0,y:0,z:1},y_axis:{x:1,y:0,z:0},normal:{x:0,y:1,z:0}};

describe("stock Grasshopper Circle P/R",()=>{
  it("preserves source origin and both axes, radius and stock identity through two GHX roundtrips",()=>{
    const g=load(circle());
    const xml=exportBlueprintToGhx(g).xml;
    expect(xml).toContain(GH_CIRCLE_PLANE_GUID);
    expect(xml).toContain('<item name="plane" type_name="gh_plane" type_code="72">');
    for (const graph of [g,cold(g),cold(cold(g))]){
      const q=graph.nodes.find(n=>n.kind==="curve.circle_plane")!;
      expect(q.params.plane).toEqual({kind:"Plane",value:expected});
      expect(q.params.radius).toEqual({kind:"Float",value:3});
    }
  });

  it("keeps live Radius and the original inactive literal separate",()=>{
    const g=load(slider(2)+circle(plane,source(2)+stored(item("number",3,6))));
    for(const graph of [g,cold(cold(g))]){
      const circ=graph.nodes.find(n=>n.kind==="curve.circle_plane")!;
      const slider=graph.nodes.find(n=>n.kind==="input.float_slider")!;
      expect(circ.params.radius).toEqual({kind:"Float",value:3});
      expect(graph.wires).toContainEqual(expect.objectContaining({from_node:slider.id,to_node:circ.id,to_pin:"radius"}));
    }
  });

  it("does not evaluate the inactive XY/stored plane when a live plane source is missing",()=>{
    const g=load(circle(source(99)+plane));
    expect(g.nodes.find(n=>n.id===id(1))?.kind).toBe("gh.unmapped");
    expect(g.nodes.find(n=>n.id===id(1))?.params.gh_stock_circle_original?.kind).toBe("String");
  });

  it("leaves ordinary authored native XY circles on their existing CNR export path",()=>{
    const g=load(circle());
    const q=g.nodes.find(n=>n.kind==="curve.circle_plane")!;
    q.kind="curve.circle";
    q.params.center={kind:"Vec3",value:{x:2,y:3,z:0}};
    const xml=exportBlueprintToGhx(g).xml;
    expect(xml).toContain("d114323a-e6ee-4164-946b-e4ca0ce15efa");
    expect(xml).not.toContain(GH_CIRCLE_PLANE_GUID);
    expect(cold(g).nodes.find(n=>n.kind==="curve.circle")?.params.center)
      .toEqual({kind:"Vec3",value:{x:2,y:3,z:0}});
  });
});
