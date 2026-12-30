// Operational UTCI polynomial, Bröde et al. 2012, doi:10.1007/s00484-011-0454-1.
// All 210 numerical coefficients cross-checked against thermofeel 2.3.0 and pythermalcomfort 4.9.1.
import { coefficients } from "./utciCoefficients";

export const stressLabels = ["极端冷应激", "很强冷应激", "强冷应激", "中度冷应激", "轻度冷应激",
  "无热应激", "中度热应激", "强热应激", "很强热应激", "极端热应激"] as const;

// Assign exact cutoffs to the milder class, before rounding.
export function stressClass(celsius: number) {
  if (!Number.isFinite(celsius)) throw new Error("Invalid UTCI");
  if (celsius < -40) return 0;
  if (celsius < -27) return 1;
  if (celsius < -13) return 2;
  if (celsius < 0) return 3;
  if (celsius < 9) return 4;
  if (celsius <= 26) return 5;
  if (celsius <= 32) return 6;
  if (celsius <= 38) return 7;
  if (celsius <= 46) return 8;
  return 9;
}

// Hardy ITS-90 saturation over liquid water, Pa converted to kPa.
export function vapourKpa(airC: number, rhPercent: number) {
  const t = airC + 273.15;
  const logPa = 2.7150305 * Math.log(t) - 2836.5744 / (t*t) - 6028.076559 / t + 19.54263612
    + t * (-0.02737830188 + t * (1.6261698e-5 + t * (7.0229056e-10 - t * 1.8680009e-13)));
  return Math.exp(logPa) * rhPercent / 100000;
}

/** One weather observation, many BVH receivers. Never clamp or extrapolate. */
export function utciAt(airC: number, wind10: number, rhPercent: number) {
  if (![airC, wind10, rhPercent].every(Number.isFinite) || airC < -50 || airC > 50 ||
      wind10 < 0.5 || wind10 > 17 || rhPercent < 0 || rhPercent > 100) {
    throw new Error("UTCI 适用范围为气温 −50 至 50 °C、10 m 风速 0.5 至 17 m/s、相对湿度 0 至 100%");
  }
  const pressure = vapourKpa(airC, rhPercent);
  if (pressure > 5) throw new Error("UTCI 水汽压超过 5 kPa");
  // Collapse the weather dimensions once. Horner evaluation per probe is degree six.
  const terms = new Float64Array(7);
  let i = 0;
  for (let a = 0; a <= 6; a++) {
    for (let v = 0; v <= 6 - a; v++) {
      const factor = airC ** a * wind10 ** v;
      for (let d = 0; d <= 6 - a - v; d++) {
        for (let p = 0; p <= 6 - a - v - d; p++) {
          terms[d] += coefficients[i++] * factor * pressure ** p;
        }
      }
    }
  }
  return (mrt: number) => {
    const delta = mrt - airC;
    if (!Number.isFinite(delta) || delta < -30 || delta > 70) return null;
    let value = terms[6];
    for (let j = 5; j >= 0; j--) value = value * delta + terms[j];
    return value;
  };
}
