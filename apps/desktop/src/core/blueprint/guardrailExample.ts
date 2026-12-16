import { EMPTY_GRAPH } from "../../app/constants";
import type { BlueprintGraph,NodeSpec } from "../../types/blueprint";

// Original synthetic geometry, in metres. No scene geometry is baked and no
// outside source or private project is required to run the example.
const EXAMPLE:BlueprintGraph={
  version:"1.0",
  name:"Parametric Guardrail",
  description:"Editable concept guardrail: vary the path, posts and top rail. Not a code compliance check.",
  nodes:[
    {"id":"height","kind":"input.float_slider","params":{"value":{"kind":"Float","value":1.1},"min":{"kind":"Float","value":0.6},"max":{"kind":"Float","value":2}},"position":[0,40],"label":"栏杆总高 / Guard height"},
    {"id":"count","kind":"input.int_slider","params":{"value":{"kind":"Int","value":7},"min":{"kind":"Int","value":2},"max":{"kind":"Int","value":48}},"position":[0,170],"label":"立柱数 / Post count"},
    {"id":"post_r","kind":"input.float_slider","params":{"value":{"kind":"Float","value":0.025},"min":{"kind":"Float","value":0.012},"max":{"kind":"Float","value":0.08}},"position":[0,300],"label":"立柱半径 / Post radius"},
    {"id":"rail_r","kind":"input.float_slider","params":{"value":{"kind":"Float","value":0.035},"min":{"kind":"Float","value":0.02},"max":{"kind":"Float","value":0.08}},"position":[0,430],"label":"扶手半径 / Rail radius"},
    {"id":"path_r","kind":"input.float_slider","params":{"value":{"kind":"Float","value":3.5},"min":{"kind":"Float","value":1},"max":{"kind":"Float","value":15}},"position":[0,560],"label":"弧线半径 / Arc radius"},
    {"id":"ground","kind":"input.float_slider","params":{"value":{"kind":"Float","value":0},"min":{"kind":"Float","value":-10},"max":{"kind":"Float","value":50}},"position":[0,690],"label":"基底标高 / Base elevation"},
    {"id":"ev","kind":"event.on_build","params":{},"position":[270,-110],"label":"更新蓝图 / Build"},
    {"id":"seq","kind":"flow.sequence","params":{},"position":[545,-110],"label":null},
    {"id":"origin","kind":"math.make_vec3","params":{},"position":[280,655],"label":"基底原点 / Base origin"},
    {"id":"subtract","kind":"math.sub","params":{},"position":[280,70],"label":"扶手轴线 / Rail centre height"},
    {"id":"arc","kind":"curve.arc","params":{"start_deg":{"kind":"Float","value":-55},"end_deg":{"kind":"Float","value":55},"segments":{"kind":"Int","value":64}},"position":[560,555],"label":"栏杆路径 / Guardrail path"},
    {"id":"post","kind":"solid.cylinder","params":{"segments":{"kind":"Int","value":24},"base":{"kind":"Vec3","value":{"x":0,"y":0,"z":0}}},"position":[560,125],"label":"立柱 / Post"},
    {"id":"offset","kind":"math.make_vec3","params":{},"position":[560,330],"label":"抬升量 / Rail lift"},
    {"id":"divide","kind":"list.curve_divide","params":{},"position":[850,555],"label":"等弧长分点 / Divide path"},
    {"id":"pipe","kind":"solid.pipe","params":{"segments":{"kind":"Int","value":24}},"position":[850,335],"label":"扫出扶手 / Sweep rail"},
    {"id":"move","kind":"transform.move","params":{},"position":[1140,335],"label":"抬升扶手 / Raise rail"},
    {"id":"columns","kind":"list.copy_to_points","params":{},"position":[1140,150],"label":"排布立柱 / Place posts"},
    {"id":"post_view","kind":"output.viewport","params":{"name":{"kind":"String","value":"Guardrail Posts"},"layer":{"kind":"String","value":"Guardrail_Posts"},"r":{"kind":"Int","value":125},"g":{"kind":"Int","value":143},"b":{"kind":"Int","value":166}},"position":[1440,115],"label":"立柱 / Posts"},
    {"id":"rail_view","kind":"output.viewport","params":{"name":{"kind":"String","value":"Guardrail Top Rail"},"layer":{"kind":"String","value":"Guardrail_Rail"},"r":{"kind":"Int","value":201},"g":{"kind":"Int","value":164},"b":{"kind":"Int","value":111}},"position":[1440,345],"label":"扶手 / Top rail"},
  ],
  wires:[
    {"id":"w1","from_node":"ev","from_pin":"exec","to_node":"seq","to_pin":"exec"},
    {"id":"w2","from_node":"seq","from_pin":"then_0","to_node":"post_view","to_pin":"exec"},
    {"id":"w3","from_node":"seq","from_pin":"then_1","to_node":"rail_view","to_pin":"exec"},
    {"id":"w4","from_node":"height","from_pin":"value","to_node":"subtract","to_pin":"a"},
    {"id":"w5","from_node":"rail_r","from_pin":"value","to_node":"subtract","to_pin":"b"},
    {"id":"w6","from_node":"subtract","from_pin":"result","to_node":"post","to_pin":"height"},
    {"id":"w7","from_node":"subtract","from_pin":"result","to_node":"offset","to_pin":"z"},
    {"id":"w8","from_node":"count","from_pin":"value","to_node":"divide","to_pin":"count"},
    {"id":"w9","from_node":"post_r","from_pin":"value","to_node":"post","to_pin":"radius"},
    {"id":"w10","from_node":"path_r","from_pin":"value","to_node":"arc","to_pin":"radius"},
    {"id":"w11","from_node":"ground","from_pin":"value","to_node":"origin","to_pin":"z"},
    {"id":"w12","from_node":"origin","from_pin":"vec","to_node":"arc","to_pin":"center"},
    {"id":"w13","from_node":"arc","from_pin":"curve","to_node":"divide","to_pin":"curve"},
    {"id":"w14","from_node":"arc","from_pin":"curve","to_node":"pipe","to_pin":"curve"},
    {"id":"w15","from_node":"rail_r","from_pin":"value","to_node":"pipe","to_pin":"radius"},
    {"id":"w16","from_node":"pipe","from_pin":"geometry","to_node":"move","to_pin":"geometry"},
    {"id":"w17","from_node":"offset","from_pin":"vec","to_node":"move","to_pin":"offset"},
    {"id":"w18","from_node":"post","from_pin":"geometry","to_node":"columns","to_pin":"geometry"},
    {"id":"w19","from_node":"divide","from_pin":"points","to_node":"columns","to_pin":"points"},
    {"id":"w20","from_node":"columns","from_pin":"geometry","to_node":"post_view","to_pin":"geometry"},
    {"id":"w21","from_node":"move","from_pin":"geometry","to_node":"rail_view","to_pin":"geometry"},
  ],
};

