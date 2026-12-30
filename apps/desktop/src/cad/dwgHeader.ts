// Six-byte DWG signature classification only. Geometry decoding belongs to the import path.
export interface DwgHeaderInfo {
  isDwg: boolean;
  versionCode: string;
  releaseName: string;
  hintEn: string;
  hintZh: string;
}

interface DwgRelease {
  name: string;
  en: string;
  zh: string;
}

const DWG_VERSIONS: Record<string, DwgRelease> = {
  AC1006: { name: "AutoCAD R10", en: "AutoCAD Release 10 (1988)", zh: "AutoCAD R10（1988）" },
  AC1009: { name: "AutoCAD R12", en: "AutoCAD Release 12 (1992)", zh: "AutoCAD R12（1992）" },
  AC1012: { name: "AutoCAD R13", en: "AutoCAD Release 13 (1994)", zh: "AutoCAD R13（1994）" },
  AC1014: { name: "AutoCAD R14", en: "AutoCAD Release 14 (1997)", zh: "AutoCAD R14（1997）" },
  AC1015: { name: "AutoCAD 2000", en: "AutoCAD 2000 / 2000i / 2002", zh: "AutoCAD 2000 / 2000i / 2002" },
  AC1018: { name: "AutoCAD 2004", en: "AutoCAD 2004 / 2005 / 2006", zh: "AutoCAD 2004 / 2005 / 2006" },
  AC1021: { name: "AutoCAD 2007", en: "AutoCAD 2007 / 2008 / 2009", zh: "AutoCAD 2007 / 2008 / 2009" },
  AC1024: { name: "AutoCAD 2010", en: "AutoCAD 2010 / 2011 / 2012", zh: "AutoCAD 2010 / 2011 / 2012" },
  AC1027: { name: "AutoCAD 2013", en: "AutoCAD 2013 / 2014 / 2015 / 2016", zh: "AutoCAD 2013 / 2014 / 2015 / 2016" },
  AC1032: { name: "AutoCAD 2018", en: "AutoCAD 2018 / 2019 / 2020 / 2021 / 2022 / 2023 / 2024 / 2025 / 2026", zh: "AutoCAD 2018–2026" },
};

function dwgSignature(bytes: Uint8Array | ArrayBuffer | number[] | null | undefined): string {
  if (!bytes) return "";
  const arr: Uint8Array | number[] = bytes instanceof Uint8Array ? bytes : bytes instanceof ArrayBuffer ? new Uint8Array(bytes) : Array.isArray(bytes) ? bytes : [];
  let s = "";
  const n = Math.min(6, (arr as { length?: number }).length ?? 0);
  for (let i = 0; i < n; i++) {
    const b = (arr as number[])[i];
    if (typeof b !== "number") return "";
    s += String.fromCharCode(b & 0xff);
  }
  return s;
}

export function inspectDwgBytes(bytes: Uint8Array | ArrayBuffer | number[] | null | undefined): DwgHeaderInfo {
  if (!bytes) {
    return {
      isDwg: false,
      versionCode: "",
      releaseName: "Unknown DWG",
      hintEn: "Unrecognized or non-DWG file signature.",
      hintZh: "无法识别的 DWG 签名或非 DWG 文件。",
    };
  }
  const sig = dwgSignature(bytes).toUpperCase();
  const versionCode = DWG_VERSIONS[sig] ? sig : "";
  const release = versionCode ? DWG_VERSIONS[versionCode] : undefined;
  return {
    isDwg: !!versionCode,
    versionCode,
    releaseName: release ? release.name : "Unknown DWG",
    hintEn: release ? release.en : "Unrecognized or non-DWG file signature.",
    hintZh: release ? release.zh : "无法识别的 DWG 签名或非 DWG 文件。",
  };
}

export function isBinaryDwg(bytes: Uint8Array | ArrayBuffer | number[] | null | undefined): boolean {
  return inspectDwgBytes(bytes).isDwg;
}
