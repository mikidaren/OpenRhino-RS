import {
  zipSync,
  strToU8,
  zlibSync,
} from "three/examples/jsm/libs/fflate.module.js";
export function archive(pages: { no: string; svg: string }[]) {
  const files: Record<string, Uint8Array> = {};
  const list = Array.isArray(pages) ? pages : [];
  list.forEach(({ no, svg }, i) => {
    const raw = typeof no === "string" ? no : "";
    const safe = raw.replace(/[^\p{L}\p{N}_-]+/gu, "_").slice(0, 80) || "page";
    files[String(i + 1).padStart(3, "0") + "-" + safe + ".svg"] = strToU8(
      typeof svg === "string" ? svg : "",
    );
  });
  return zipSync(files, { mtime: new Date(2000, 0, 1) });
}
export class Pdf {
  private objects: Blob[] = [new Blob(), new Blob()];
  add(data: string | Blob) {
    this.objects.push(new Blob([data]));
    return this.objects.length;
  }
  stream(dict: string, bytes: string | Uint8Array) {
    const data = typeof bytes === "string" ? zlibSync(strToU8(bytes)) : bytes;
    if (!Number.isFinite(data.length) || data.length < 0)
      throw Error("pdf stream length");
    return this.add(
      new Blob([
        "<< " +
          dict +
          (typeof bytes === "string" ? " /Filter /FlateDecode" : "") +
          " /Length " +
          data.length +
          " >>\nstream\n",
        new Uint8Array(data),
        "\nendstream",
      ]),
    );
  }
  finish(pages: number[]) {
    if (
      !Array.isArray(pages) ||
      pages.length === 0 ||
      pages.some(
        (p) =>
          !Number.isInteger(p) || p < 1 || p > this.objects.length,
      )
    )
      throw Error("pdf pages");
    this.objects[0] = new Blob(["<< /Type /Catalog /Pages 2 0 R >>"]);
    this.objects[1] = new Blob([
      "<< /Type /Pages /Count " +
        pages.length +
        " /Kids [" +
        pages.map((p) => p + " 0 R").join(" ") +
        "] >>",
    ]);
    const chunks = [new Blob(["%PDF-1.7\n%âãÏÓ\n"])];
    let offset = chunks[0].size;
    const table = ["0000000000 65535 f "];
    this.objects.forEach((obj, i) => {
      table.push(String(offset).padStart(10, "0") + " 00000 n ");
      const part = new Blob([i + 1 + " 0 obj\n", obj, "\nendobj\n"]);
      chunks.push(part);
      offset += part.size;
    });
    return new Blob(
      [
        ...chunks,
        "xref\n0 " +
          table.length +
          "\n" +
          table.join("\n") +
          "\ntrailer\n<< /Size " +
          table.length +
          " /Root 1 0 R >>\nstartxref\n" +
          offset +
          "\n%%EOF\n",
      ],
      { type: "application/pdf" },
    );
  }
}
