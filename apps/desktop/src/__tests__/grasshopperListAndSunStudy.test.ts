import { probeWorkspaceCommand } from "./probeWorkspaceCommand";
import { submitNamedTool } from "./submitNamedTool";
import { createElement } from "react";
// @ts-expect-error -- Vite ?raw imports have no TS types here (no vite/client types in tsconfig); Vitest resolves the raw App.tsx source.
import rawAppSource from "../App.tsx?raw";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import { buildCatalog, bv, fv, iv, sv } from "../core/blueprint/catalog";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import {
  DEFAULT_SUN_STUDY_STATE,
  SUN_SITE_PRESETS,
  computeSolarPosition,
  createSunStudyState,
  dayOfYear,
  daysInMonth,
  formatSolarTime,
  patchSunStudyState,
  solarPositionForState,
} from "../rhino/sunStudy";
import SunStudyPanel from "../components/SunStudyPanel";
import RhinoStatusBar, { type RhinoStatusBarProps } from "../components/RhinoStatusBar";
import { DEFAULT_AIDS } from "../app/constants";

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

const NEW_KINDS = [
  "list.cull_pattern",
  "list.dispatch",
  "list.shift",
  "list.weave",
  "list.jitter",
  "list.sub_list",
  "math.sun_position",
] as const;

/* ------------------------------------------------------------------ */
/* Catalog parity (212 nodes)                                          */
/* ------------------------------------------------------------------ */

describe("Q-20B catalog parity (212 nodes)", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  it("contains at least 212 nodes with no duplicate kinds", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(212);
    const kinds = catalog.map((s) => s.kind);
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  it("registers each of the 7 new kinds exactly once, pure, in List/Math", () => {
    for (const kind of NEW_KINDS) {
      expect(catalog.filter((s) => s.kind === kind), kind).toHaveLength(1);
      const spec = byKind.get(kind);
      expect(spec?.is_pure, kind).toBe(true);
      expect(spec?.category, kind).toBe(kind.startsWith("math.") ? "Math" : "List");
    }
  });

  it("pins list.cull_pattern exactly as Spec A (points/values/pattern -> points/values/count)", () => {
    const spec = byKind.get("list.cull_pattern");
    expect(spec?.inputs.map((p) => p.id)).toEqual(["points", "values", "pattern"]);
    expect(spec?.inputs.map((p) => p.pin_type)).toEqual(["Vec3List", "FloatList", "String"]);
    expect(spec?.inputs[2]?.default_value).toEqual(sv("1,0"));
    expect(spec?.outputs.map((p) => p.id)).toEqual(["points", "values", "count"]);
    expect(spec?.outputs[2]?.default_value).toEqual(iv(0));
  });

  it("pins list.dispatch and list.shift exactly as Spec A", () => {
    const dispatch = byKind.get("list.dispatch");
    expect(dispatch?.inputs.map((p) => p.id)).toEqual(["points", "pattern"]);
    expect(dispatch?.inputs[1]?.default_value).toEqual(sv("1,0"));
    expect(dispatch?.outputs.map((p) => p.id)).toEqual(["list_a", "list_b"]);
    const shift = byKind.get("list.shift");
    expect(shift?.inputs.map((p) => p.id)).toEqual(["points", "offset", "wrap"]);
    expect(shift?.inputs.map((p) => p.pin_type)).toEqual(["Vec3List", "Int", "Bool"]);
    expect(shift?.inputs[1]?.default_value).toEqual(iv(1));
    expect(shift?.inputs[2]?.default_value).toEqual(bv(true));
    expect(shift?.outputs.map((p) => p.id)).toEqual(["points"]);
  });

  it("pins list.weave, list.jitter and list.sub_list exactly as Spec A", () => {
    const weave = byKind.get("list.weave");
    expect(weave?.inputs.map((p) => p.id)).toEqual(["list_a", "list_b", "pattern"]);
    expect(weave?.inputs[2]?.default_value).toEqual(sv("0,1"));
    expect(weave?.outputs.map((p) => p.id)).toEqual(["points"]);
    const jitter = byKind.get("list.jitter");
    expect(jitter?.inputs.map((p) => p.id)).toEqual(["points", "values", "strength", "seed"]);
    expect(jitter?.inputs[2]?.default_value).toEqual(fv(0.5));
    expect(jitter?.inputs[3]?.default_value).toEqual(iv(42));
    expect(jitter?.outputs.map((p) => p.id)).toEqual(["points", "values"]);
    const sub = byKind.get("list.sub_list");
    expect(sub?.inputs.map((p) => p.id)).toEqual(["points", "start", "end", "reverse"]);
    expect(sub?.inputs[1]?.default_value).toEqual(iv(0));
    expect(sub?.inputs[2]?.default_value).toEqual(iv(4));
    expect(sub?.inputs[3]?.default_value).toEqual(bv(false));
    expect(sub?.outputs.map((p) => p.id)).toEqual(["points", "count"]);
  });

  it("pins math.sun_position exactly as Spec A (39.9/6/21/12.0/0.0)", () => {
    const spec = byKind.get("math.sun_position");
    expect(spec?.inputs.map((p) => p.id)).toEqual(["latitude", "month", "day", "hour", "north_angle"]);
    expect(spec?.inputs.map((p) => p.pin_type)).toEqual(["Float", "Int", "Int", "Float", "Float"]);
    expect(spec?.inputs[0]?.default_value).toEqual(fv(39.9));
    expect(spec?.inputs[1]?.default_value).toEqual(iv(6));
    expect(spec?.inputs[2]?.default_value).toEqual(iv(21));
    expect(spec?.inputs[3]?.default_value).toEqual(fv(12.0));
    expect(spec?.inputs[4]?.default_value).toEqual(fv(0.0));
    expect(spec?.outputs.map((p) => p.id)).toEqual(["sun_dir", "azimuth", "altitude", "daylight_hours"]);
    expect(spec?.outputs[0]?.pin_type).toBe("Vec3");
  });
});

