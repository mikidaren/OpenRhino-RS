import { describe, expect, it, vi } from "vitest";
import { verifyIfcProjectSources } from "./projectSources";
import { loadReference } from "./reference";

describe("bim hooks and source loaders audit", () => {
  it("verifyIfcProjectSources rejects null JSON reply cleanly instead of TypeError on reply.ok", async () => {
    const sourceUtf8 = "ISO-10303-21;\nEND-ISO-10303-21;\n";
    const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(sourceUtf8));
    const sha256 = Array.from(new Uint8Array(digest), (n) => n.toString(16).padStart(2, "0")).join("");
    await expect(
      verifyIfcProjectSources(
        [{
          schema: "tomo3d.ifc-source/1",
          sourceUtf8,
          sha256,
          originalSha256: sha256,
          importedRevision: 1,
          rootIds: ["00000000-0000-0000-0000-000000000001"],
        }],
        vi.fn().mockResolvedValue("null"),
        { documentId: "doc", revision: 1 },
        () => true,
      ),
    ).rejects.toThrow("IFC source could not be verified against its native mapping.");
  });

  it("loadReference rejects immediately when AbortSignal is already aborted", async () => {
    const controller = new AbortController();
    controller.abort();
    const arrayBuffer = vi.fn().mockResolvedValue(new ArrayBuffer(4));
    const file = { name: "model.ifc", size: 4, arrayBuffer } as unknown as File;
    await expect(loadReference(file, controller.signal)).rejects.toThrow("Aborted");
    expect(arrayBuffer).not.toHaveBeenCalled();
  });

  it("loadReference rejects null file safely", async () => {
    const controller = new AbortController();
    await expect(loadReference(null as unknown as File, controller.signal)).rejects.toThrow("IFC · 0–32 MiB");
  });
});
