/*
 * Wave Q-20B: pure astronomical solar engine for the Rhino 9 Sun & Shadow
 * Study panel — the TypeScript twin of Rust
 * `tomo_geom::solar_and_data_v9::compute_solar_position` (Spec A).
 *
 * Formula (identical in both implementations):
 *   day-of-year n (1..=365, non-leap cumulative months)
 *   declination  delta = 23.44 * sin((360/365) * (n - 81))          [deg]
 *   hour angle   H     = 15 * (solarHour - 12)                      [deg]
 *   altitude     sin(alpha) = sin(phi)*sin(delta) + cos(phi)*cos(delta)*cos(H)
 *   azimuth      A = atan2(East, North) in [0, 360), clockwise from North
 *                with East  = -cos(delta) * sin(H)
 *                     North = sin(delta)*cos(phi) - cos(delta)*cos(H)*sin(phi)
 *   sun_dir      az = A + northAngleDeg, alt = alpha:
 *                (cos(alt)*sin(az), cos(alt)*cos(az), sin(alt))  (+Y=North, +X=East, +Z=Up)
 *   sunrise/sunset from cos(H0) = -tan(phi)*tan(delta), clamped to [-1, 1]
 *                (polar day -> 0..24, polar night -> 12..12, daylight 0).
 *
 * No DOM / React / Three.js imports: safe to statically import from App.tsx
 * while the panel component itself stays a lazy chunk.
 */

export interface SunSitePreset {
  /** English city name, e.g. "Beijing". */
  name: string;
  /** Same as `name` (alias kept for callers that probe `.city`). */
  city: string;
  /** Chinese city name. */
  nameZh: string;
  /** Latitude in degrees north (negative = south). */
  latitudeDeg: number;
  /** Longitude in degrees east (negative = west). */
  longitudeDeg: number;
  /** Alias of `latitudeDeg`. */
  latitude: number;
  /** Alias of `latitudeDeg`. */
  lat: number;
}

/** The 8 spec site presets (latitudes exactly as mandated by Spec B §2). */
export const SUN_SITE_PRESETS: SunSitePreset[] = [
  { name: "Beijing", city: "Beijing", nameZh: "北京", latitudeDeg: 39.9, latitude: 39.9, lat: 39.9, longitudeDeg: 116.4074 },
  { name: "Harbin", city: "Harbin", nameZh: "哈尔滨", latitudeDeg: 45.8, latitude: 45.8, lat: 45.8, longitudeDeg: 126.535 },
  { name: "Shanghai", city: "Shanghai", nameZh: "上海", latitudeDeg: 31.23, latitude: 31.23, lat: 31.23, longitudeDeg: 121.4737 },
  { name: "Marseille", city: "Marseille", nameZh: "马赛", latitudeDeg: 43.3, latitude: 43.3, lat: 43.3, longitudeDeg: 5.3698 },
  { name: "Al Ain", city: "Al Ain", nameZh: "艾因", latitudeDeg: 24.21, latitude: 24.21, lat: 24.21, longitudeDeg: 55.7447 },
  { name: "Tokyo", city: "Tokyo", nameZh: "东京", latitudeDeg: 35.68, latitude: 35.68, lat: 35.68, longitudeDeg: 139.6917 },
  { name: "London", city: "London", nameZh: "伦敦", latitudeDeg: 51.51, latitude: 51.51, lat: 51.51, longitudeDeg: -0.1276 },
  { name: "New York", city: "New York", nameZh: "纽约", latitudeDeg: 40.71, latitude: 40.71, lat: 40.71, longitudeDeg: -74.006 },
];

export type SunStudyState = {
  /** Latitude in degrees [-90, 90]. */
  latitudeDeg: number;
  /** Alias of `latitudeDeg`, kept in sync by `createSunStudyState`. */
  latitude: number;
  /** Geographic longitude in degrees [-180, 180]. Solar hours are local apparent solar time. */
  longitudeDeg: number;
  /** Month 1..12. */
  month: number;
  /** Day of month 1..31 (clamped to the month length). */
  day: number;
  /** Solar time in hours (00:00–24:00). */
  solarHour: number;
  /** Alias of `solarHour`, kept in sync by `createSunStudyState`. */
  hour: number;
  /** North angle in degrees 0..360 (model north rotation). */
  northAngleDeg: number;
  /** Alias of `northAngleDeg`, kept in sync by `createSunStudyState`. */
  northAngle: number;
  /** Whether viewport shadows are enabled. */
  shadows: boolean;
  /** Selected preset city name, or "" for a custom site. */
  city: string;
};

const DEFAULT_LATITUDE_DEG = 39.9; // Beijing
const DEFAULT_MONTH = 6;
const DEFAULT_DAY = 21;
const DEFAULT_SOLAR_HOUR = 12;

function finiteOr(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function clamp(value: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, value));
}

