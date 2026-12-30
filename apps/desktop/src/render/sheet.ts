export type Layout = "2x2" | "3x2" | "strip";
export type Tile = { png: Blob; title: string; caption: string };

// Fit each image inside its cell, including portrait cameras. Expand rows
// for larger selections so a board never silently drops the last scenes.
export function grid(count: number, format: Layout, aspect: number) {
  const safeCount = Number.isFinite(count) && count > 0 ? count : 1;
  const columns = format === "strip" ? safeCount : format === "2x2" ? 2 : 3;
  const safeColumns = Number.isFinite(columns) && columns > 0 ? columns : 1;
  const rows = Math.ceil(safeCount / safeColumns);
  const safeRows = Number.isFinite(rows) && rows >= 0 ? rows : 1;
  const width = safeColumns * 1800 + (safeColumns + 1) * 64;
  const safeAspect = Number.isFinite(aspect) && aspect > 0 ? aspect : 1;
  const image = Math.round(1800 / safeAspect);
  const safeImage = Number.isFinite(image) && image > 0 ? image : 1800;
  const height = safeRows * (safeImage + 150) + (safeRows + 1) * 64;
  const safeWidth = width > 0 ? width : 1;
  const safeHeight = height > 0 ? height : 1;
  const scale = Math.min(1, 12000 / Math.max(safeWidth, safeHeight), Math.sqrt(36e6 / (safeWidth * safeHeight)));
  const safeScale = Number.isFinite(scale) && scale > 0 ? scale : 1;
  return { columns: safeColumns, rows: safeRows, width: Math.ceil(safeWidth * safeScale), height: Math.ceil(safeHeight * safeScale), image: safeImage, scale: safeScale };
}

export async function contactSheet(tiles: Tile[], layout: Layout, signal: AbortSignal) {
  if (!Array.isArray(tiles) || tiles.length === 0) throw new Error("Contact sheet requires at least one tile.");
  const first = await createImageBitmap(tiles[0].png);
  const g = grid(tiles.length, layout, first.width / first.height);
  first.close();
  const page = document.createElement("canvas");
  page.width = g.width;
  page.height = g.height;
  const ctx = page.getContext("2d")!;
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, g.width, g.height);
  ctx.scale(g.scale, g.scale);
  ctx.imageSmoothingQuality = "high";
  const face = 'system-ui, "Microsoft YaHei", "Noto Sans CJK SC", sans-serif';
  await document.fonts.ready;
  for (const [i, tile] of tiles.entries()) {
    signal.throwIfAborted();
    const x = 64 + (i % g.columns) * 1864;
    const y = 64 + Math.floor(i / g.columns) * (g.image + 214);
    const img = await createImageBitmap(tile.png);
    const fit = Math.min(1800 / img.width, g.image / img.height);
    const w = fit * img.width,
      h = fit * img.height;
    ctx.drawImage(img, x + (1800 - w) / 2, y + (g.image - h) / 2, w, h);
    img.close();
    const bottom = y + g.image;
    ctx.fillStyle = "#22272b";
    ctx.font = "500 48px " + face;
    ctx.fillText(String(i + 1).padStart(2, "0") + "   " + tile.title, x, bottom + 68, 1800);
    ctx.fillStyle = "#55616a";
    ctx.font = "38px " + face;
    ctx.fillText(tile.caption, x, bottom + 130, 1800);
  }
  signal.throwIfAborted();
  return new Promise<Blob>((resolve, reject) =>
    page.toBlob((blob) => (blob ? resolve(blob) : reject(Error("PNG")))),
  );
}