// List calculations are covered in the Rust q20a tests; the body
// gateway must not claim their standalone data outputs as solids.
it.each(NEW_KINDS)("%s retains typed inputs but cannot alone publish an exact body",async kind=>{
  const spec=buildCatalog().find(x=>x.kind===kind)!;
  const params=Object.fromEntries(spec.inputs.map(p=>[p.id,p.default_value!]));
  const evaluate=vi.fn();
    const run=createExactBlueprintEvaluatorV2({catalog:async()=>JSON.stringify({"solid.box":["geometry"]}),evaluate});
    const result=await run({version:"1",name:"typed non-body node",description:"",nodes:[{id:"work",kind,params,position:[0,0]}],wires:[]});
    expect(result).toMatchObject({exactBlueprint:{complete:false,pins:[]},meshes:[],curves:[],
      diagnostics:[{severity:"error",message:expect.stringMatching(/No visible exact Blueprint body outputs/)}]});
    expect(evaluate).not.toHaveBeenCalled();
});

/* ------------------------------------------------------------------ */
/* Solar engine                                                        */
/* ------------------------------------------------------------------ */

describe("SUN_SITE_PRESETS", () => {
  it("lists the 8 spec cities with their exact latitudes", () => {
    expect(SUN_SITE_PRESETS).toHaveLength(8);
    const byName = new Map(SUN_SITE_PRESETS.map((p) => [p.name, p.latitudeDeg]));
    expect(byName.get("Beijing")).toBeCloseTo(39.9, 9);
    expect(byName.get("Harbin")).toBeCloseTo(45.8, 9);
    expect(byName.get("Shanghai")).toBeCloseTo(31.23, 9);
    expect(byName.get("Marseille")).toBeCloseTo(43.3, 9);
    expect(byName.get("Al Ain")).toBeCloseTo(24.21, 9);
    expect(byName.get("Tokyo")).toBeCloseTo(35.68, 9);
    expect(byName.get("London")).toBeCloseTo(51.51, 9);
    expect(byName.get("New York")).toBeCloseTo(40.71, 9);
  });

  it("exposes latitude/size aliases on every preset", () => {
    for (const preset of SUN_SITE_PRESETS) {
      expect(preset.latitude).toBe(preset.latitudeDeg);
      expect(preset.lat).toBe(preset.latitudeDeg);
      expect(preset.city).toBe(preset.name);
      expect(preset.nameZh.length).toBeGreaterThan(0);
    }
  });
});

