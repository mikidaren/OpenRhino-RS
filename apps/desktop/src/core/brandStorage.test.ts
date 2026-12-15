import { expect, it, vi } from "vitest";
import { readBrandPreference } from "./brandStorage";
import { loadTomoAiConfig, TOMO_AI_CONFIG_STORAGE_KEY } from "../ai/tomoAiEngine";

it("falls back to the old preference only if the new key is missing", () => {
  const entries = new Map([["openrhino.layerStates.v1", "[1]"]]);
  const storage = { getItem: (key: string) => entries.get(key) ?? null };
  const key = "tomo3d.layerStates.v1";
  expect(readBrandPreference(storage, key)).toBe("[1]");
  expect(entries.has(key)).toBe(false);
  entries.set(key, "");
  expect(readBrandPreference(storage, key)).toBe("");
});

it("migrates only allow-listed AI preferences; no legacy session data crosses over", () => {
  const entries = new Map([["openrhino.tomoAi.providerConfig", JSON.stringify({
    provider: "local", model: "my-model", apiKey: "test-only", accountId: "ignored",
  })]]);
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => entries.get(key) ?? null,
    setItem: (key: string, value: string) => entries.set(key, value),
    removeItem: (key: string) => entries.delete(key),
  });
  try {
    expect(loadTomoAiConfig()).toMatchObject({ provider: "local", model: "my-model", apiKey: "" });
    const stored = JSON.parse(entries.get(TOMO_AI_CONFIG_STORAGE_KEY)!);
    expect(Object.keys(stored).sort()).toEqual(["baseUrl", "model", "provider"]);
    expect(stored.model).toBe("my-model");
  } finally {
    vi.unstubAllGlobals();
  }
});
