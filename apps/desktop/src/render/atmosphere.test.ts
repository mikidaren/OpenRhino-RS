import { expect, it } from "vitest";
import { readScene } from "../scenes/model";
import { coefficients, controls, neutral, presets } from "./atmosphere";

it("keeps D65 neutral and computes fog in project units", () => {
  const a = coefficients(neutral, 1);
  expect([...a.slice(0, 6)]).toEqual([1, 1, 1, 1, 1, 1]);
  expect(a[7]).toBe(0);
  expect(coefficients(neutral, 0.001)[6] * 1000).toBeCloseTo(a[6]);
});
it("round trips each architectural lighting profile and preserves older camera records", () => {
  for (const preset of presets) {
    const { atmosphere } = preset;
    for (const [key, , , min, , step] of controls) expect((atmosphere[key] - min) % step).toBe(0);
    const raw = JSON.parse(JSON.stringify({ mask: ["render"], atmosphere }));
    expect(readScene(raw)?.atmosphere).toEqual(atmosphere);
  }
  expect(readScene({ mask: ["camera"] })).toEqual({ mask: ["camera"] });
  expect(readScene({ mask: ["render"], atmosphere: { ...neutral, distance: 0 } })?.atmosphere).toBeUndefined();
});
it("changes the white point without changing luminance", () => {
  const balances = presets.map((p) => coefficients(p.atmosphere, 1));
  for (const [r, g, b] of balances) expect(0.2126 * r + 0.7152 * g + 0.0722 * b).toBeCloseTo(1);
  expect(balances[2][0]).toBeGreaterThan(balances[2][2]);
  expect(balances[5][2]).toBeGreaterThan(balances[5][0]);
  expect(balances[3][3]).toBe(0);
});

it("keeps every lighting preset's HDRI and background visibility in scene records", async () => {
  const { skies } = await import("./RenderSky");
  for (const preset of presets) {
    const sky = { sky: preset.sky, visible: false };
    expect(skies.some(([id]) => id === preset.sky)).toBe(true);
    expect(readScene({ mask: ["sky"], sky })?.sky).toEqual(sky);
  }
  expect(new Set(presets.map(p => p.sky)).size).toBe(6);
});
