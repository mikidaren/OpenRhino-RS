import { PAPER_SIZES_MM, type PaperSize } from "./drafting";

const marker = "data-tomo-layout-print";
const selector = `body > [${marker}]`;

export function layoutPrintCss(paperSize: PaperSize): string {
  const {width, height} = PAPER_SIZES_MM[paperSize] ?? PAPER_SIZES_MM.A4;
  return `
${selector} { display: none !important; }
@media print {
  @page { size: ${width}mm ${height}mm; margin: 0; }
  html, body { margin: 0 !important; padding: 0 !important; width: auto !important; height: auto !important; overflow: visible !important; background: white !important; }
  body > :not([${marker}]) { display: none !important; }
  ${selector} { display: block !important; width: ${width}mm; margin: 0; padding: 0; }
  ${selector} > img { display: block; width: 100%; height: auto; }
}`;
}

const activePrint = new WeakMap<Window, () => void>();

/** Use the same trusted, XML-escaped SVG as Export SVG. The browser's print
 * dialog sees a sheet, not the editor. Keep screen state and model unchanged. */
export function clearLayoutPrint(view: Window = window): void {
  activePrint.get(view)?.();
}

export async function printLayoutSvg(paperSize: PaperSize, svg: string, view: Window = window): Promise<void> {
  clearLayoutPrint(view);
  const doc = view.document;
  const style = doc.createElement("style");
  style.textContent = layoutPrintCss(paperSize);
  const sheet = doc.createElement("div");
  sheet.setAttribute(marker, "");
  const image = doc.createElement("img");
  image.alt = "";
  const url = URL.createObjectURL(new Blob([svg], { type:"image/svg+xml" }));
  image.src = url;
  sheet.appendChild(image);
  function cleanup() {
    view.removeEventListener("afterprint", cleanup);
    style.remove();
    sheet.remove();
    URL.revokeObjectURL(url);
    if (activePrint.get(view) === cleanup) activePrint.delete(view);
  }
  activePrint.set(view, cleanup);
  view.addEventListener("afterprint", cleanup, { once: true });
  doc.head.appendChild(style);
  doc.body.appendChild(sheet);
  try {
    await image.decode();
    if (activePrint.get(view) === cleanup) view.print();
  } catch (error) {
    if (activePrint.get(view) !== cleanup) return;
    cleanup();
    throw error;
  }
}
