import { describe, expect, it, vi } from "vitest";
import { dispatchCommandLine, type CommandLinePorts } from "./useCommandDispatch";

function harness(changes: Partial<CommandLinePorts> = {}) {
  const trace: string[] = [];
  const ticket = { stopped: false };
  const ports: CommandLinePorts = {
    resetLine: () => trace.push("line"), finishEmpty: async () => false,
    settings: () => ({ aliases: { Fresh: "Blank", Blank: "New", Keep: "Save" }, zh:false, contourActive:false }),
    refuseSave: () => false, newDocument: async s => {trace.push("new:" + s.join("|"));},
    resetPrimitive: () => trace.push("primitive"), beginLine: () => { trace.push("intent"); return ticket; },
    batch: async (s, manual) => { trace.push(`batch:${manual}:${s}`); },
    cancelPreviewTools: () => trace.push("cancel"), repeat: () => trace.push("repeat"),
    issue: async (s, macro) => { trace.push(`issue:${macro}:${s}`); }, log: (kind, text) => trace.push(kind + ":" + text),
    ...changes,
  };
  return {ports, trace, ticket};
}

describe("actual command-line scheduler", () => {
  it("awaits each segment before the next Undo/Redo and marks only macros as noninteractive", async () => {
    let release = () => {};
    const first = new Promise<void>(done => { release = done; });
    const {ports,trace} = harness();
    ports.issue = async (s, macro) => { trace.push(s + ":" + macro); if(s==="Undo") await first; };
    const run = dispatchCommandLine(ports, "_Undo; _Redo");
    expect(trace[trace.length - 1]).toBe("Undo:true");
    expect(trace).not.toContain("Redo:true");
    release(); await run;
    expect(trace[trace.length - 1]).toBe("Redo:true");
    await dispatchCommandLine(ports, "_Undo");
    expect(trace[trace.length - 1]).toBe("Undo:false");
  });
  it("routes nested New aliases to the document owner and refuses a Save alias before touching a cold intent", async () => {
    const {ports,trace} = harness({refuseSave:()=>true});
    await dispatchCommandLine(ports,"Fresh");
    expect(trace).toEqual(["line","new:Fresh"]);
    trace.length = 0;
    await dispatchCommandLine(ports,"Keep");
    expect(trace).toEqual(["line"]);
  });
  it("refuses malformed translations before the first macro edit", async () => {
    const {ports, trace}=harness();
    await dispatchCommandLine(ports, "Undo; Copy");
    expect(trace.some(s=>s.startsWith("error:"))).toBe(true);
    expect(trace.some(s=>s.startsWith("issue:"))).toBe(false);
    expect(trace).not.toContain("intent");
  });
  it("stops pending macros when the cold command or AI owner is superseded", async () => {
    for (const staleOwner of [true,false]) {
      const {ports,trace,ticket} = harness(); let owned = true;
      ports.issue = async s => { trace.push(s); if(staleOwner) owned=false;else ticket.stopped=true; };
      await dispatchCommandLine(ports, "Undo; Redo",false,()=>owned);
      expect(trace).toContain("Undo"); expect(trace).not.toContain("Redo");
    }
  });
  it("empty Enter finishes the picker before repeat and Save preserves preview tools", async () => {
    const finishEmpty = vi.fn(async()=>true);
    const {ports,trace}=harness({finishEmpty});
    await dispatchCommandLine(ports, "");
    expect(finishEmpty).toHaveBeenCalledOnce();
    expect(trace).toEqual(["line"]);
    await dispatchCommandLine(ports,"_Save");
    expect(trace).not.toContain("cancel");
    expect(trace[trace.length - 1]).toBe("issue:false:Save");
    ports.finishEmpty=async()=>false;
    await dispatchCommandLine(ports,"");
    expect(trace[trace.length - 1]).toBe("repeat");
  });
  it("gives the batch owner the entire raw line and its manual origin before executing segments", async () => {
    const {ports,trace}=harness();
    const raw="Undo; BoxBatch item";await dispatchCommandLine(ports,raw,true);
    expect(trace[trace.length - 1]).toBe("batch:true:"+raw);
    expect(trace.some(s=>s.startsWith("issue:"))).toBe(false);
  });
});

