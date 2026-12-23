import { beforeModelingCommands } from "./dispatch/beforeModelingCommands";
import { NEXT_COMMAND } from "./dispatch/routeResult";
import { DocumentStore } from "../documentStore";
import { describe, expect, it, vi } from "vitest";
import { beginCommandLineLease, dispatchCommandLine, type CommandLinePorts } from "./useCommandDispatch";

function harness(changes: Partial<CommandLinePorts> = {}) {
  const trace: string[] = [];
  const slot = { current: { stopped: false } };
  const document = new DocumentStore<undefined>();
  const ports: CommandLinePorts = {
    resetLine: () => trace.push("line"), finishEmpty: async () => false,
    settings: () => ({ aliases: { Fresh: "Blank", Blank: "New", Keep: "Save" }, zh:false, contourActive:false }),
    refuseSave: () => false, newDocument: async s => {trace.push("new:" + s.join("|"));},
    resetPrimitive: () => trace.push("primitive"), beginLine: () => { trace.push("intent"); return beginCommandLineLease(slot, () => document.session); },
    batch: async (s, manual) => { trace.push(`batch:${manual}:${s}`); },
    cancelPreviewTools: () => trace.push("cancel"), repeat: () => trace.push("repeat"),
    issue: async (s, macro) => { trace.push(`issue:${macro}:${s}`); }, log: (kind, text) => trace.push(kind + ":" + text),
    ...changes,
  };
  return {ports, trace, slot, document};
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
      const {ports,trace,slot} = harness(); let owned = true;
      ports.issue = async s => { trace.push(s); if(staleOwner) owned=false;else slot.current.stopped=true; };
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
  it("lets a live exact tool consume an entered option before command resolution, never for AI input",async()=>{
    const {ports,trace}=harness({consumeToolText:raw=>raw==="Radius=250mm"});
    await dispatchCommandLine(ports,"Radius=250mm",true);
    expect(trace).toEqual(["line"]);
    await dispatchCommandLine(ports,"Radius=250mm",true,()=>true);
    expect(trace).toContain("issue:false:Radius=250mm");
  });
  it("gives the batch owner the entire raw line and its manual origin before executing segments", async () => {
    const {ports,trace}=harness();
    const raw="Undo; BoxBatch item";await dispatchCommandLine(ports,raw,true);
    expect(trace[trace.length - 1]).toBe("batch:true:"+raw);
    expect(trace.some(s=>s.startsWith("issue:"))).toBe(false);
  });
});

it("blocks the second ordinary macro segment after New or Open replaces the live owner", async () => {
  for (const boundary of ["new intent", "replace document", "edit same document"]) {
    const { ports, slot, document } = harness();
    const issued: string[] = [];
    let release = () => {};
    const parked = new Promise<void>(done => { release = done; });
    ports.issue = async line => { issued.push(line); if (issued.length===1) await parked; };
    const run = dispatchCommandLine(ports,"_Ortho; _Grid");
    expect(issued).toEqual(["Ortho"]);
    if (boundary==="new intent") beginCommandLineLease(slot,()=>document.session);
    else {
      const old = document.session;
      expect(document.commit(boundary==="replace document" ? {sceneMeshes:[],sceneCurves:[],exactRegistry:null} : {},()=>undefined,()=>{},boundary==="replace document" ? "replace" : "record")).toBe(true);
      expect(document.session===old).toBe(boundary==="edit same document");
    }
    release(); await run;
    expect(issued).toEqual(boundary==="edit same document" ? ["Ortho","Grid"] : ["Ortho"]);
  }
});

it("does not enter a later parsed command family after a pending layer lookup loses its owner", async () => {
  const document = new DocumentStore<undefined>();
  const slot = { current: { stopped: false } };
  const lease = beginCommandLineLease(slot, () => document.session);
  const seen: string[] = [];
  let release = () => {};
  const blocked = new Promise<void>(done => { release = done; });
  const work = beforeModelingCommands({
    current: lease.isCurrent, documentAndView: () => NEXT_COMMAND,
    layer: async () => { seen.push("layer"); await blocked; return false; },
    plugin: async () => { seen.push("plugin"); return false; },
    refusesMeshBoolean: () => false,
    firstCompatibilityPack: async () => { seen.push("extension"); return false; },
  });
  expect(seen).toEqual(["layer"]);
  beginCommandLineLease(slot, () => document.session);
  release(); expect(await work).toBe(true);
  expect(seen).toEqual(["layer"]);
});

it("routes library commands from the physical command line only, without cancelling previews or starting a batch", async()=>{
  const {ports,trace}=harness({consumeToolText:()=>{throw Error("must not consume as a point or distance")}});
  await dispatchCommandLine(ports,"SaveToLibrary",true);
  expect(trace.splice(0)).toEqual(["issue:false:SaveToLibrary"]);
  for(const [raw,manual,owner] of [
    ["SaveToLibrary",false,undefined],
    ["SaveToLibrary",true,()=>true],
    ["Box; SaveToLibrary",true,undefined],
    ["OpenFromLibrary 2222; Box",true,undefined],
  ] as const) {
    await dispatchCommandLine(ports,raw,manual,owner);
    expect(trace.splice(0)).toEqual(["error:Project library commands must be entered directly and alone."]);
  }
});

it("does not reset the picker or begin a model command when inspecting SelectionContext",async()=>{
  const {ports,trace}=harness();
  await dispatchCommandLine(ports,"SelectionContext",true);
  expect(trace).toEqual(["info:SelectionContext: no current exact context."]);
  for(const [raw,manual] of [["Box; SelectionContext",true],["SelectionContext",false],["SelectionContext bogus",true]] as const){
    trace.length=0;await dispatchCommandLine(ports,raw,manual);
    expect(trace.length).toBe(1);expect(trace[0]).toMatch(/^error:/);
  }
});
