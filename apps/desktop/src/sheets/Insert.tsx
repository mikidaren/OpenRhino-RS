import { useEffect, useRef, useState } from "react";
import {annotationDimensionGeometry} from "../viewport/drafting";
import type { Data, Inputs } from "./Content";
import type { Block, Page } from "./model";
import { cutHeight } from "../bim/sections";

type Kind = NonNullable<Block["content"]>;
export function templates(
  index: number,
  plan: Block,
  image: Block,
  openings: Block,
  structure: Block,
  note: string,
) {
  const place = (b: Block, x: number, y: number, w: number, h: number) => ({
    ...b,
    x,
    y,
    w,
    h,
  });
  if (index === 2)
    return [
      place(openings, 15, 18, 187, 224),
      place(structure, 208, 40, 197, 202),
    ];
  if (index === 1)
    return [place(plan, 15, 17, 184, 229), place(image, 204, 41, 201, 198)];
  return [
    place(plan, 15, 16, 213, 230),
    place(image, 232, 40, 173, 133),
    { x: 232, y: 183, w: 173, h: 60, text: note },
  ];
}
async function jpeg(src: string) {
  const img = new Image();
  img.src = src;
  await img.decode();
  const c = document.createElement("canvas"),
    k = Math.min(1, 2400 / Math.max(img.width, img.height));
  c.width = Math.max(1, Math.round(img.width * k));
  c.height = Math.max(1, Math.round(img.height * k));
  const ctx = c.getContext("2d")!;
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, c.width, c.height);
  ctx.drawImage(img, 0, 0, c.width, c.height);
  return c.toDataURL("image/jpeg", 0.94);
}
export function Insert({
  source,
  data,
  p,
  apply,
}: {
  source?: Inputs;
  data: Data;
  p: Page;
  apply: (v: Partial<Page>, selected: number) => void;
}) {
  const t = (cn: string, en: string) => (data.zh ? cn : en);
  const [level, choose] = useState(0),
    [error, fail] = useState(false),
    [busy, set] = useState(false);
  const levels = (data.index?.levels ?? []).filter((l) => l.elevation != null);
  const floor = levels[level],
    z = floor && cutHeight(levels, floor);
  const plane =
    level === -1
      ? source?.plane.enabled
        ? {
            axis: source.plane.axis,
            position: source.plane.position,
            flip: !!source.plane.flip,
          }
        : undefined
      : z != null
        ? { axis: "z" as const, position: z, flip: false }
        : undefined;
  const names = {
    section:
      level === -1
        ? plane?.axis.toUpperCase() + " = " + plane?.position + " m"
        : (floor?.name ?? t("平面", "Plan")),
    dimension:t("\u6807\u6ce8\u94fe","Dimension chain"),
    image: t("视图", "View"),
    summary: t("工程量", "Quantities"),
    openings: t("门窗表", "Doors & windows"),
    structure: t("结构明细", "Structure"),
  };
  const block = (content: Kind): Block => ({
    content,
    text: names[content],
    x: 16 + p.blocks.length * 4,
    y: 16 + p.blocks.length * 6,
    w: 175,
    h: 112,
    ...(content === "section" ? { plane } : {}),
  });
  const add = (b: Block) =>
    apply({ blocks: [...p.blocks, b] }, p.blocks.length);
  const [dimensionId,setDimensionId]=useState("");
  const dimensions=(source?.annotations??[]).filter(a=>!!annotationDimensionGeometry(a));
  const chosen=dimensions.find(a=>a.id===dimensionId)??dimensions[0];
  const current = useRef(p);
  current.current = p;
  useEffect(
    () => () => {
      if (source) source.capture.current = null;
    },
    [source?.capture],
  );
  async function insert(template = -1, url?: string) {
    if (busy) return;
    fail(false);
    set(true);
    try {
      let image = "";
      if (template !== 2) {
        const src =
          url ??
          (await new Promise<string>((resolve, reject) => {
            if (!source) return reject();
            const done = (v: string) => {
              source.capture.current = null;
              resolve(v);
            };
            source.capture.current = done;
            source.request();
            setTimeout(() => {
              if (source.capture.current === done) {
                source.capture.current = null;
                reject();
              }
            }, 5000);
          }));
        image = await jpeg(src);
      }
      if (current.current !== p) throw Error();
      const photo = { ...block("image"), image };
      if (template < 0) add(photo);
      else
        apply(
          {
            paper: "A3",
            portrait: false,
            scale: 100,
            blocks: templates(
              template,
              block("section"),
              photo,
              block("openings"),
              block("structure"),
              t("设计说明", "Design notes"),
            ),
          },
          -1,
        );
    } catch {
      fail(true);
    } finally {
      set(false);
    }
  }
  const frames =
    typeof document === "undefined"
      ? []
      : Array.from(
          document.querySelectorAll<HTMLImageElement>(".tr-ab-image img"),
        ).filter((i) => i.complete && i.naturalWidth);
  return (
    <>
      <strong>{t("插入", "Insert")}</strong>
      <select
        aria-label={t("剖面", "Cut")}
        value={level}
        onChange={(e) => choose(+e.target.value)}
      >
        {levels.map((l, i) => (
          <option key={i} value={i}>
            {l.name} · {l.elevation} m
          </option>
        ))}
        <option disabled={!source?.plane.enabled} value="-1">
          {t("当前剖切", "Active cut")}
        </option>
      </select>
      <button disabled={!plane} onClick={() => add(block("section"))}>
        {t("平面 / 剖面", "Plan / section")}
      </button>
      {chosen&&<><select aria-label={names.dimension} value={chosen.id} onChange={e=>setDimensionId(e.target.value)}>{dimensions.map((a,i)=><option key={a.id} value={a.id}>{names.dimension} {i+1}</option>)}</select><button onClick={()=>add({...block("dimension"),dimensionId:chosen.id})}>{names.dimension}</button></>}
      <button disabled={busy || !source} onClick={() => insert()}>
        {t("当前 3D 快照", "3D snapshot")}
      </button>
      {frames.map((f, i) => (
        <button key={i} disabled={busy} onClick={() => insert(-1, f.src)}>
          Render {f.alt}
        </button>
      ))}
      <label>
        Render · PNG / JPEG
        <input
          type="file"
          accept="image/png,image/jpeg"
          disabled={busy}
          onChange={(e) => {
            const file = e.target.files?.[0];
            if (!file || !["image/png", "image/jpeg"].includes(file.type))
              return;
            const url = URL.createObjectURL(file);
            void insert(-1, url).finally(() => URL.revokeObjectURL(url));
            e.target.value = "";
          }}
        />
      </label>
      {(["summary", "openings", "structure"] as const).map((k) => (
        <button key={k} onClick={() => add(block(k))}>
          {names[k]}
        </button>
      ))}
      <strong>A3 · {t("替换本页排版", "Replace layout")}</strong>
      {[
        t("方案总图", "Overview"),
        t("平剖与视图", "Plan + view"),
        t("门窗与结构", "Schedules"),
      ].map((label, i) => (
        <button
          key={i}
          disabled={busy || (i !== 2 && !plane)}
          onClick={() => insert(i)}
        >
          {label}
        </button>
      ))}
      {error && (
        <small role="alert">
          {t("无法插入，请检查视口或图片", "Check viewport or image")}
        </small>
      )}
    </>
  );
}