describe("DEFAULT_SUN_STUDY_STATE", () => {
  it("defaults to Beijing, Jun 21, solar noon, shadows on", () => {
    expect(DEFAULT_SUN_STUDY_STATE.latitudeDeg).toBe(39.9);
    expect(DEFAULT_SUN_STUDY_STATE.month).toBe(6);
    expect(DEFAULT_SUN_STUDY_STATE.day).toBe(21);
    expect(DEFAULT_SUN_STUDY_STATE.solarHour).toBe(12);
    expect(DEFAULT_SUN_STUDY_STATE.northAngleDeg).toBe(0);
    expect(DEFAULT_SUN_STUDY_STATE.shadows).toBe(true);
    expect(DEFAULT_SUN_STUDY_STATE.city).toBe("Beijing");
  });

  it("keeps alias fields in sync through create/patch", () => {
    const made = createSunStudyState({ latitude: 31.23, hour: 9.5, northAngle: 90 });
    expect(made.latitudeDeg).toBe(31.23);
    expect(made.latitude).toBe(31.23);
    expect(made.solarHour).toBe(9.5);
    expect(made.hour).toBe(9.5);
    expect(made.northAngleDeg).toBe(90);
    expect(made.northAngle).toBe(90);
    const patched = patchSunStudyState(made, { latitudeDeg: 51.51, city: "London" });
    expect(patched.latitude).toBe(51.51);
    expect(patched.city).toBe("London");
    expect(patched.solarHour).toBe(9.5);
  });
});

