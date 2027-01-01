import { describe, expect, it } from "vitest";
import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";
import { GH_ARC_GUID } from "./ghStockArc";

const id=(n:number)=>`a66806a0-67e1-4cb6-97bc-${String(n).padStart(12,"0")}`;
const itx=(name:string,value:string|number,type=10)=>`<item name="${name}" type_code="${type}">${value}</item>`;
const ch=(name:string,body:string,index?:number)=>`<chunk name="${name}"${index===undefined?"":` index="${index}"`}>${body}</chunk>`;
const tree=(leaf:string)=>ch("PersistentData",itx("Count",1,3)+ch("Branch",itx("Path","{0}")+itx("Count",1,3)+ch("Item",leaf,0),0));
const port=(dir:string,i:number,n:number,name:string,nick:string,body="")=>ch("param_"+dir,
 itx("Name",name)+itx("NickName",nick)+itx("InstanceGuid",id(n),9)+body,i);
const obj=(n:number,guid:string,name:string,ports:string)=>ch("Object",itx("GUID",guid,9)+itx("Name",name)+
 ch("Container",itx("InstanceGuid",id(n),9)+itx("Name",name)+itx("NickName",name)+ports),n);
const src=(n:number)=>itx("Source",id(n),9)+itx("SourceCount",1,3);
const plane=tree(itx("plane",["Ox","Oy","Oz","Xx","Xy","Xz","Yx","Yy","Yz"]
 .map((k,i)=>`<${k}>${[3,-4,2,0,0,1,1,0,0][i]}</${k}>`).join(""),72));
const angle=(a:number,b:number)=>tree(itx("Interval",`<A>${a}</A><B>${b}</B>`,60));
const arc=(a:string,pl=plane,guid=GH_ARC_GUID)=>obj(1,guid,"Arc",
 port("input",0,11,"Plane","P",pl)+port("input",1,12,"Radius","R",tree(itx("number",3,6)))+
 port("input",2,13,"Angle","A",a)+port("output",0,14,"Arc","A")+port("output",1,15,"Length","L"));
const domain=obj(2,"d1a28e95-cf96-4936-bf34-8bf142d731bf","Construct Domain",
 port("input",0,21,"Domain start","A",tree(itx("number",Math.PI/6,6)))+
 port("input",1,22,"Domain end","B",tree(itx("number",2*Math.PI/3,6)))+port("output",0,23,"Domain","I"));
const slider=obj(5,"57da07bd-ecab-415d-9d86-af36d7073abc","Number Slider",
 ch("Slider",itx("Interval",0,3)+itx("Digits",4,3)+itx("Min",0,6)+itx("Max",6,6)+itx("Value",Math.PI/4,6)));
const load=(body:string)=>parseGhxString(`<Archive>${ch("DefinitionObjects",body)}</Archive>`).graph;
const cold=(g:ReturnType<typeof load>)=>parseGhxString(exportBlueprintToGhx(g).xml).graph;
const arcNode=(g:ReturnType<typeof load>)=>g.nodes.find(n=>n.kind==="curve.arc_plane")!;
const expectedPlane={origin:{x:3,y:-4,z:2},x_axis:{x:0,y:0,z:1},y_axis:{x:1,y:0,z:0},normal:{x:0,y:1,z:0}};

describe("stock GH Arc exact plane and angle domain",()=>{
  it("preserves authored oblique axes, negative angles and directed endpoints through two roundtrips",()=>{
    const a=Math.PI/6,b=-Math.PI/3;
    const g=load(arc(angle(a,b)));
    expect(exportBlueprintToGhx(g).xml).toContain(GH_ARC_GUID);
    for(const model of [g,cold(g),cold(cold(g))]){
      const {params}=arcNode(model);
      expect(params.plane).toEqual({kind:"Plane",value:expectedPlane});
      expect(params.gh_arc_radians).toEqual({kind:"Interval",value:{start:a,end:b}});
      expect(params.start_deg).toEqual({kind:"Float",value:a*180/Math.PI});
      expect(params.end_deg).toEqual({kind:"Float",value:b*180/Math.PI});
    }
  });

  it("routes the live domain to two independent conversions but exports a stock Angle port",()=>{
    const g=load(domain+arc(src(23)+angle(0,Math.PI)));
    for(const graph of [g,cold(g),cold(cold(g))]){
      const n=arcNode(graph);
      expect(n.params.gh_arc_radians).toEqual({kind:"Interval",value:{start:0,end:Math.PI}});
      expect(graph.nodes.filter(n=>n.kind==="math.deconstruct_domain")).toHaveLength(1);
      expect(graph.nodes.filter(n=>n.kind==="math.mul")).toHaveLength(2);
      expect(graph.wires.filter(w=>w.to_node===n.id).map(w=>w.to_pin).sort()).toEqual(["end_deg","start_deg"]);
    }
  });

  it("casts one live radian number to 0..end without overwriting the inactive archived interval",()=>{
    const stored=angle(Math.PI/6,Math.PI/2);
    for(const graph of [load(slider+arc(src(5)+stored)),cold(load(slider+arc(src(5)+stored)))]){
      const n=arcNode(graph);
      expect(n.params.start_deg).toEqual({kind:"Float",value:0});
      expect(n.params.gh_arc_radians).toEqual({kind:"Interval",value:{start:Math.PI/6,end:Math.PI/2}});
      expect(graph.wires.filter(w=>w.to_node===n.id).map(w=>w.to_pin)).toEqual(["end_deg"]);
    }
  });

  it("does not substitute a default for a missing live plane or angle",()=>{
    for(const graph of [load(arc(angle(0,Math.PI),src(99)+plane)),load(arc(src(99)+angle(0,Math.PI)))])
      expect(graph.nodes.find(n=>n.id===id(1))?.kind).toBe("gh.unmapped");
  });

  it("does not reinterpret an unrecognized component just because it is named Arc",()=>{
    const old=load(arc(angle(0,Math.PI),plane,"aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"));
    expect(arcNode(old).params.gh_stock_arc_mode).toBeUndefined();
  });

  it("keeps the original Length socket separate instead of sending out the same curve",()=>{
    const target=obj(3,"dabc854d-f50e-408a-b001-d043c7de151d","Sphere",port("input",1,31,"Radius","R",src(15)));
    const graph=load(arc(angle(0,Math.PI))+target);
    expect(graph.wires.find(w=>w.to_pin==="radius")?.from_pin).toBe("gh_arc_length");
    expect(cold(graph).wires.find(w=>w.to_pin==="radius")?.from_pin).toBe("gh_arc_length");
  });
});

