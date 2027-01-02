import { describe, expect, it } from "vitest";
import { buildCatalog } from "./catalog";
import { blueprintNodeHelp, blueprintPinHelp, blueprintPinLabel } from "./blueprintComponentHelp";
import { readableTitleForKind, getReadableNodeTitle } from "./blueprintReadability";
import { supportedBlueprintVisualPorts } from "./blueprintVisualPorts";
import { pinsCompatibleForWire } from "../../components/BlueprintCanvas";

describe("localized Blueprint component usage", () => {
  const catalog = buildCatalog();
  const spec = (kind: string) => catalog.find(node => node.kind === kind)!;

  it("labels and explains every shipped component in Chinese without dropping its English name", () => {
    for (const node of catalog) {
      const chinese = blueprintNodeHelp(node, "zh-CN");
      const english = blueprintNodeHelp(node, "en");
      expect(readableTitleForKind(node.kind, "zh-CN", node), node.kind).toMatch(/\p{Script=Han}/u);
      expect(chinese.title, node.kind).toContain(english.title);
      expect(chinese.rows.find(row => row.label === "定义")?.value, node.kind).toMatch(/\p{Script=Han}/u);
      expect(chinese.steps.length, node.kind).toBeGreaterThan(0);
      expect(chinese.steps.every(step => /\p{Script=Han}/u.test(step)), node.kind).toBe(true);
    }
  });

  it("localizes all actual input and output labels, retaining standard symbolic notation", () => {
    const symbols = /^(?:[ABCDXYZUV]|[CVGPT][0-9]+|R|G|β)$/;
    const missing: string[] = [];
    for (const node of catalog) for (const pin of [...node.inputs, ...node.outputs]) {
      const label = blueprintPinLabel(pin, "zh-CN", node.kind);
      if (!/\p{Script=Han}/u.test(label) && !symbols.test(label)) missing.push(`${node.kind}:${pin.id} → ${label}`);
    }
    expect(missing).toEqual([]);
  });

  it("carries native topology references only over matching typed connections", () => {
    const source = spec("brep.deconstruct_topology");
    const edit = spec("solid.fillet_edges_exact");
    expect(source.outputs.map(pin => pin.pin_type)).toEqual(["EdgeRefs","FaceRefs","VertexRefs"]);
    const nativeBrep={pinId:"brep",pinType:"Brep" as const,nodeKind:"nurbs.cylinder"};
    for(const kind of ["brep.deconstruct_topology","solid.fillet_edges_exact","solid.chamfer_edges_exact","solid.shell_openings_exact"]){
      expect(pinsCompatibleForWire(nativeBrep,{pinId:"geometry",pinType:"Geometry",nodeKind:kind})).toBe(true);
    }
    expect(pinsCompatibleForWire(nativeBrep,{pinId:"geometry",pinType:"Geometry",nodeKind:"transform.move"})).toBe(true);
    expect(pinsCompatibleForWire({...nativeBrep,nodeKind:"unverified.raw.brep"},{pinId:"geometry",pinType:"Geometry",nodeKind:"transform.move"})).toBe(false);
    const edge = {pinId:"edges",pinType:"EdgeRefs" as const,nodeKind:source.kind};
    expect(pinsCompatibleForWire(edge,{pinId:"edges",pinType:edit.inputs[1].pin_type,nodeKind:edit.kind})).toBe(true);
    for(const type of ["FaceRefs","Geometry","FloatList"] as const) {
      expect(pinsCompatibleForWire(edge,{pinId:"faces",pinType:type})).toBe(false);
    }
    expect(blueprintPinHelp(edit.inputs[2],"zh-CN",false,edit.kind).rows)
      .toContainEqual({label:"单位",value:"米（m）"});
  });

  it("only permits native curve lineage at the six certified geometry sockets", ()=>{
    const source={pinId:"curve",pinType:"Curve" as const,nodeKind:"curve.rectangle"};
    const profile={pinId:"curve",pinType:"Curve" as const,nodeKind:"solid.extrude"};
    for(const kind of ["transform.move","transform.rotate_axis","transform.rotate_z","transform.scale","transform.scale_xyz","transform.mirror"]){
      const geo={nodeKind:kind,pinType:"Geometry" as const,pinId:"geometry"};
      expect(pinsCompatibleForWire(source,geo),kind).toBe(true);
      expect(pinsCompatibleForWire(geo,profile),kind).toBe(true);
      expect(pinsCompatibleForWire({...source,pinType:"CurveList"},geo),kind).toBe(false);
      expect(pinsCompatibleForWire(source,{...geo,pinId:"center"}),kind).toBe(false);
    }
    for(const kind of ["solid.box","transform.twist","transform.merge"]){
      const geo={nodeKind:kind,pinType:"Geometry" as const,pinId:"geometry"};
      expect(pinsCompatibleForWire(source,geo),kind).toBe(false);
    }
    expect(blueprintNodeHelp(spec("solid.extrude"),"zh-CN").steps.join(" ")).toContain("开放曲线");
    expect(blueprintNodeHelp(spec("list.array_2d"),"en").steps.join(" ")).toContain("same ordered native bodies");
  });

  it("exposes editable native particle grids and aligned hinge indices with honest previews", () => {
    const grid=spec("physics.grid_mesh"), topology=spec("physics.mesh_topology"), hinge=spec("physics.hinge");
    const connect=(a:typeof grid,b:typeof grid,from:string,to:string)=>{
      const out=a.outputs.find(p=>p.id===from)!, input=b.inputs.find(p=>p.id===to)!;
      expect(pinsCompatibleForWire({pinId:out.id,pinType:out.pin_type,nodeKind:a.kind},
        {pinId:input.id,pinType:input.pin_type,nodeKind:b.kind})).toBe(true);
    };
    connect(grid,topology,"points","points");
    connect(grid,topology,"faces","faces");
    connect(topology,spec("physics.load"),"particle_indices","indices");
    for(const pin of ["a","b","c","d"]) connect(topology,hinge,"hinge_"+pin,pin);
    expect(supportedBlueprintVisualPorts(grid.kind)).toEqual(["points"]);
    expect(supportedBlueprintVisualPorts("physics.mesh_display")).toEqual(["display"]);
    expect(grid.inputs.slice(-2).map(p=>[p.pin_type,p.default_value])).toEqual([
      ["Int",{kind:"Int",value:9}],["Int",{kind:"Int",value:9}],
    ]);
    expect(blueprintPinLabel(grid.inputs[4],"zh-CN",grid.kind)).toBe("U 向粒子数");
    expect(topology.outputs.find(p=>p.id==="skipped_hinges")?.pin_type).toBe("Int");
    expect(blueprintNodeHelp(topology,"zh-CN").steps.join(" ")).toContain("歧义内边");
    expect(blueprintNodeHelp(spec("solid.tensile_membrane"),"zh-CN").steps.join(" ")).toContain("精确蓝图不可预览");
    expect(blueprintNodeHelp(spec("solid.tensile_membrane"),"en").steps.join(" ")).toContain("Grid Mesh Particles");
  });

  it("tells the user how to connect a line and preserves imported or user labels", () => {
    const line = spec("curve.line");
    expect(blueprintNodeHelp(line, "zh-CN")).toMatchObject({
      title: "两点线 | Line (2-Point)",
      rows: expect.arrayContaining([{ label: "输入", value: "起点 · 三维点或向量 / 终点 · 三维点或向量" }]),
      steps: ["连接起点与终点。", "将曲线输出接到下游。"],
    });
    expect(getReadableNodeTitle({ kind: "curve.line", label: "Grid A–F" }, line, "zh-CN")).toBe("Grid A–F");
    expect(blueprintPinLabel(line.inputs[0], "en")).toBe(line.inputs[0].name);
  });

  it("describes real port type, direction, connection and numeric default", () => {
    const width = spec("solid.box").inputs.find(pin => pin.id === "width")!;
    expect(blueprintPinHelp(width, "zh-CN", true, "solid.box")).toMatchObject({
      title: "宽度 · 输入",
      rows: [{ label: "类型", value: "数值" }, { label: "单位", value: "米（m）" },
        { label: "连接", value: "已连接" }, { label: "预设值", value: "2" }],
    });
    expect(blueprintPinHelp(spec("curve.line").outputs[0], "en", false).title).toMatch(/Curve.*Output/);
  });

  it("allows only the declared Visual Display ports to receive a single point or vector", () => {
    const display = spec("vector.display");
    expect(display.outputs).toHaveLength(0);
    for (const input of display.inputs) {
      expect(pinsCompatibleForWire({ pinType: "Vec3", pinId: "vec" },
        { nodeKind: "vector.display", pinId: input.id, pinType: input.pin_type })).toBe(true);
    }
    expect(pinsCompatibleForWire({ pinType: "Vec3", pinId: "vec" },
      { nodeKind: "physics.solve", pinId: "points", pinType: "Vec3List" })).toBe(false);
    expect(blueprintNodeHelp(display, "zh-CN").steps).toContain("箭头不可选取或烘焙。");
  });

  it("exposes signed solid and axis-array parameters exactly as used by the native commands", () => {
    const offset = spec("solid.offset");
    expect(blueprintPinHelp(offset.inputs[1], "zh-CN", false, offset.kind).rows).toContainEqual({
      label: "单位", value: "米（m）",
    });
    expect(spec("transform.polar_array").inputs.slice(-1)[0]?.default_value).toEqual({
      kind: "Vec3", value: { x: 0, y: 0, z: 1 },
    });
    expect(spec("transform.rectangular_array").inputs.map(pin => pin.id)).toEqual([
      "geometry", "count_x", "count_y", "count_z", "step_x", "step_y", "step_z",
    ]);
  });

  it("keeps dedicated physics wires compatible with one another but not with untyped geometry", () => {
    const anchor = spec("physics.anchor");
    const solver = spec("physics.solve");
    const source = { pinType: anchor.outputs[0].pin_type, pinId: "goals", nodeKind: anchor.kind };
    const target = { pinType: solver.inputs[1].pin_type, pinId: "goals", nodeKind: solver.kind };
    expect(pinsCompatibleForWire(source, target)).toBe(true);
    expect(pinsCompatibleForWire(source, { pinType: "Geometry", pinId: "geometry" })).toBe(false);
    expect(blueprintNodeHelp(solver, "zh-CN").steps).toContain("检查求解状态与残差。");
  });
});

