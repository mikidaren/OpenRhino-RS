import { describe, expect, it, vi } from "vitest";
import { createExactSetPtToolV2, createSetPtMemoryV2, isSetPtCommandV2 } from "./exactSetPtToolV2";
import { isM2EditV2 } from "./m2NamesV2";
import { needsExactSceneGuardV2 } from "./exactSceneCommandGuardV2";
import type { M2Ghost, M2SetPtPeekV2, M2ToolPorts } from "./m2ToolPortsV2";
import type { KernelDisplayPlacementV2 } from "./kernelReadProjectionV2";
import type { EditHit } from "./orderedExactEditV2";
import { m2PreviewIds, m2PreviewPlan, m2PreviewRows } from "./m2PreviewV2";
import type { PreviewFrameV2 } from "./splitResultPreviewV2";

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const makeTool = (ports: M2ToolPorts) => createExactSetPtToolV2(ports,createSetPtMemoryV2());
const lease = { documentId: "doc-1", revision: 1 };
const chart: KernelDisplayPlacementV2 = {
  origin: { x: 1, y: 2, z: 3 },
  x_axis: { x: 0, y: 1, z: 0 },
  y_axis: { x: -1, y: 0, z: 0 },
  normal: { x: 0, y: 0, z: 1 },
};
const hit = (id: string, kind: EditHit["kind"] = "body", owns = true): EditHit =>
  ({ id, kind, owns: () => owns }) as EditHit;

function makePorts(preselected: EditHit[] = []) {
  let session: ReturnType<M2ToolPorts["session"]> = null;
  const ghost = { lease, bodies: [], curves: [], points: [] };
  const peek = vi.fn<M2ToolPorts["peek"]>(async () => ghost);
  const paint = vi.fn();
  const execute = vi.fn<M2ToolPorts["execute"]>(async () => ({ kind: "published" }));
  const report = vi.fn();
  const clear = vi.fn();
  const ports: M2ToolPorts = {
    current: () => lease,
    selected: () => preselected,
    clear,
    mint: () => "setpt-1",
    session: () => session,
    setSession: (s) => { session = s; },
    peek,
    paint,
    execute,
    report,
  };
  return { ports, peek, paint, execute, report, clear, ghost, getSession: () => session };
}

