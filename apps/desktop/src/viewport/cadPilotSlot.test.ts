import { describe, expect, it, vi } from "vitest";
import { loadCadPilotSlot, newCadPilotSlot, releaseCadPilotSlot, type CadPilotSlot } from "./cadPilotSlot";

function fake(){
  const replace=vi.fn(),applySelection=vi.fn(),dispose=vi.fn();
  // This mock is deliberately limited to the methods the lazy host owns.
  const createCadDisplayPilot=vi.fn(()=>({curves:{replace,applySelection},dispose}) as unknown as NonNullable<CadPilotSlot["pilot"]>);
  return {replace,applySelection,dispose,createCadDisplayPilot};
}

describe("CAD opt-in lazy lifecycle",()=>{
  it("uses the latest generation and selected identities when a single deferred import completes",async()=>{
    const slot=newCadPilotSlot(), invalidate=vi.fn(), pilot=fake();
    const load=vi.fn(async()=>pilot);
    loadCadPilotSlot(slot,load,invalidate);loadCadPilotSlot(slot,load,invalidate);
    const source={} as NonNullable<CadPilotSlot["curveSource"]>, ids=["retained-id"];
    slot.curveSource=source;slot.selection=ids;
    expect(slot.state).toBe("loading");
    await Promise.resolve();
    expect(slot.state).toBe("ready");
    expect(load).toHaveBeenCalledTimes(1);
    expect(pilot.replace).toHaveBeenCalledWith(source);
    expect(pilot.applySelection).toHaveBeenCalledWith(ids);
    expect(invalidate).toHaveBeenCalledTimes(1);
    releaseCadPilotSlot(slot);releaseCadPilotSlot(slot);
    expect(pilot.dispose).toHaveBeenCalledTimes(1);
    expect(slot.curveSource).toBeUndefined();
  });
  it("does not create a renderer pass following loss or unmount before a lazy module resolves",async()=>{
    const slot=newCadPilotSlot(), invalidate=vi.fn(), pilot=fake();
    loadCadPilotSlot(slot,async()=>pilot,invalidate);
    releaseCadPilotSlot(slot);
    await Promise.resolve();
    expect(pilot.createCadDisplayPilot).not.toHaveBeenCalled();
    expect(invalidate).not.toHaveBeenCalled();
    expect(slot.state).toBe("retired");
  });
  it("does not retry an opt-in module failure in the render loop",async()=>{
    const slot=newCadPilotSlot(), invalidate=vi.fn();
    const bad=vi.fn(async()=>{throw Error("no chunk");});
    loadCadPilotSlot(slot,bad,invalidate);
    await new Promise(resolve=>setTimeout(resolve,0));
    expect(slot.state).toBe("retired");
    loadCadPilotSlot(slot,bad,invalidate);
    expect(bad).toHaveBeenCalledTimes(1);
    expect(invalidate).not.toHaveBeenCalled();
  });
});