it("describes indexed physics mesh, pressure and membrane usage without claiming native B-Rep", () => {
  const catalog = buildCatalog();
  const get = (kind: string) => catalog.find(n => n.kind === kind)!;
  for (const kind of ["physics.mesh_topology", "physics.mesh_display", "physics.area_tension", "physics.pressure"]) {
    const spec = get(kind);
    expect(blueprintNodeHelp(spec, "zh-CN").steps.length).toBeGreaterThanOrEqual(3);
    expect(blueprintNodeHelp(spec, "en").steps.length).toBeGreaterThanOrEqual(3);
    expect(blueprintPinLabel(spec.inputs.find(p => p.id === "faces")!, "zh-CN", kind)).toContain("零基");
  }
  const mesh=get("physics.mesh_topology");
  expect(blueprintPinHelp(mesh.inputs.find(p => p.id === "weld_tolerance")!, "zh-CN", false, mesh.kind).rows).toContainEqual({label:"单位",value:"米（m）"});
  expect(mesh.inputs.find(p=>p.id==="weld_tolerance")?.default_value).toEqual({kind:"Float",value:0});
  expect(get("physics.mesh_display").outputs).toEqual([]);
  expect(blueprintNodeHelp(get("physics.mesh_display"),"en").steps.join(" ")).toContain("cannot be baked");
  expect(blueprintNodeHelp(get("physics.pressure"),"zh-CN").steps.join(" ")).toContain("不作为结构验算");
});