describe("exactSetPtToolV2", () => {
  it("registers SetPt in M2 names and exact scene guard", () => {
    expect(isSetPtCommandV2("SetPt")).toBe(true);
    expect(isSetPtCommandV2("Move")).toBe(false);
    expect(isM2EditV2("SetPt", "")).toBe(true);
    expect(needsExactSceneGuardV2("SetPt")).toBe(true);
  });

  it("world set_pt default axes [false,false,true] with coordinates in m and mm", async () => {
    const f = makePorts([hit("b1")]);
    const tool = makeTool(f.ports);
    expect(tool.start("SetPt", "", "m", chart)).toBe(true);
    expect(tool.text("1,2,3")).toBe(true);
    await tick();
    const cmd = {
      type: "transform_batch",
      targets: [{ kind: "entity", id: "b1" }],
      transform: { kind: "set_pt", axes: [false, false, true], world_point: { x: 1, y: 2, z: 3 } },
    };
    expect(f.peek).toHaveBeenCalledWith(lease, cmd);
    expect(f.paint).toHaveBeenCalledWith(f.ghost);
    expect(f.execute).not.toHaveBeenCalled();
    expect(f.getSession()?.options).toMatchObject({ SetX: "No", SetY: "No", SetZ: "Yes", AlignToWorld: "Yes" });
    expect(f.getSession()?.canFinishWithEnter).toBe(true);
    await tool.finish();
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(lease, cmd);
    expect(f.clear).toHaveBeenCalledTimes(1);
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
    expect(tool.active()).toBe(false);

    const mm = makePorts([hit("b1")]);
    const toolMm = makeTool(mm.ports);
    toolMm.start("SetPt", "1000,2000,1500mm", "mm", chart);
    await tick();
    expect(mm.peek).toHaveBeenCalledWith(lease, {
      type: "transform_batch",
      targets: [{ kind: "entity", id: "b1" }],
      transform: { kind: "set_pt", axes: [false, false, true], world_point: { x: 1, y: 2, z: 1.5 } },
    });
    toolMm.cancel(false);
  });

  it("bare coordinate assigns to the single active axis or Z by default", async () => {
    const f = makePorts([hit("c1", "curve")]);
    const tool = makeTool(f.ports);
    tool.start("SetPt", "", "mm", chart);
    expect(tool.text("3000")).toBe(true);
    await tick();
    expect(f.peek).toHaveBeenLastCalledWith(lease, {
      type: "transform_batch",
      targets: [{ kind: "entity", id: "c1" }],
      transform: { kind: "set_pt", axes: [false, false, true], world_point: { x: 0, y: 0, z: 3 } },
    });
    expect(tool.text("SetZ=No SetX=Yes")).toBe(true);
    expect(tool.text("250mm")).toBe(true);
    await tick();
    expect(f.peek).toHaveBeenLastCalledWith(lease, {
      type: "transform_batch",
      targets: [{ kind: "entity", id: "c1" }],
      transform: { kind: "set_pt", axes: [true, false, false], world_point: { x: 0.25, y: 0, z: 3 } },
    });
    tool.cancel(false);
  });

  it.each([true, false])("SetPt previews distinct local lengths on a rotated CPlane (preselection=%s)", async (preselected) => {
    const rail = hit("curve", "curve");
    const f = makePorts(preselected ? [rail] : []);
    const tool = makeTool(f.ports);
    tool.start("SetPt", "AlignToCPlane SetX=Yes SetZ=No", "mm", chart);
    if (!preselected) {
      expect(tool.pick(rail)).toBe(true);
      await tool.finish();
      expect(f.execute).not.toHaveBeenCalled();
    }
    for (const [text, y] of [["600", 2.6], ["1200mm", 3.2]] as const) {
      expect(tool.text(text)).toBe(true);
      await tick();
      expect(f.peek).toHaveBeenLastCalledWith(lease, {
        type: "transform_batch",
        targets: [{ kind: "entity", id: "curve" }],
        transform: { kind: "set_pt_in_frame", axes: [true, false, false], world_point: { x: 1, y, z: 3 }, frame: chart },
      });
      expect(f.execute).not.toHaveBeenCalled();
    }
    await tool.finish();
    expect(f.execute.mock.calls).toEqual([f.peek.mock.lastCall]);
  });

  it("changes only the chosen local component on an oblique CPlane and keeps the multi-axis priority", async () => {
    const oblique: KernelDisplayPlacementV2 = {
      origin: chart.origin,
      x_axis: {x: .6, y: .8, z: 0},
      y_axis: {x: -.8, y: .6, z: 0},
      normal: chart.normal,
    };
    const f = makePorts([hit("curve", "curve")]);
    const tool = makeTool(f.ports);
    // Explicit triples remain world points; (2, 3.2, 10) is local (1.56, -.08, 7).
    tool.start("SetPt", "AlignToCPlane SetX=Yes SetY=Yes 2,3.2,10", "m", oblique);
    await tick();
    const target = () => (f.peek.mock.lastCall![1].transform as {world_point:{x:number;y:number;z:number}}).world_point;
    expect(target()).toEqual({x:2,y:3.2,z:10});
    expect(tool.text("500mm")).toBe(true); // Z wins while selected.
    await tick();
    expect(target()).toEqual({x:2,y:3.2,z:3.5});
    expect(tool.text("SetZ=No 600mm")).toBe(true); // X wins when only X and Y are selected.
    await tick();
    const p = target();
    expect(.6 * (p.x - 1) + .8 * (p.y - 2)).toBeCloseTo(.6, 14);
    expect(-.8 * (p.x - 1) + .6 * (p.y - 2)).toBeCloseTo(-.08, 14);
    expect(p.z).toBe(3.5);
    tool.cancel(false);
    expect(f.execute).not.toHaveBeenCalled();
  });

  it("CPlane set_pt_in_frame preserves the captured chart basis", async () => {
    const f = makePorts();
    const tool = makeTool(f.ports);
    expect(tool.start("SetPt", "AlignToCPlane", "m", chart)).toBe(true);
    expect(tool.pick({ kind: "point", id: "p1", owns: () => true } as never)).toBe(true);
    expect(tool.pick({ kind: "point", id: "p1", owns: () => true } as never)).toBe(true);
    expect(tool.pickGroup?.([hit("p2", "point"), hit("p3", "point", false)], "add")).toBe(true);
    expect(tool.text("SetY=Yes 4,5,6")).toBe(true);
    await tick();
    const cmd = {
      type: "transform_batch",
      targets: [{ kind: "entity", id: "p1" }, { kind: "entity", id: "p2" }],
      transform: {
        kind: "set_pt_in_frame",
        axes: [false, true, true],
        world_point: { x: 4, y: 5, z: 6 },
        frame: {
          origin: chart.origin,
          x_axis: chart.x_axis,
          y_axis: chart.y_axis,
          normal: chart.normal,
        },
      },
    };
    expect(f.peek).toHaveBeenCalledWith(lease, cmd);
    expect(f.getSession()?.options.AlignToCPlane).toBe("Yes");
    await tool.finish();
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(lease, cmd);
  });

  it("keeps postselection clicks on objects until normal selection Enter, then captures the target point", async () => {
    const f = makePorts();
    const tool = makeTool(f.ports);
    tool.start("SetPt", "", "m", chart);
    expect(f.getSession()?.exactTransformPostSelect?.()).toBe(true);
    tool.pick(hit("rail", "curve"));
    tool.pickGroup!([hit("datum", "point")], "add");
    expect(f.getSession()?.selectedTargetIds).toEqual(["rail", "datum"]);
    expect(f.getSession()?.options.__selecting).toBe("Yes");
    await tool.finish();
    expect(f.getSession()?.exactTransformPostSelect).toBeUndefined();
    expect(f.execute).not.toHaveBeenCalled();
    f.getSession()?.exactCurveConstruction?.point([1, 2, 3]);
    await tool.finish();
    expect(f.execute.mock.calls).toEqual([[lease, {
      type: "transform_batch", targets: [{ kind: "entity", id: "rail" }, { kind: "entity", id: "datum" }],
      transform: { kind: "set_pt", axes: [false, false, true], world_point: { x: 1, y: 2, z: 3 } },
    }]]);
  });

  it("applies start(raw) options immediately and exposes clickable option pills", () => {
    const f = makePorts([hit("b1")]);
    const tool = makeTool(f.ports);
    expect(tool.start("SetPt", "SetX Y SetZ=No Frame=CPlane 1,2,3", "m", chart)).toBe(true);
    expect(f.getSession()?.options).toMatchObject({
      SetX: "Yes", SetY: "Yes", SetZ: "No", AlignToWorld: "No", AlignToCPlane: "Yes",
    });
  });

  it("cancel() clears ghost and session without executing", async () => {
    const f = makePorts([hit("b1")]);
    const tool = makeTool(f.ports);
    tool.start("SetPt", "10,20,30", "m", chart);
    await tick();
    expect(f.paint).toHaveBeenCalledWith(f.ghost);
    expect(tool.cancel()).toBe(true);
    expect(f.getSession()).toBeNull();
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
    expect(tool.active()).toBe(false);
    await tool.finish();
    expect(f.execute).not.toHaveBeenCalled();
  });

  it("all axes off refuses cleanly without previewing or executing", async () => {
    const f = makePorts([hit("b1")]);
    const tool = makeTool(f.ports);
    tool.start("SetPt", "SetZ=off", "m", chart);
    expect(tool.text("SetX=no")).toBe(true);
    expect(tool.text("SetY=false")).toBe(true);
    await tick();
    expect(f.peek).not.toHaveBeenCalled();
    expect(f.getSession()?.canFinishWithEnter).toBe(false);
    await tool.finish();
    expect(f.execute).not.toHaveBeenCalled();
    expect(f.report).toHaveBeenCalledWith("error", "SetPt: enable at least one axis (SetX, SetY, or SetZ).");
    expect(tool.active()).toBe(false);
  });

  it("empty selection refuses cleanly without executing", async () => {
    const f = makePorts();
    const tool = makeTool(f.ports);
    tool.start("SetPt", "1,2,3", "m", chart);
    await tick();
    expect(f.peek).not.toHaveBeenCalled();
    await tool.finish();
    expect(f.execute).not.toHaveBeenCalled();
    expect(f.report).toHaveBeenCalledWith("error", "SetPt: select at least one object first.");
    expect(tool.active()).toBe(false);
  });

  it("ignores non-owned hits and stale peek results", async () => {
    const f = makePorts();
    let release: ((g: typeof f.ghost) => void) | undefined;
    f.peek.mockImplementationOnce(() => new Promise((resolve) => { release = resolve; }));
    const tool = makeTool(f.ports);
    tool.start("SetPt", "", "m", chart);
    expect(tool.pick(hit("x", "body", false))).toBe(false);
    expect(tool.pick(hit("b1"))).toBe(true);
    await tick();
    tool.cancel(false);
    release?.(f.ghost);
    await tick();
    expect(f.execute).not.toHaveBeenCalled();
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
  });

  it.each(["set_pt", "set_pt_in_frame"])("%s previews changed native points and curves without requiring an unchanged selected datum", (kind) => {
    const plan = m2PreviewPlan({
      type: "transform_batch",
      targets: ["datum", "rail", "moving"].map(id => ({ kind: "entity", id })),
      transform: { kind },
    })!;
    expect(plan.owner).toBe("datum");
    const changed = m2PreviewIds(plan, { upserted: ["rail", "moving"], removed: [] });
    expect(changed).toEqual(["rail", "moving"]);
    const curve = { entityId: "rail", display: { kind: "curve", status: "ready" } };
    const point = { entityId: "moving", display: { kind: "point", status: "ready" } };
    expect(m2PreviewRows(plan, changed!, [point, curve])).toBe(true);
    expect(m2PreviewRows(plan, changed!, [point, point])).toBe(false);
    expect(m2PreviewIds(plan, { upserted: ["stranger"], removed: [] })).toBeUndefined();
  });

  function makeRenderedPorts() {
    const f = makePorts([hit("p1", "point")]);
    const ghost: M2Ghost = { ...f.ghost, points: [{ entityId: "p1", point: { x: 0, y: 0, z: 2 } }] };
    f.peek.mockResolvedValue(ghost);
    const tool = makeTool(f.ports);
    tool.start("SetPt", "0,0,2", "m", chart);
    const frame = () => f.paint.mock.lastCall?.[0] as PreviewFrameV2;
    return { ...f, tool, frame };
  }

  it("fast Enter waits for the presented native frame and commits the exact preview command once", async () => {
    const f = makeRenderedPorts();
    const saved = f.tool.finish();
    await tick();
    expect(f.execute).not.toHaveBeenCalled();
    f.frame().rendered!();
    await saved;
    expect(f.peek).toHaveBeenCalledTimes(1);
    expect(f.execute.mock.calls).toEqual([[lease, f.peek.mock.calls[0][1]]]);
  });

  it("already drawn native SetPt commits without a second preview or another Enter", async () => {
    const f = makeRenderedPorts();
    await tick();
    f.frame().rendered!();
    await f.tool.finish();
    expect(f.peek).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledTimes(1);
  });

  it("keeps offscreen SetPt usable after a draw opportunity, with no extra inputs", async () => {
    const f = makeRenderedPorts();
    const saved = f.tool.finish();
    await tick();
    expect(f.execute).not.toHaveBeenCalled();
    f.frame().frameUnavailable!();
    await saved;
    expect(f.execute).toHaveBeenCalledTimes(1);
  });

  it("Escape during the first viewport opportunity does not write", async () => {
    const f = makeRenderedPorts();
    const saved = f.tool.finish();
    await tick();
    const stale = f.frame();
    f.tool.cancel();
    stale.rendered!();
    await saved;
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("retains only accepted axes and alignment, not the last target or a cancelled draft", async () => {
    const memory=createSetPtMemoryV2(),first=makePorts([hit("rail","curve")]);
    const initial=createExactSetPtToolV2(first.ports,memory);
    initial.start("SetPt","SetX=Yes Z AlignToCPlane=Yes 5,6,7","m",chart);
    await initial.finish();
    expect(memory.read()).toEqual({axes:[true,false,false],alignTo:"cplane"});
    const next=makePorts([hit("datum","point")]),repeat=createExactSetPtToolV2(next.ports,memory);
    const latest={...chart,origin:{x:8,y:9,z:10}};
    repeat.start("SetPt","","m",latest);await tick();
    expect(next.getSession()?.options).toMatchObject({SetX:"Yes",SetZ:"No",AlignToCPlane:"Yes"});
    expect(next.peek.mock.lastCall?.[1]).toMatchObject({
      transform:{kind:"set_pt_in_frame",axes:[true,false,false],world_point:latest.origin,frame:latest},
    });
    repeat.text("AlignToWorld=Yes X Y");repeat.cancel(false);
    expect(memory.read()).toEqual({axes:[true,false,false],alignTo:"cplane"});
    expect(next.execute).not.toHaveBeenCalled();
  });

  it("uses successive native target previews without implicitly writing, then confirms one clicked point", async () => {
    const f=makePorts([hit("datum","point")]),tool=makeTool(f.ports);
    tool.start("SetPt","SetX=Yes SetZ=No","m",chart);await tick();
    const mode=f.getSession()!,c=mode.exactCurveConstruction!;
    c.hover?.([2,3,4]);await tick();
    c.hover?.([6,7,8]);await tick();
    expect(f.getSession()).toBe(mode);
    expect(f.peek.mock.lastCall?.[1]).toMatchObject({transform:{world_point:{x:6,y:7,z:8}}});
    expect(f.execute).not.toHaveBeenCalled();
    c.point([6,7,8]);await tick();
    const count=f.peek.mock.calls.length;
    f.getSession()?.exactCurveConstruction?.hover?.([12,14,16]);await tick();
    expect(f.peek.mock.calls).toHaveLength(count);
    expect(f.execute).not.toHaveBeenCalled();
    await tool.finish();
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute.mock.calls[0][1]).toMatchObject({transform:{world_point:{x:6,y:7,z:8}}});
  });
});

describe("SetPt native preview certification",()=>{
  it("presents every point in a 512-object preview before its one edit",async()=>{
    const points=Array.from({length:512},(_,i)=>({entityId:"point-"+i,point:{x:i,y:2.6,z:0}}));
    const f=makePorts(points.map(p=>hit(p.entityId,"point")));
    f.ports.peekSetPt=vi.fn<M2SetPtPeekV2>(async()=>({kind:"projection",ghost:{...f.ghost,points}}));
    const tool=makeTool(f.ports);tool.start("SetPt","CPlane SetX=Yes SetZ=No 600mm","mm",chart);
    const confirming=tool.finish();
    await tick();
    const painted=f.paint.mock.lastCall![0] as M2Ghost&PreviewFrameV2;
    expect(painted.points).toEqual(points);
    expect(f.execute).not.toHaveBeenCalled();
    painted.rendered!();
    await confirming;
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute.mock.calls[0][1].targets).toHaveLength(512);
  });
  it.each(["unchanged","rejected"] as const)("never executes after a native %s preview",async kind=>{
    const f=makePorts([hit("p","point")]);
    f.ports.peekSetPt=vi.fn<M2SetPtPeekV2>(async()=>kind==="unchanged"?{kind:"unchanged"}:{kind:"rejected"});
    const tool=makeTool(f.ports);tool.start("SetPt","0,0,3","m",chart);
    await tool.finish();
    expect(f.execute).not.toHaveBeenCalled();
    expect(tool.active()).toBe(kind==="rejected");
  });
  it("Escape aborts an in-flight page and a late result cannot paint or write",async()=>{
    const f=makePorts([hit("p","point")]);
    let release!:()=>void;
    let signal!:AbortSignal;
    f.ports.peekSetPt=async(_lease,_command,s)=>{
      signal=s;
      await new Promise<void>(resolve=>{release=resolve;});
      return {kind:"projection",ghost:{...f.ghost,points:[{entityId:"p",point:{x:0,y:0,z:3}}]}};
    };
    const tool=makeTool(f.ports);tool.start("SetPt","0,0,3","m",chart);
    const confirming=tool.finish();await tick();tool.cancel(false);
    expect(signal.aborted).toBe(true);
    release();await confirming;
    expect(f.paint.mock.calls.every(([ghost])=>ghost===undefined)).toBe(true);
    expect(f.execute).not.toHaveBeenCalled();
  });
});
