type HeaderEntry = { code: number; value: string };

function uniqueHeaderScalar(header: HeaderEntry[], name: string, code: number): string {
  const isName = (t: HeaderEntry) => t.code === 9 && t.value.toUpperCase() === name;
  const i = header.findIndex(isName);
  if (i < 0 || header.filter(isName).length !== 1 || header[i + 1]?.code !== code ||
      (header[i + 2] && header[i + 2].code !== 9)) return "";
  return header[i + 1].value.toUpperCase();
}

// Never select an encoding from file contents alone.
export function requireGbkHeader(header: HeaderEntry[]) {
  if (uniqueHeaderScalar(header, "$DWGCODEPAGE", 3) !== "ANSI_936" ||
      !/^AC(?:1009|1012|1014|1015|1018)$/.test(uniqueHeaderScalar(header, "$ACADVER", 1))) {
    throw Error("UNSUPPORTED_CODEPAGE");
  }
}

// DXF 2007+ writes strings as UTF-8. Its legacy ANSI codepage may describe
// the drafting system, not the bytes. The caller must already have decoded UTF-8 strictly.
export function requireUtf8FormatWithAnsiTag(header: HeaderEntry[]) {
  if (!/^AC(?:1021|1024|1027|1032)$/.test(uniqueHeaderScalar(header, "$ACADVER", 1)) ||
      !/^ANSI_\d{3,5}$/.test(uniqueHeaderScalar(header, "$DWGCODEPAGE", 3))) {
    throw Error("UNSUPPORTED_CODEPAGE");
  }
}

export function decodeGbkEvidence(bytes: Uint8Array) {
  let text: string;
  try {
    text = new TextDecoder("gbk", { fatal: true }).decode(bytes);
  } catch {
    throw Error("INVALID_GBK");
  }
  // Some decoder tables map unassigned byte pairs to private-use glyphs.
  if (/[\ue000-\uf8ff\ufffd]/.test(text)) throw Error("INVALID_GBK");
  return text;
}

// Only inspect the original bytes of values the caller will receive. CR/LF
// cannot occur inside GBK pairs, so these line numbers match tokenizeDxf.
export function checkGbkFields(bytes: Uint8Array, lines: ReadonlySet<number>) {
  if (!lines.size) return;
  let line = 1, checked = 0;
  for (let start = 0; start < bytes.length; line++) {
    let end = start;
    while (end < bytes.length && bytes[end] !== 10 && bytes[end] !== 13) end++;
    if (lines.has(line)) {
      rejectAmbiguous(bytes.subarray(start, end));
      checked++;
      if (checked === lines.size) return;
    }
    start = end + (bytes[end] === 13 && bytes[end + 1] === 10 ? 2 : 1);
  }
  throw Error("INVALID_GBK");
}

function rejectAmbiguous(bytes: Uint8Array) {
  // Reject a complete non-ASCII run that is also valid UTF-8, or a UTF-8
  // CJK pair embedded at a GBK character boundary. Conservative, not proof
  // against all mixed text: some legitimate GBK strings will also be refused.
  const utf8 = new TextDecoder("utf-8", { fatal: true });
  const trail = (b: number) => b >= 0x80 && b <= 0xbf;
  const cjk = (i: number) => bytes[i] >= 0xe4 && bytes[i] <= 0xe9 && trail(bytes[i + 1]) && trail(bytes[i + 2]);
  for (let i = 0; i < bytes.length;) {
    if (bytes[i] < 0x80) { i++; continue; }
    const start = i;
    while (i < bytes.length && bytes[i] >= 0x80) {
      if (cjk(i) && cjk(i + 3)) throw Error("AMBIGUOUS_ENCODING");
      i += bytes[i] === 0x80 ? 1 : 2; // CP936 Euro sign or a validated double-byte character
    }
    if (bytes[start] < 0xc2 || bytes[start] > 0xf4 || !trail(bytes[start + 1])) continue;
    try {
      utf8.decode(bytes.subarray(start, i));
    } catch {
      continue;
    }
    throw Error("AMBIGUOUS_ENCODING");
  }
}
