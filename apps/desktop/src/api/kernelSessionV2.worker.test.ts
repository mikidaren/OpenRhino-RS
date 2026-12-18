import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { init, command, legacy } = vi.hoisted(() => ({
  init: vi.fn(), command: vi.fn(), legacy: vi.fn(),
}));
vi.mock("tomo-body-wasm", () => ({ default: init, session_command_v2: command, session_command: legacy }));

type Message = (event: { data: unknown }) => Promise<void>;
const postMessage = vi.fn();
let scope: { onmessage?: Message; postMessage: typeof postMessage };
const deliver = (data: unknown) => scope.onmessage!({ data });

beforeEach(async () => {
  vi.resetModules();
  vi.resetAllMocks();
  scope = { postMessage };
  vi.stubGlobal("self", scope);
  await import("./kernelSessionV2.worker");
});
afterEach(() => vi.unstubAllGlobals());

describe("v2 Worker transport", () => {
  it("passes raw strings to Rust in FIFO order with one WASM initialization", async () => {
    let release!: () => void;
    init.mockReturnValue(new Promise<void>(resolve => { release = resolve; }));
    command.mockImplementation(input => `result:${input}`);
    const first = '{"protocolVersion":2,"op":"open","documentId":"one"}';
    const second = '{"protocolVersion":2,"op":"close","documentId":"one","expectedRevision":0}';
    const a = deliver({ id: 1, input: first });
    const b = deliver({ id: 2, input: second });
    expect(init).toHaveBeenCalledTimes(1);
    expect(command).not.toHaveBeenCalled();
    release();
    await Promise.all([a, b]);
    expect(command.mock.calls).toEqual([[first], [second]]);
    expect(postMessage.mock.calls).toEqual([[{id: 1, output: `result:${first}`}], [{id: 2, output: `result:${second}`}]]);
    expect(legacy).not.toHaveBeenCalled();
  });
  it("rejects malformed transport frames without starting WASM", async () => {
    await deliver(null);
    await deliver({ id: 5, input: {} });
    expect(postMessage.mock.calls).toEqual([[{id: undefined, transportError: "invalidRequest"}], [{id: 5, transportError: "invalidRequest"}]]);
    expect(init).not.toHaveBeenCalled();
  });
  it("correlates a startup failure without calling either engine", async () => {
    init.mockRejectedValue(new Error("offline"));
    await deliver({id: 11, input: "{}"});
    expect(postMessage).toHaveBeenCalledWith({id: 11, transportError: "kernelUnavailable"});
    expect(command).not.toHaveBeenCalled();
    expect(legacy).not.toHaveBeenCalled();
  });
});