function compatible(catalog:readonly NodeSpec[]) {
  const specs=new Map(catalog.map(s=>[s.kind,s]));
  const graphSpecs=new Map(EXAMPLE.nodes.map(n=>[n.id,specs.get(n.kind)]));
  if([...graphSpecs.values()].some(s=>!s)) return false;
  for (const n of EXAMPLE.nodes){
    const spec=graphSpecs.get(n.id)!;
    if(n.kind==="input.float_slider" || n.kind==="input.int_slider"){
      const expected=n.kind==="input.float_slider" ? "Float" : "Int";
      if(!spec.outputs.some(p=>p.id==="value" && p.pin_type===expected)) return false;
    } else if(Object.entries(n.params).some(([key,v])=>
      !spec.inputs.some(p=>p.id===key && p.pin_type===v.kind))) return false;
  }
  return EXAMPLE.wires.every(w=>{
    const out=graphSpecs.get(w.from_node)!.outputs.find(p=>p.id===w.from_pin);
    const input=graphSpecs.get(w.to_node)!.inputs.find(p=>p.id===w.to_pin);
    return !!out && !!input && out.pin_type===input.pin_type;
  });
}

/** Check against the live evaluator's catalog and protect existing graphs both
 * when rendering the button and when it is clicked. Return a new editable
 * graph, not a cached object shared between documents. */
export function canInsertGuardrailExample(graph:BlueprintGraph,catalog:readonly NodeSpec[]) {
  const seed=EMPTY_GRAPH.nodes[0]!,current=graph.nodes[0];
  const untouched=graph.nodes.length===1 && graph.name===EMPTY_GRAPH.name &&
    graph.version===EMPTY_GRAPH.version && graph.description===EMPTY_GRAPH.description &&
    current?.id===seed.id && current.kind===seed.kind && current.label===seed.label &&
    current.position[0]===seed.position[0] && current.position[1]===seed.position[1] &&
    current.preview===undefined && Object.keys(current.params).length===0;
  return graph.wires.length===0 && (graph.nodes.length===0 || untouched) && compatible(catalog);
}
export function createGuardrailExample(graph:BlueprintGraph,catalog:readonly NodeSpec[]):BlueprintGraph|null {
  return canInsertGuardrailExample(graph,catalog) ? structuredClone(EXAMPLE) : null;
}
