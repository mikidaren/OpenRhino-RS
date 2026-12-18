import { describe, expect, it, vi } from "vitest";
import { exportV2Step, importV2Step } from "./v2StepExchange";

const step = "ISO-10303-21;\nEND-ISO-10303-21;\n";
const lease = { documentId: "project-1", generation: 7, expectedRevision: 4 } as const;
const body = { kind: "body", id: "box-7" } as const;
const change = { upserted: ["box-7"], removed: [], topology: { preserved: [], split: [], merged: [] } };
const requestFor = (command: unknown) => ({
  protocolVersion: 2, op: "execute", documentId: lease.documentId,
  expectedRevision: lease.expectedRevision, command,
});
const reply = (output: unknown, revision = 4, documentId: string = lease.documentId, base = 4) =>
  JSON.stringify({
    protocolVersion: 2, ok: true, documentId, revision,
    result: { op: "execute", reply: { base_revision: base, revision, output } },
  });
const fail = (code: string, message: string, revision = 4) => JSON.stringify({
  protocolVersion: 2, ok: false, documentId: lease.documentId, revision, error: { code, message },
});

function file(text: string, name = "sample.stp") {
  const bytes = new TextEncoder().encode(text);
  return { name, size: bytes.byteLength, arrayBuffer: vi.fn(async () => bytes.buffer as ArrayBuffer) };
}
function harness() {
  return {
    dispatchRaw: vi.fn<(request: string) => Promise<string>>(),
    isCurrent: vi.fn(() => true),
    save: vi.fn<(filename: string, text: string) => void>(),
    maxBytes: 1024,
  };
}
function sent(port: ReturnType<typeof harness>, command: unknown) {
  expect(port.dispatchRaw).toHaveBeenCalledTimes(1);
  expect(JSON.parse(port.dispatchRaw.mock.calls[0]![0])).toEqual(requestFor(command));
}

