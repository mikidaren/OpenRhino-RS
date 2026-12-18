import { afterEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { isPrismKernelEnabled, runPrismCommand, type PlacedPrismRequest, type ProfilePrismRequest, type PiercedPrismRequest } from "./prismKernel";

vi.mock("./bridge", () => ({ isTauriRuntime: () => true }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

afterEach(() => { vi.unstubAllGlobals(); vi.resetAllMocks(); });

it("checks the exact sent world delta and unchanged axes even across an async caller mutation", async () => {
  vi.stubGlobal("__PRISM_WASM__", true);
  const local = { shellId: "part", solid: {} };
  const placement = { origin: [1,2,3], xAxis: [0,1,0], yAxis: [-1,0,0], zAxis: [0,0,1] } as const;
  const request: PlacedPrismRequest = { version:2, unit:"m", op:"translate",
    body: { local, placement: JSON.parse(JSON.stringify(placement)) }, delta:[1,0,0] };
  const answer = (frame: unknown) => vi.mocked(invoke).mockResolvedValueOnce(JSON.stringify({
    version:2, unit:"m", ok:true, body:{ local, placement:frame },
    localTopology:{ shellId:"part", faces:[] }, localMesh:{ id:"part", positions:[], indices:[] }, triangleFaceIds:[],
  }));
  for (const wrong of [placement, { ...placement, origin:[1,3,3] },
    { ...placement, origin:[2,2,3], xAxis:[1,0,0], yAxis:[0,1,0] }]) {
    answer(wrong);
    expect(await runPrismCommand(request)).toMatchObject({ ok:false, error:"invalidKernelReply" });
  }
  answer({ ...placement, origin:[2,2,3] });
  const pending = runPrismCommand(request);
  request.delta[0] = 2;
  expect((await pending).ok).toBe(true);
  expect(invoke).toHaveBeenLastCalledWith("prism_command", expect.anything());
});

const profile = { shellId: "issued", solid: { format: "profile" } };
const pierced = { shellId: "issued-pierced", solid: { format: "pierced" } };

it("keeps packaged Native v3/v4 archive reads on their dedicated Rust endpoint", async () => {
  vi.stubGlobal("__PRISM_WASM__", false);
  const reads: [Extract<ProfilePrismRequest, { op:"read" }>, Extract<PiercedPrismRequest, { op:"read" }>] = [
    { version:3, unit:"m", op:"read", body:profile },
    { version:4, unit:"m", op:"read", body:pierced },
  ];
  for (const request of reads) {
    const mesh = { id:request.body.shellId, positions:[[0,0,0]], indices:[0,0,0] };
    const topology = { shellId:request.body.shellId, volume:5,
      faces:[{ faceId:"top", loops:[{ loopId:"outer", edgeIds:["edge"], corners:[[0,0,0]] }] }] };
    const reply = { version:request.version, unit:"m", ok:true, body:request.body, topology, mesh, triangleFaceIds:["top"] };
    vi.mocked(invoke).mockResolvedValueOnce(JSON.stringify(reply));
    expect(await runPrismCommand(request)).toEqual(reply);
    expect(invoke).toHaveBeenLastCalledWith("prism_archive_read", { input: JSON.stringify(request) });
  }
});

it("refuses packaged Native stateless writes even for previously opened legacy owners", async () => {
  vi.stubGlobal("__PRISM_WASM__", false);
  const v3: ProfilePrismRequest={ version:3, unit:"m", op:"resizeFace", body:profile, faceId:"top", distance:.5 };
  const v4: PiercedPrismRequest={ version:4, unit:"m", op:"resizeFace", body:pierced, faceId:"top", distance:.5 };
  const translate:PlacedPrismRequest={version:2,unit:"m",op:"translate",body:{local:profile,
    placement:{origin:[0,0,0],xAxis:[1,0,0],yAxis:[0,1,0],zAxis:[0,0,1]}},delta:[1,0,0]};
  // Assert the operation fails before invoking, not because mocked Rust happens to refuse.
  for (const request of [v3,v4,translate]) {
    vi.mocked(invoke).mockResolvedValue(JSON.stringify({version:request.version,unit:"m",ok:false,error:"transportWasCalled"}));
    expect.soft(await runPrismCommand(request)).toEqual({version:request.version,unit:"m",ok:false,error:"kernelUnavailable"});
  }
  expect.soft(invoke).not.toHaveBeenCalled();
  expect.soft(isPrismKernelEnabled()).toBe(false);
});