describe("computeSolarPosition", () => {
  it("puts the Beijing summer-solstice noon sun high in the south", () => {
    const pos = computeSolarPosition(39.9, 6, 21, 12, 0);
    expect(pos.dayOfYear).toBe(172);
    expect(pos.declinationDeg).toBeCloseTo(23.44, 1);
    expect(pos.altitudeDeg).toBeCloseTo(73.56, 1);
    expect(pos.azimuthDeg).toBeCloseTo(180, 0);
    expect(pos.sunDir.z).toBeCloseTo(Math.sin((73.56 * Math.PI) / 180), 1);
    expect(Math.hypot(pos.sunDir.x, pos.sunDir.y, pos.sunDir.z)).toBeCloseTo(1, 9);
  });

  it("puts the winter-solstice noon sun low in the south with short daylight", () => {
    const pos = computeSolarPosition(39.9, 12, 21, 12, 0);
    expect(pos.altitudeDeg).toBeCloseTo(26.66, 1);
    expect(pos.azimuthDeg).toBeCloseTo(180, 0);
    expect(pos.daylightHours).toBeGreaterThan(8);
    expect(pos.daylightHours).toBeLessThan(10);
  });

  it("gives ~12h daylight and ~06:00/~18:00 sun times at the equinox", () => {
    const pos = computeSolarPosition(39.9, 9, 22, 12, 0);
    expect(pos.daylightHours).toBeCloseTo(12, 0);
    expect(pos.sunriseHour).toBeCloseTo(6, 0);
    expect(pos.sunsetHour).toBeCloseTo(18, 0);
    expect(pos.sunsetHour - pos.sunriseHour).toBeCloseTo(pos.daylightHours, 9);
  });

  it("swings azimuth from east in the morning to west in the afternoon", () => {
    const morning = computeSolarPosition(39.9, 6, 21, 9, 0);
    const afternoon = computeSolarPosition(39.9, 6, 21, 15, 0);
    expect(morning.azimuthDeg).toBeGreaterThan(90);
    expect(morning.azimuthDeg).toBeLessThan(120);
    expect(morning.sunDir.x).toBeGreaterThan(0);
    expect(afternoon.azimuthDeg).toBeGreaterThan(240);
    expect(afternoon.sunDir.x).toBeLessThan(0);
  });

  it("rotates only sun_dir by the north angle (geographic azimuth unchanged)", () => {
    const base = computeSolarPosition(39.9, 6, 21, 10, 0);
    const rotated = computeSolarPosition(39.9, 6, 21, 10, 90);
    expect(rotated.altitudeDeg).toBeCloseTo(base.altitudeDeg, 9);
    expect(rotated.azimuthDeg).toBeCloseTo(base.azimuthDeg, 9);
    expect(rotated.sunDir.x).toBeCloseTo(base.sunDir.y, 9);
    expect(rotated.sunDir.y).toBeCloseTo(-base.sunDir.x, 9);
    expect(rotated.sunDir.z).toBeCloseTo(base.sunDir.z, 9);
  });

  it("clamps polar day to 24h and polar night to 0h daylight", () => {
    const polarDay = computeSolarPosition(80, 6, 21, 12, 0);
    expect(polarDay.daylightHours).toBe(24);
    expect(polarDay.sunriseHour).toBe(0);
    expect(polarDay.sunsetHour).toBe(24);
    const polarNight = computeSolarPosition(80, 12, 21, 12, 0);
    expect(polarNight.daylightHours).toBe(0);
    expect(polarNight.sunriseHour).toBe(12);
    expect(polarNight.sunsetHour).toBe(12);
  });

  it("faces the noon sun north in the southern hemisphere summer", () => {
    const pos = computeSolarPosition(-33.87, 12, 21, 12, 0);
    expect(pos.altitudeDeg).toBeCloseTo(79.57, 0);
    expect(pos.azimuthDeg).toBeLessThan(10);
    expect(pos.sunDir.y).toBeGreaterThan(0);
  });

  it("goes below the horizon before a winter sunrise and agrees via the state wrapper", () => {
    const pos = computeSolarPosition(39.9, 12, 21, 5, 0);
    expect(pos.altitudeDeg).toBeLessThan(0);
    const wrapped = solarPositionForState({ ...DEFAULT_SUN_STUDY_STATE, month: 12, day: 21, solarHour: 5 });
    expect(wrapped.altitudeDeg).toBeCloseTo(pos.altitudeDeg, 9);
    expect(wrapped.sunriseHour).toBeCloseTo(pos.sunriseHour, 9);
  });

  it("keeps sun_dir unit-length across the panel day", () => {
    for (const hour of [5, 8, 12, 16, 20]) {
      const pos = computeSolarPosition(45.8, 3, 20, hour, 30);
      expect(Math.hypot(pos.sunDir.x, pos.sunDir.y, pos.sunDir.z)).toBeCloseTo(1, 9);
      expect(pos.sunDir.z).toBeCloseTo(Math.sin((pos.altitudeDeg * Math.PI) / 180), 9);
    }
  });
});

describe("formatSolarTime and calendar helpers", () => {
  it("formats fractional hours as HH:MM", () => {
    expect(formatSolarTime(5)).toBe("05:00");
    expect(formatSolarTime(12.5)).toBe("12:30");
    expect(formatSolarTime(20.25)).toBe("20:15");
    expect(formatSolarTime(0)).toBe("00:00");
  });

  it("wraps out-of-range hours into the day", () => {
    expect(formatSolarTime(24)).toBe("00:00");
    expect(formatSolarTime(25.5)).toBe("01:30");
    expect(formatSolarTime(-1)).toBe("23:00");
  });

  it("computes non-leap day-of-year and month lengths with clamping", () => {
    expect(dayOfYear(1, 1)).toBe(1);
    expect(dayOfYear(6, 21)).toBe(172);
    expect(dayOfYear(12, 21)).toBe(355);
    expect(dayOfYear(2, 31)).toBe(59);
    expect(daysInMonth(2)).toBe(28);
    expect(daysInMonth(13)).toBe(31);
  });
});