describe("opaque stock Arc archive", () => {
  const producer = obj(8, id(80), "Unknown plane", port("output",0,81,"Plane","P"));
  const radians = obj(9, id(90), "Unknown angle", port("output",0,91,"Radians","R"));
  const consumer = (node: number, pin: number, source: number) =>
    obj(node,id(node+80), "Unknown consumer", port("input",0,pin,"Input","I",src(source)));
  const graph = () => load(producer + radians + slider + arc(src(91)+angle(-1,2),src(81)+plane) +
    consumer(20,21,14) + consumer(30,31,14) + consumer(40,41,15));
  it("re-emits original component, dormant typed values and both ordered output identities", () => {
    let g=graph();
    // An unrecognized live input makes Arc an archive in TOMO, not an XY substitute.
    const original=g.nodes.find(n=>n.params.gh_stock_arc_original);
    expect(original).toBeDefined();
    if (!original) throw new Error("Missing Arc");
    expect(original.kind).toBe("gh.unmapped");
    for(let round=0;round<2;round++){
      const xml=exportBlueprintToGhx(g).xml;
      expect(xml).toContain(GH_ARC_GUID);
      expect(xml).toContain('<Oz>2</Oz>');
      expect(xml).toContain('<item name="number" type_name="gh_double" type_code="6">3</item>');
      expect(xml).toContain('<A>-1</A><B>2</B>');
      g=parseGhxString(xml).graph;
      const node=g.nodes.find(n=>n.params.gh_stock_arc_original)!;
      expect(node.kind).toBe("gh.unmapped");
      expect(g.wires.filter(w=>w.from_node===node.id).map(w=>w.from_pin))
        .toEqual(["curve","curve","gh_arc_length"]);
      expect(g.wires.filter(w=>w.to_node===node.id).map(w=>w.to_pin)).toEqual(["plane","gh_arc_angle"]);
    }
  });
  it("rewrites current links including deleted and repatched inputs, not dormant Source fields", () => {
    const g=graph();
    const original=g.nodes.find(n=>n.params.gh_stock_arc_original)!;
    expect(original.kind).toBe("gh.unmapped");
    const sliderNode=g.nodes.find(n=>n.id===id(5))!;
    g.wires=g.wires.filter(w=>w.to_node!==original.id || w.to_pin==="gh_arc_angle");
    g.wires.push({id:"rerouted",from_node:sliderNode.id,from_pin:"value",to_node:original.id,to_pin:"radius"});
    for(const reloaded of [cold(g),cold(cold(g))]){
      const node=reloaded.nodes.find(n=>n.params.gh_stock_arc_original)!;
      expect(node.kind).toBe("gh.unmapped");
      expect(reloaded.wires.filter(w=>w.to_node===node.id).map(w=>w.to_pin)).toEqual(["radius","gh_arc_angle"]);
    }
  });
  it("keeps genuinely missing authored input dormant until the user repairs it", () => {
    const g=load(slider+arc(src(999)+angle(-1,2)));
    const first=cold(cold(g));
    const opaque=first.nodes.find(n=>n.params.gh_stock_arc_original)!;
    expect(opaque.kind).toBe("gh.unmapped");
    expect(opaque.params.gh_stock_arc_missing_inputs).toEqual({kind:"String",value:"gh_arc_angle"});
    expect(first.wires.filter(w=>w.to_node===opaque.id)).toEqual([]);
    const input=first.nodes.find(n=>n.kind==="input.float_slider")!;
    first.wires.push({id:"explicit-repair",from_node:input.id,from_pin:"value",to_node:opaque.id,to_pin:"gh_arc_angle"});
    const repaired=cold(cold(first));
    const mapped=arcNode(repaired);
    expect(mapped.params.gh_stock_arc_missing_inputs).toBeUndefined();
    expect(repaired.wires.filter(w=>w.to_node===mapped.id).map(w=>w.to_pin)).toEqual(["end_deg"]);
    expect(mapped.params.start_deg).toEqual({kind:"Float",value:0});
  });
  it("can execute legal authored values again after the user deletes the opaque upstream links", () => {
    const g=cold(graph());
    const opaque=g.nodes.find(n=>n.params.gh_stock_arc_original)!;
    expect(opaque.kind).toBe("gh.unmapped");
    g.wires=g.wires.filter(w=>w.to_node!==opaque.id);
    const repaired=cold(cold(g));
    const mapped=arcNode(repaired);
    expect(mapped.params.plane).toEqual({kind:"Plane",value:expectedPlane});
    expect(mapped.params.radius).toEqual({kind:"Float",value:3});
    expect(mapped.params.gh_arc_radians).toEqual({kind:"Interval",value:{start:-1,end:2}});
  });

});
