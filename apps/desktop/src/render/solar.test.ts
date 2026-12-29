import { expect, it } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProject } from "../core/projectIO";
import { DEFAULT_RHINO_OPTIONS } from "../rhino/arch";
import { DEFAULT_SUN_STUDY_STATE } from "../rhino/sunStudy";
import { position, seasonDate } from "./solar";
import { study } from "./matrix";

const site = { latitude: 39.9, longitude: 116.4, utc: 8, north: 0, date: "2026-06-21", minutes: 720 };
const shot = {
  eye: [1, 1, 2] as [number, number, number],
  target: [0, 0, 0] as [number, number, number],
  mm: 35,
  ev: 0,
  vertical: false,
  aperture: 0,
  focus: 10,
  altitude: 30,
  azimuth: 12,
};

// PyEphem, observer at sea level with pressure=0, 01:00/04:00/07:00 UTC.
it("matches nine Beijing positions within half a degree", () => {
  const reference = [
    [
      "2026-06-21",
      [
        [45.7765, 96.6479],
        [73.1878, 167.0984],
        [51.8768, 256.9581],
      ],
    ],
    [
      "2026-12-22",
      [
        [12.3645, 135.57],
        [26.5904, 176.7177],
        [15.6447, 219.4126],
      ],
    ],
    [
      "2026-03-20",
      [
        [29.0437, 118.0504],
        [49.6097, 171.5192],
        [36.1773, 232.0413],
      ],
    ],
  ] as const;
  for (const [date, samples] of reference)
    samples.forEach(([alt, az], i) => {
      const p = position({ ...site, date, minutes: 540 + 180 * i });
      expect(Math.abs(p.altitude - alt)).toBeLessThan(0.5);
      expect(Math.abs(p.bearing - az)).toBeLessThan(0.5);
    });
});
it("uses local season dates and clockwise model north without shifting the instant", () => {
  expect([0, 1, 2, 3].map((i) => seasonDate(2026, i, 8))).toEqual([
    "2026-03-20",
    "2026-06-21",
    "2026-09-23",
    "2026-12-22",
  ]);
  expect(position({ ...site, utc: 5.5, minutes: 570 })).toEqual(position(site));
  const noon = position(site);
  expect(position({ ...site, north: 15 }).azimuth).toBeCloseTo(noon.azimuth - 15);
  expect(position({ ...site, date: "2026-12-22", minutes: 1050 }).altitude).toBeLessThan(0);
});
it("preserves project and scene sun independently through project IO", () => {
  const render = { ...DEFAULT_RHINO_OPTIONS.render, physicalSun: site };
  const options = { ...DEFAULT_RHINO_OPTIONS, render };
  const [first] = study(shot, 1, site, true);
  const sun = { state: DEFAULT_SUN_STUDY_STATE, lighting: { ...render, physicalSun: first.solar } };
  const raw = serializeTomo3DProject({
    options,
    namedViews: [{ ...first.view, scene: { mask: ["sun"], sun } }],
  });
  const read = deserializeTomo3DProject(raw);
  if (!read.ok) throw Error(read.error);
  expect(read.project.options?.render).toMatchObject({ physicalSun: site });
  expect(read.project.namedViews?.[0].scene?.sun?.lighting.physicalSun).toEqual({ ...site, minutes: 540 });
});
it("keeps the camera and labels four times in order", () => {
  const frames = study(shot, 2, site, false);
  expect(frames.map((f) => f.solar?.minutes)).toEqual([540, 720, 900, 1050]);
  expect(
    frames.every((f) => f.view.position === shot.eye && f.view.target === shot.target && f.style === 2),
  ).toBe(true);
  expect(frames[0].label).toContain("Alt 45.8°");
  expect(frames[3].view.name).toContain("17:30");
});