const DAYS_BEFORE_MONTH = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
const DAYS_IN_MONTH = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/** Non-leap days in `month` (1..12, clamped). */
export function daysInMonth(month: number): number {
  const m = clamp(Math.trunc(finiteOr(month, 1)), 1, 12);
  return DAYS_IN_MONTH[m - 1] ?? 31;
}

/** Day of year 1..=365 for a (month, day) pair, both clamped to a non-leap year. */
export function dayOfYear(month: number, day: number): number {
  const m = clamp(Math.trunc(finiteOr(month, 1)), 1, 12);
  const d = clamp(Math.trunc(finiteOr(day, 1)), 1, daysInMonth(m));
  return (DAYS_BEFORE_MONTH[m - 1] ?? 0) + d;
}

/**
 * Build a canonical `SunStudyState` from any partial / alias-shaped input.
 * Canonical fields win; `latitude` / `hour` / `northAngle` are accepted as
 * aliases, and the result always carries both spellings in sync.
 */
export function createSunStudyState(
  partial: Partial<SunStudyState> & Record<string, unknown> = {},
): SunStudyState {
  const safe = partial && typeof partial === "object" ? partial : {};
  const read = (...keys: string[]): unknown => {
    for (const key of keys) {
      if (Object.prototype.hasOwnProperty.call(safe, key) && safe[key] !== undefined) return safe[key];
    }
    return undefined;
  };
  const latitudeDeg = clamp(
    finiteOr(read("latitudeDeg", "latitude", "lat"), DEFAULT_LATITUDE_DEG),
    -90,
    90,
  );
  const month = clamp(Math.trunc(finiteOr(read("month"), DEFAULT_MONTH)), 1, 12);
  const day = clamp(Math.trunc(finiteOr(read("day"), DEFAULT_DAY)), 1, daysInMonth(month));
  const solarHour = clamp(finiteOr(read("solarHour", "hour"), DEFAULT_SOLAR_HOUR), 0, 24);
  const northAngleDeg = ((finiteOr(read("northAngleDeg", "northAngle"), 0) % 360) + 360) % 360;
  const shadowsRaw = read("shadows", "shadowsEnabled");
  const shadows = shadowsRaw === undefined ? true : Boolean(shadowsRaw);
  const cityRaw = read("city", "cityName", "name");
  // An explicitly selected Custom site is not a missing city.
  const city = typeof cityRaw === "string"
    ? cityRaw
    : SUN_SITE_PRESETS.find((p) => Math.abs(p.latitudeDeg - latitudeDeg) < 1e-9)?.name ?? "";
  // Legacy saved named sites predate longitude. Custom legacy sites have no
  // known longitude, so use the neutral meridian until explicitly edited.
  const longitudeDeg = clamp(
    finiteOr(read("longitudeDeg", "longitude", "lon"), sunSitePresetByName(city)?.longitudeDeg ?? 0),
    -180,
    180,
  );
  return {
    latitudeDeg,
    latitude: latitudeDeg,
    longitudeDeg,
    month,
    day,
    solarHour,
    hour: solarHour,
    northAngleDeg,
    northAngle: northAngleDeg,
    shadows,
    city,
  };
}

/** Default state: Beijing (39.90°), Jun 21, solar noon, north = +Y, shadows on. */
export const DEFAULT_SUN_STUDY_STATE: SunStudyState = createSunStudyState();

/** Patch a state, re-canonicalising every field (aliases stay in sync). */
export function patchSunStudyState(
  state: SunStudyState,
  patch: Partial<SunStudyState> & Record<string, unknown>,
): SunStudyState {
  const base = state && typeof state === "object" ? state : {};
  const delta = patch && typeof patch === "object" ? patch : {};
  const merged = { ...base, ...delta };
  // Changing preset explicitly selects its longitude, unless provided.
  const preset = typeof delta.city === "string" ? sunSitePresetByName(delta.city) : null;
  if (preset && delta.longitudeDeg === undefined) merged.longitudeDeg = preset.longitudeDeg;
  return createSunStudyState(merged);
}

/** Look up a preset by city name (case-insensitive), or null. */
export function sunSitePresetByName(name: string): SunSitePreset | null {
  if (typeof name !== "string") return null;
  const wanted = name.trim().toLowerCase();
  if (!wanted) return null;
  return SUN_SITE_PRESETS.find((p) => p.name.toLowerCase() === wanted) ?? null;
}