/* ------------------------------------------------------------------ */
/* SunStudyPanel rendering                                             */
/* ------------------------------------------------------------------ */

describe("SunStudyPanel", () => {
  it("renders the HUD card with city, sliders, chips, play and shadows controls", () => {
    const html = renderToStaticMarkup(
      createElement(SunStudyPanel, {
        state: DEFAULT_SUN_STUDY_STATE,
        onChange: () => undefined,
        onClose: () => undefined,
        language: "en",
      }),
    );
    expect(html).toContain('data-testid="sun-study-panel"');
    expect(html).toContain("Sun &amp; Shadow Study");
    expect(html).toContain('data-testid="sun-study-city"');
    expect(html).toContain("Beijing");
    expect(html).toContain('data-testid="sun-study-latitude"');
    expect(html).toContain('min="-90"');
    expect(html).toContain('max="90"');
    expect(html).toContain('data-testid="sun-study-longitude"');
    expect(html).toContain('min="-180"');
    expect(html).toContain('max="180"');
    expect(html).toContain('data-testid="sun-study-month"');
    expect(html).toContain('data-testid="sun-study-day"');
    expect(html).toContain("Jun 21");
    expect(html).toContain("Summer Solstice");
    expect(html).toContain("Sep 22");
    expect(html).toContain("Equinox");
    expect(html).toContain("Dec 21");
    expect(html).toContain("Winter Solstice");
    expect(html).toContain('data-testid="sun-study-hour"');
    expect(html).toContain('data-testid="sun-study-daylight"');
    expect(html).toContain('data-testid="sun-study-play"');
    expect(html).toContain("Play");
    expect(html).toContain('data-testid="sun-study-north-angle"');
    expect(html).toContain('data-testid="sun-study-shadows"');
    expect(html).toContain('data-testid="sun-study-close"');
  });

  it("shows live altitude, azimuth, sunrise and sunset readouts with the SVG", () => {
    const html = renderToStaticMarkup(
      createElement(SunStudyPanel, { state: DEFAULT_SUN_STUDY_STATE, language: "en" }),
    );
    expect(html).toContain('data-testid="sun-study-svg"');
    expect(html).toContain("<svg");
    expect(html).toContain("Altitude");
    expect(html).toContain("Azimuth");
    expect(html).toContain("73.5°");
    expect(html).toContain("180.0°");
    expect(html).toContain("Sunrise");
    expect(html).toContain("Sunset");
    expect(html).toContain(formatSolarTime(computeSolarPosition(39.9, 6, 21, 12, 0).sunriseHour));
  });

  it("renders fully in Chinese when language is zh-CN", () => {
    const html = renderToStaticMarkup(
      createElement(SunStudyPanel, { state: DEFAULT_SUN_STUDY_STATE, language: "zh-CN" }),
    );
    expect(html).toContain("太阳与阴影研究");
    expect(html).toContain("高度角");
    expect(html).toContain("方位角");
    expect(html).toContain("夏至");
    expect(html).toContain("北京");
    expect(html).not.toContain("Sun &amp; Shadow Study");
  });

  it("works uncontrolled from initialState", () => {
    const html = renderToStaticMarkup(
      createElement(SunStudyPanel, {
        initialState: createSunStudyState({ latitudeDeg: 45.8, city: "Harbin", solarHour: 9 }),
        language: "en",
      }),
    );
    expect(html).toContain("Harbin");
    expect(html).toContain('value="45.8"');
    expect(html).toContain("09:00");
  });
});

/* ------------------------------------------------------------------ */
/* RhinoStatusBar Sun chip                                             */
/* ------------------------------------------------------------------ */

function statusBarProps(patch: Partial<RhinoStatusBarProps> = {}): RhinoStatusBarProps {
  return {
    cursorPos: [0, 0, 0],
    activeLayer: "Default",
    aids: DEFAULT_AIDS,
    selectedCount: 0,
    totalObjects: 3,
    lastCommand: null,
    isTauri: false,
    onToggleAid: () => undefined,
    onGumballModeChange: () => undefined,
    onRunCommand: () => undefined,
    language: "en",
    ...patch,
  };
}

