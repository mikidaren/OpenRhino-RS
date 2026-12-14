import { expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { runPrismCommand, type PlacedPrismRequest } from "./prismKernel";

vi.mock("./bridge", () => ({ isTauriRuntime: () => true }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

it("checks the exact sent world delta and unchanged axes even across an async caller mutation", async () => {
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
});