export interface SolarPositionResult {
  /** Solar declination in degrees. */
  declinationDeg: number;
  /** Hour angle in degrees (15° × (solarHour − 12)). */
  hourAngleDeg: number;
  /** Day of year 1..=365 used for the declination. */
  dayOfYear: number;
  /** Solar altitude (elevation) in degrees; negative = below the horizon. */
  altitudeDeg: number;
  /** Alias of `altitudeDeg`. */
  altitude: number;
  /** Solar azimuth in [0, 360): 0=N, 90=E, 180=S, 270=W (before north rotation). */
  azimuthDeg: number;
  /** Alias of `azimuthDeg`. */
  azimuth: number;
  /** Unit vector toward the sun, Rhino Z-up (+Y=North, +X=East, +Z=Up), north-rotated. */
  sunDir: { x: number; y: number; z: number };
  /** Analytical sunrise time in solar hours. */
  sunriseHour: number;
  /** Analytical sunset time in solar hours. */
  sunsetHour: number;
  /** Daylight length in hours (sunset − sunrise). */
  daylightHours: number;
}

const DEG = Math.PI / 180;

/**
 * Compute the solar position for a latitude / date / solar time.
 * Mirrors Rust `compute_solar_position` exactly (see module header).
 * `northAngleDeg` rotates `sunDir` (and only `sunDir`); the returned
 * `azimuthDeg` stays the geographic azimuth in [0, 360).
 */
export function computeSolarPosition(
  latitudeDeg: number,
  month: number,
  day: number,
  solarHour: number,
  northAngleDeg: number,
): SolarPositionResult {
  const phiDeg = clamp(finiteOr(latitudeDeg, 0), -90, 90);
  const n = dayOfYear(month, day);
  const hour = finiteOr(solarHour, 12);
  const north = finiteOr(northAngleDeg, 0);

  const declinationDeg = 23.44 * Math.sin(((360 / 365) * (n - 81)) * DEG);
  const hourAngleDeg = 15 * (hour - 12);

  const phi = phiDeg * DEG;
  const delta = declinationDeg * DEG;
  const hRad = hourAngleDeg * DEG;

  const sinAlt =
    Math.sin(phi) * Math.sin(delta) + Math.cos(phi) * Math.cos(delta) * Math.cos(hRad);
  const altitudeDeg = Math.asin(clamp(sinAlt, -1, 1)) / DEG;

  // ENU components of the unit sun vector before the north rotation.
  const east = -Math.cos(delta) * Math.sin(hRad);
  const northComp =
    Math.sin(delta) * Math.cos(phi) - Math.cos(delta) * Math.cos(hRad) * Math.sin(phi);
  let azimuthDeg = Math.atan2(east, northComp) / DEG;
  azimuthDeg = ((azimuthDeg % 360) + 360) % 360;

  const azRad = (azimuthDeg + north) * DEG;
  const altRad = altitudeDeg * DEG;
  const raw = {
    x: Math.cos(altRad) * Math.sin(azRad),
    y: Math.cos(altRad) * Math.cos(azRad),
    z: Math.sin(altRad),
  };
  const len = Math.hypot(raw.x, raw.y, raw.z);
  const sunDir =
    len > 1e-12
      ? { x: raw.x / len, y: raw.y / len, z: raw.z / len }
      : { x: 0, y: 0, z: 1 };

  const rawCosH0 = -Math.tan(phi) * Math.tan(delta);
  const cosH0 = Number.isFinite(rawCosH0)
    ? clamp(rawCosH0, -1, 1)
    : Math.abs(delta) <= 1e-12
      ? 0
      : Math.sign(phi) * Math.sign(delta) >= 0
        ? -1
        : 1;
  const h0Deg = Math.acos(cosH0) / DEG;
  const sunriseHour = clamp(12 - h0Deg / 15, 0, 24);
  const sunsetHour = clamp(12 + h0Deg / 15, 0, 24);
  const daylightHours = Math.max(0, sunsetHour - sunriseHour);

  return {
    declinationDeg,
    hourAngleDeg,
    dayOfYear: n,
    altitudeDeg,
    altitude: altitudeDeg,
    azimuthDeg,
    azimuth: azimuthDeg,
    sunDir,
    sunriseHour,
    sunsetHour,
    daylightHours,
  };
}

/** Convenience wrapper: position for a whole `SunStudyState`. */
export function solarPositionForState(state: SunStudyState): SolarPositionResult {
  const s = createSunStudyState(state);
  return computeSolarPosition(s.latitudeDeg, s.month, s.day, s.solarHour, s.northAngleDeg);
}

/** Format a solar hour (fractional) as "HH:MM", wrapping into [00:00, 24:00). */
export function formatSolarTime(hour: number): string {
  const safe = Number.isFinite(hour) ? hour : 12;
  const wrapped = ((safe % 24) + 24) % 24;
  const totalMinutes = Math.round(wrapped * 60) % (24 * 60);
  const hh = Math.floor(totalMinutes / 60);
  const mm = totalMinutes % 60;
  return `${String(hh).padStart(2, "0")}:${String(mm).padStart(2, "0")}`;
}

/** Renderer azimuth is counterclockwise from model +X; solar bearing is clockwise from +Y. */
export function solarRenderAzimuth(bearingDeg: number, northAngleDeg: number): number {
  return ((90 - bearingDeg - northAngleDeg) % 360 + 360) % 360;
}