describe("v2 STEP command boundary", () => {
  it("dispatches one exact transactional import at the lease's Rust revision", async () => {
    const p = harness();
    p.dispatchRaw.mockResolvedValue(reply({ kind: "edited", change }, 5));
    await expect(importV2Step(file(step, "MODEL.STEP"), lease, p))
      .resolves.toEqual({ revision: 5, insertedBodyId: "box-7" });
    sent(p, { type: "import_step", text: step });
    expect(p.save).not.toHaveBeenCalled();
  });
  it("checks size and extension before allocating file contents or invoking the kernel", async () => {
    const p = harness();
    for (const f of [file("x".repeat(1025)), file(step, "sample.obj"), file("")]) {
      await expect(importV2Step(f, lease, p)).rejects.toThrow();
      expect(f.arrayBuffer).not.toHaveBeenCalled();
    }
    expect(p.dispatchRaw).not.toHaveBeenCalled();
  });
  it("bounds actual bytes and rejects malformed UTF-8", async () => {
    const p = harness();
    const overflow = {name:"sample.step", size:2, arrayBuffer:async()=> new Uint8Array(1025).buffer};
    const invalid = {name:"sample.step", size:2, arrayBuffer:async()=> Uint8Array.of(0xc3,0x28).buffer};
    for (const f of [overflow, invalid]) await expect(importV2Step(f, lease, p)).rejects.toThrow();
    expect(p.dispatchRaw).not.toHaveBeenCalled();
  });
  it("cannot dispatch when another document took ownership while file bytes were being read", async () => {
    const p = harness();
    p.isCurrent.mockReturnValueOnce(true).mockReturnValueOnce(false);
    await expect(importV2Step(file(step), lease, p)).rejects.toThrow();
    expect(p.dispatchRaw).not.toHaveBeenCalled();
  });
  it("surfaces Rust import refusal and stale revision without retry, re-ID, or fallback", async () => {
    for (const [code,message,revision] of [
      ["geometryRejected", "Unsupported interchange: one body required", 4],
      ["duplicateEntity", "body ID already allocated", 4],
      ["staleRevision", "expected revision 4, actual 5", 5],
    ] as const) {
      const p=harness();
      p.dispatchRaw.mockResolvedValue(fail(code,message,revision));
      await expect(importV2Step(file(step), lease, p)).rejects.toMatchObject({code, message});
      sent(p,{ type:"import_step", text:step });
      expect(p.save).not.toHaveBeenCalled();
    }
  });
  it("rejects mismatched document, unexpected increments and ambiguous changes", async () => {
    for (const result of [
      reply({kind:"edited",change},5,"other-tab"),
      reply({kind:"edited",change},6),
      reply({kind:"edited",change},5,lease.documentId,3),
      reply({kind:"edited",change:{...change,upserted:["a","b"]}},5),
      reply({kind:"edited",change:{...change,removed:["existing-body"]}},5),
    ]) {
      const p=harness();
      p.dispatchRaw.mockResolvedValue(result);
      await expect(importV2Step(file(step),lease,p)).rejects.toThrow();
      expect(p.dispatchRaw).toHaveBeenCalledTimes(1);
    }
  });
  it("ignores a late edit acknowledgement for an abandoned incarnation without attempting rollback", async () => {
    const p = harness();
    p.dispatchRaw.mockImplementationOnce(async () => {
      p.isCurrent.mockReturnValue(false);
      return reply({kind:"edited",change},5);
    });
    await expect(importV2Step(file(step),lease,p)).rejects.toMatchObject({code:"staleLease"});
    expect(p.dispatchRaw).toHaveBeenCalledTimes(1);
  });
  it("exports exactly one canonical body through AP214 and AP242 without advancing the revision", async () => {
    for (const schema of ["ap214","ap242"] as const) {
      const p=harness();
      p.dispatchRaw.mockResolvedValue(reply({kind:"step",text:step}));
      await expect(exportV2Step([body],schema,lease,p)).resolves.toEqual({filename:"box-7.step",revision:4});
      sent(p,{type:"export_step",entity:"box-7",schema});
      expect(p.save).toHaveBeenCalledTimes(1);
      expect(p.save).toHaveBeenCalledWith("box-7.step",step);
    }
  });
  it("refuses empty, multiple, and mixed/nonbody selection before invoking Rust", async () => {
    for (const s of [[], [body,{...body,id:"second"}], [{kind:"mesh",id:"legacy"} as const], [body,{kind:"curve",id:"line-1"} as const]]) {
      const p=harness();
      await expect(exportV2Step(s,"ap214",lease,p)).rejects.toThrow();
      expect(p.dispatchRaw).not.toHaveBeenCalled();
      expect(p.save).not.toHaveBeenCalled();
    }
  });
  it("never downloads a failed export, mismatched revision, or a closed document's late reply", async () => {
    const p=harness();
    p.dispatchRaw.mockResolvedValueOnce(fail("geometryRejected","nonrepresentable trim"));
    await expect(exportV2Step([body],"ap242",lease,p)).rejects.toThrow("nonrepresentable trim");
    p.dispatchRaw.mockResolvedValueOnce(reply({kind:"step",text:step},5));
    await expect(exportV2Step([body],"ap242",lease,p)).rejects.toThrow();
    p.dispatchRaw.mockImplementationOnce(async()=>{
      p.isCurrent.mockReturnValue(false);
      return reply({kind:"step",text:step});
    });
    await expect(exportV2Step([body],"ap242",lease,p)).rejects.toMatchObject({code:"staleLease"});
    expect(p.save).not.toHaveBeenCalled();
  });
  it("sanitizes the Rust entity label into a safe download basename", async () => {
    const p=harness();
    p.dispatchRaw.mockResolvedValue(reply({kind:"step",text:step}));
    await exportV2Step([{kind:"body",id:"../../foo\\box:7"}],"ap242",lease,p);
    sent(p,{type:"export_step",entity:"../../foo\\box:7",schema:"ap242"});
    expect(p.save).toHaveBeenCalledWith("box_7.step",step);
  });
});
