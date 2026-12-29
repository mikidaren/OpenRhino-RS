import { useRef, useState } from "react";
import { assignPbr, channels, directX, makePbr, type Assignment } from "./pbr";
import type { LibraryTexture } from "./textureLibrary";

async function collect(entry: FileSystemEntry): Promise<File[]> {
  if (entry.isFile) return [await new Promise<File>((ok, fail) => (entry as FileSystemFileEntry).file(ok, fail))];
  const reader = (entry as FileSystemDirectoryEntry).createReader();
  const result: File[] = [];
  for (;;) {
    const batch = await new Promise<FileSystemEntry[]>((ok, fail) => reader.readEntries(ok, fail));
    if (!batch.length) return result;
    for (const child of batch) result.push(...await collect(child));
  }
}

export function PbrImport({ zh, save, report }: {
  zh: boolean;
  save: (tile: LibraryTexture) => Promise<void>;
  report: (s: string) => void;
}) {
  const input = useRef<HTMLInputElement>(null);
  const folder = useRef<HTMLInputElement>(null);
  const [files, list] = useState<File[]>([]);
  const [maps, assign] = useState<Assignment>({});
  const [dx, flip] = useState(false);
  const [busy, loading] = useState(false);
  const tr = (cn: string, en: string) => zh ? cn : en;
  function open(batch: File[]) {
    const images = batch.filter(f => /\.(png|webp|jpe?g)$/i.test(f.name));
    const matched = assignPbr(images);
    list(images);
    assign(matched);
    flip(directX(matched.normal));
    report(images.length ? "" : tr("请选择 PNG、JPG 或 WebP", "Choose PNG, JPEG or WebP"));
  }
  function pick(e: React.ChangeEvent<HTMLInputElement>) {
    open(Array.from(e.target.files ?? []));
    e.target.value = "";
  }
  const labels = zh ? ["底色", "法线", "粗糙度", "金属度", "透明度", "环境遮蔽"] :
    ["Base color", "Normal", "Roughness", "Metallic", "Opacity", "AO"];
  return <div className="fl-pbr" onDragOver={e => e.preventDefault()} onDrop={async e => {
    e.preventDefault();
    e.stopPropagation();
    const entries = Array.from(e.dataTransfer.items, item => item.webkitGetAsEntry()).filter((x): x is FileSystemEntry => !!x);
    const fallback = Array.from(e.dataTransfer.files);
    try { open(entries.length ? (await Promise.all(entries.map(collect))).flat() : fallback); }
    catch (error) { report(String(error)); }
  }}>
    <input hidden ref={input} type="file" multiple accept="image/png,image/jpeg,image/webp" onChange={pick} />
    <input hidden ref={folder} type="file" {...{ webkitdirectory: "" }} onChange={pick} />
    <button type="button" onClick={() => input.current!.click()}>{tr("导入 PBR 套图", "Import PBR set")}</button>
    <button type="button" onClick={() => folder.current!.click()}>{tr("选择文件夹", "Folder")}</button>
    <small>{tr("或拖入一套贴图", "or drop one set here")}</small>
    {files.length > 0 && <form onSubmit={async e => {
      e.preventDefault();
      const values = new FormData(e.currentTarget);
      loading(true);
      try {
        const { tile, skipped } = await makePbr(maps, Number(values.get("width")), Number(values.get("height")), dx);
        await save(tile);
        report(skipped.length ? tr("已忽略无法读取的贴图 ", "Skipped unreadable maps ") + skipped.join(", ") : "");
        list([]);
      } catch (error) { report(String(error)); }
      finally { loading(false); }
    }}>
      {channels.map((key, i) => <label key={key}>{labels[i]}
        <select required={!i} value={maps[key] ? files.indexOf(maps[key]!) : -1}
          onChange={e => {
            const file = files[+e.target.value];
            assign({ ...maps, [key]: file });
            if (key === "normal") flip(directX(file));
          }}>
          <option value="-1">{i ? tr("默认值", "Default") : tr("选择底色", "Select color")}</option>
          {files.map((f, index) => <option key={index} value={index}>{f.name}</option>)}
        </select>
      </label>)}
      <label><input type="checkbox" disabled={!maps.normal} checked={dx} onChange={e => flip(e.target.checked)} />
        {tr("DX 转 GL · 翻转绿色通道", "DX to GL · flip green")}</label>
      <label>{tr("实物尺寸", "Size")}
        <input name="width" aria-label={tr("宽度 m", "Width m")} type="number" min="0.001" required step="any" defaultValue="2" /> ×
        <input name="height" aria-label={tr("高度 m", "Height m")} type="number" min="0.001" required step="any" defaultValue="2" /> m
      </label>
      <small>{tr("缺失通道用默认值。AO 混入底色，透明度按 50% 镂空。", "Missing maps use defaults. AO baked into color, 50% alpha cutout.")}</small>
      <button disabled={busy || !maps.color}>{tr("加入材质库", "Add to library")}</button>
      <button type="button" onClick={() => list([])}>{tr("取消", "Cancel")}</button>
    </form>}
  </div>;
}