it("routes native curve collections and edits through actual declared pins, with precise bilingual usage", () => {
  const specs = new Map(buildCatalog().map(node=>[node.kind,node]));
  const pin=(kind:string,id:string,direction:"Input"|"Output")=>{
    const spec=specs.get(kind)!;
    const found=(direction==="Input"?spec.inputs:spec.outputs).find(p=>p.id===id)!;
    return {nodeKind:kind,pinId:found.id,pinType:found.pin_type};
  };
  for(const kind of ["list.collect_curves","list.collect_curves_dynamic"]){
    const collection=pin(kind,"curves","Output"), moved=pin("transform.move","geometry","Output");
    for(const input of ["list_a","list_b","c0"]) expect(pinsCompatibleForWire(moved,pin(kind,input,"Input"))).toBe(true);
    expect(pinsCompatibleForWire(collection,pin("nurbs.loft","curves","Input"))).toBe(true);
    expect(pinsCompatibleForWire(collection,pin("transform.scale_xyz","geometry","Input"))).toBe(true);
    expect(pinsCompatibleForWire(collection,pin("curve.join_native","curves","Input"))).toBe(true);
    expect(pinsCompatibleForWire(pin("solid.box","geometry","Output"),pin(kind,"list_a","Input"))).toBe(false);
  }
  const moved=pin("transform.move","geometry","Output");
  expect(pinsCompatibleForWire(moved,pin("nurbs.loft","curves","Input"))).toBe(true);
  expect(pinsCompatibleForWire(moved,pin("nurbs.sweep2","profiles","Input"))).toBe(true);
  expect(pinsCompatibleForWire(moved,pin("curve.join_native","curves","Input"))).toBe(true);
  expect(pinsCompatibleForWire(moved,pin("curve.offset_native","curve","Input"))).toBe(true);
  const join=specs.get("curve.join_native")!,offset=specs.get("curve.offset_native")!;
  expect(blueprintNodeHelp(join,"zh-CN").steps.join(" ")).toContain("不自动吸合");
  expect(blueprintNodeHelp(offset,"zh-CN").steps.join(" ")).toContain("左侧");
  for(const [spec,id] of [[join,"tolerance"],[offset,"distance"]] as const){
    expect(blueprintPinHelp(spec.inputs.find(p=>p.id===id)!,"zh-CN",false,spec.kind).rows).toContainEqual({label:"单位",value:"米（m）"});
  }
});


it("explains the direct native planar split to facade and signed Sweep2 thickness in both languages",()=>{
  const catalog=buildCatalog();
  const facade=catalog.find(node=>node.kind==="panel.diagrid_brep")!;
  const sweep=catalog.find(node=>node.kind==="nurbs.sweep2")!;
  expect(blueprintNodeHelp(facade,"en").steps.join(" ")).toContain("Front or Back");
  expect(blueprintNodeHelp(facade,"zh-CN").steps.join(" ")).toContain("前侧或后侧");
  const thickness=sweep.inputs.find(pin=>pin.id==="thickness")!;
  expect(blueprintPinHelp(thickness,"zh-CN",false,sweep.kind).rows).toContainEqual({label:"单位",value:"米（m）"});
  for(const language of ["en","zh-CN"] as const) expect(blueprintNodeHelp(sweep,language).steps.join(" ")).toContain("350mm");
});