describe("RhinoStatusBar Sun chip", () => {
  it("renders the Sun chip immediately after the Filter chip", () => {
    const html = renderToStaticMarkup(createElement(RhinoStatusBar, statusBarProps()));
    expect(html).toContain('data-testid="status-sun-study"');
    const filterIdx = html.indexOf('data-testid="status-selection-filter"');
    const sunIdx = html.indexOf('data-testid="status-sun-study"');
    const autoCPlaneIdx = html.indexOf("AutoCPlane");
    expect(filterIdx).toBeGreaterThanOrEqual(0);
    expect(sunIdx).toBeGreaterThan(filterIdx);
    expect(sunIdx).toBeLessThan(autoCPlaneIdx);
    expect(html).toContain(">Sun<");
  });

  it("marks the chip active and open while the study panel is open", () => {
    const html = renderToStaticMarkup(
      createElement(RhinoStatusBar, statusBarProps({ sunStudyOpen: true, sunStudyActive: true })),
    );
    const match = /<button[^>]*data-testid="status-sun-study"[^>]*>/.exec(html);
    expect(match?.[0] ?? "").toContain("is-active");
    expect(match?.[0] ?? "").toContain('aria-pressed="true"');
    expect(match?.[0] ?? "").toContain('data-sun-study-open="true"');
  });

  it("still renders an inactive Sun chip when the new props are omitted", () => {
    const html = renderToStaticMarkup(createElement(RhinoStatusBar, statusBarProps()));
    const match = /<button[^>]*data-testid="status-sun-study"[^>]*>/.exec(html);
    expect(match?.[0] ?? "").toContain('aria-pressed="false"');
    expect(match?.[0] ?? "").toContain('data-sun-study-open="false"');
  });
});

/* ------------------------------------------------------------------ */
/* App wiring (source-level regression guards)                         */
/* ------------------------------------------------------------------ */

describe("App Sun Study wiring", () => {
  const appSource: string = rawAppSource;

  it("lazy-imports SunStudyPanel as its own chunk", () => {
    expect(appSource).toContain('lazy(() => import("./components/SunStudyPanel"))');
    expect(appSource).not.toContain('import SunStudyPanel from "./components/SunStudyPanel"');
  });

  it("intercepts Sun/SunStudy before the first lazy gap-fill delegation", async () => {
    for (const name of ["Sun", "SunStudy"]) expect(await probeWorkspaceCommand(name)).toEqual([name]);
  });

  it("handles SunOn/SunOff before catalog resolution in the raw entry point", async () => {
    for (const token of ["SunOn", "SunOff"]) {
      expect(await submitNamedTool(token)).toEqual(["sun:"+token, "command:"+token, "last:Sun"]);
    }
    expect(await submitNamedTool("UnknownSun")).toEqual(["catalog:UnknownSun"]);
  });

  it("syncs panel changes into rhinoOptions.render elevation/azimuth/shadows", () => {
    expect(appSource).toContain("sunElevationDeg: pos.altitudeDeg");
    expect(appSource).toContain("sunAzimuthDeg");
    expect(appSource).toContain("shadowsEnabled: canonical.shadows");
    expect(appSource).toContain("handleSunStudyChange");
  });

  it("logs solar altitude and azimuth for the Sun command", () => {
    expect(appSource).toContain("Sun Study ${open ? \"on\" : \"off\"}");
    expect(appSource).toContain("altitude ${pos.altitudeDeg.toFixed(1)}°");
    expect(appSource).toContain("azimuth ${sunAzimuthDeg.toFixed(1)}°");
  });

  it("renders the panel from sunStudyOpen state and passes the chip props", () => {
    expect(appSource).toContain("{sunStudyOpen && (");
    expect(appSource).toContain("<SunStudyPanel");
    expect(appSource).toContain("onToggleSunStudy={() => runCommand(\"Sun\")}");
    expect(appSource).toContain("sunStudyOpen={sunStudyOpen}");
  });
});
