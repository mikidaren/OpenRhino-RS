export const neutral = { kelvin: 6500, contrast: 100, saturation: 100, distance: 100, density: 0, sun: 100 };
export type Atmosphere = typeof neutral & { highlights?: number; edgeBevelMm?: number };
export const controls = [
  ["kelvin", "白平衡 K", "White balance K", 2800, 10000, 50],
  ["contrast", "对比度 %", "Contrast %", 50, 150, 1],
  ["saturation", "饱和度 %", "Saturation %", 0, 180, 1],
  ["sun", "直射光 %", "Direct sun %", 0, 150, 1],
  ["distance", "雾距 m", "Fog distance m", 1, 1000, 1],
  ["density", "雾浓度 %", "Fog density %", 0, 100, 1],
] as const;
export type Lighting = {
  sky: string;
  altitude: number;
  azimuth: number;
  ev: number;
  atmosphere: Atmosphere;
};
export const presets: (Lighting & { name: [string, string] })[] = [
  {
    name: ["清晨暖光", "Warm morning"],
    sky: "kloppenheim_06",
    altitude: 15,
    azimuth: 55,
    ev: -0.6,
    atmosphere: { kelvin: 7600, contrast: 95, saturation: 95, sun: 90, distance: 120, density: 22 },
  },
  {
    name: ["正午晴空", "Clear noon"],
    sky: "kloppenheim_06",
    altitude: 72,
    azimuth: -125,
    ev: -0.9,
    atmosphere: { kelvin: 6300, contrast: 106, saturation: 105, sun: 120, distance: 250, density: 6 },
  },
  {
    name: ["黄金黄昏", "Golden hour"],
    sky: "venice_sunset",
    altitude: 7,
    azimuth: -38,
    ev: -1.1,
    atmosphere: { kelvin: 7450, contrast: 102, saturation: 90, sun: 82, distance: 140, density: 18 },
  },
  {
    name: ["阴天柔光", "Overcast"],
    sky: "kloofendal_overcast_puresky",
    altitude: 42,
    azimuth: -90,
    ev: -0.1,
    atmosphere: { kelvin: 6100, contrast: 92, saturation: 80, sun: 0, distance: 110, density: 20 },
  },
  {
    name: ["室内棚拍", "Studio"],
    sky: "studio_small_08",
    altitude: 45,
    azimuth: -45,
    ev: 0.4,
    atmosphere: { kelvin: 6500, contrast: 100, saturation: 94, sun: 0, distance: 100, density: 0 },
  },
  {
    name: ["蓝调夜景", "Blue hour"],
    sky: "qwantani_dusk_1_puresky",
    altitude: 3,
    azimuth: -130,
    ev: -2.5,
    atmosphere: { kelvin: 4150, contrast: 102, saturation: 79, sun: 0, distance: 80, density: 18 },
  },
  {
    name: ["晴朗午后", "Soft afternoon"],
    sky: "kloppenheim_03_puresky",
    altitude: 38,
    azimuth: -55,
    ev: -0.6,
    atmosphere: { kelvin: 6750, contrast: 98, saturation: 95, sun: 70, distance: 180, density: 10 },
  },
];

export function validAtmosphere(value: Atmosphere) {
  if (!value || typeof value !== "object") return false;
  if (!controls.every(
    ([key, , , min, max]) => Number.isFinite(value[key]) && value[key] >= min && value[key] <= max,
  )) return false;
  if (value.highlights !== undefined && !Number.isFinite(value.highlights)) return false;
  if (value.edgeBevelMm !== undefined && !Number.isFinite(value.edgeBevelMm)) return false;
  return true;
}

// A camera white-balance adjustment around D65. Normalize luminance so the
// exposure slider stays independent. Fog distance is in project metres.
export function coefficients(a: Atmosphere, metres: number) {
  const kelvin = Number.isFinite(a?.kelvin) ? a.kelvin : 6500;
  const safeKelvin = Math.min(10000, Math.max(2800, kelvin === 0 ? 6500 : kelvin));
  const shift = 1e6 * (1 / 6500 - 1 / safeKelvin);
  const r = Math.exp(0.005 * shift),
    b = Math.exp(-0.007 * shift);
  const y = 0.2126 * r + 0.7152 + 0.0722 * b;
  const safeY = y === 0 ? 1 : y;
  const sun = Number.isFinite(a?.sun) ? a.sun : 100;
  const contrast = Number.isFinite(a?.contrast) ? a.contrast : 100;
  const saturation = Number.isFinite(a?.saturation) ? a.saturation : 100;
  const distance = Number.isFinite(a?.distance) && a.distance !== 0 ? a.distance : 100;
  const safeDistance = Math.min(1000, Math.max(1, distance));
  const density = Number.isFinite(a?.density) ? a.density : 0;
  const safeMetres = Number.isFinite(metres) ? metres : 0;
  const highlights = typeof a?.highlights === "number" && Number.isFinite(a.highlights) ? [a.highlights / 100] : [];
  return new Float32Array([
    r / safeY,
    1 / safeY,
    b / safeY,
    sun / 100,
    contrast / 100,
    saturation / 100,
    safeMetres / safeDistance,
    density / 100,
    ...highlights,
  ]);
}
