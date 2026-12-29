export type Solar = {
  latitude: number;
  longitude: number;
  utc: number;
  north: number; // clockwise from model +Y
  date: string;
  minutes: number;
};

const rad = Math.PI / 180;
const sin = (d: number) => Math.sin(d * rad);
const cos = (d: number) => Math.cos(d * rad);
const wrap = (d: number) => ((d % 360) + 360) % 360;

// NOAA solar coordinates, evaluated at the specified civil instant. No atmospheric refraction.
function orbit(ms: number) {
  const t = (ms / 86400000 - 10957.5) / 36525;
  const l = wrap(280.46646 + t * (36000.76983 + 0.0003032 * t));
  const m = 357.52911 + t * (35999.05029 - 0.0001537 * t);
  const e = 0.016708634 - t * (0.000042037 + 0.0000001267 * t);
  const center =
    sin(m) * (1.914602 - t * (0.004817 + t * 0.000014)) +
    sin(2 * m) * (0.019993 - 0.000101 * t) +
    0.000289 * sin(3 * m);
  const node = 125.04 - 1934.136 * t;
  const longitude = wrap(l + center - 0.00569 - 0.00478 * sin(node));
  const tilt =
    23 + (26 + (21.448 - t * (46.815 + t * (0.00059 - t * 0.001813))) / 60) / 60 + 0.00256 * cos(node);
  const y = Math.tan((tilt * rad) / 2) ** 2;
  const equation =
    (4 / rad) *
    (y * sin(2 * l) -
      2 * e * sin(m) +
      4 * e * y * sin(m) * cos(2 * l) -
      0.5 * y * y * sin(4 * l) -
      1.25 * e * e * sin(2 * m));
  return { longitude, equation, declination: Math.asin(sin(tilt) * sin(longitude)) / rad };
}

export function seasonDate(year: number, quarter: number, utc: number) {
  let ms = Date.UTC(year, 2 + quarter * 3, 21);
  // Invert apparent ecliptic longitude at 0°, 90°, 180° and 270°.
  for (let i = 0; i < 4; i++)
    ms += (((wrap(quarter * 90 - orbit(ms).longitude + 180) - 180) * 365.2422) / 360) * 86400000;
  return new Date(ms + utc * 3600000).toISOString().slice(0, 10);
}

export function position(s: Solar) {
  const minutes = s.minutes - 60 * s.utc;
  const { equation, declination: dec } = orbit(Date.parse(s.date) + minutes * 60000);
  const hour = (minutes + equation) / 4 + s.longitude - 180;
  const east = -cos(dec) * sin(hour);
  const north = cos(s.latitude) * sin(dec) - sin(s.latitude) * cos(dec) * cos(hour);
  const up = sin(s.latitude) * sin(dec) + cos(s.latitude) * cos(dec) * cos(hour);
  const altitude = Math.atan2(up, Math.hypot(east, north)) / rad;
  const bearing = wrap(Math.atan2(east, north) / rad);
  return { bearing, altitude, azimuth: wrap(270 - bearing - s.north) - 180 };
}

export function clock(minutes: number) {
  return [Math.floor(minutes / 60), minutes % 60].map((v) => String(v).padStart(2, "0")).join(":");
}

export function solarAngles(s: Solar) {
  const { altitude, azimuth } = position(s);
  return { altitude, azimuth };
}
