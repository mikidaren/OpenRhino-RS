import { subdCageToMesh, type SubDCage } from "../core/geometry/subd";
import type { SubObjectSelection, TriMeshData } from "../types/blueprint";
import { softCreaseInput, softCreasePercent, stageNativeSubDEdit } from "./nativeSubDEdit";

type Edit = Awaited<ReturnType<typeof stageNativeSubDEdit>>;

/** Modeless: orbit and zoom remain available. The renderer receives a transient
 * mesh list; the document and its undo history are never passed to this panel. */
export async function promptSoftCrease(
  options: Record<string,string>, entries: readonly SubObjectSelection[],
  cages: ReadonlyMap<string,SubDCage>, meshes: TriMeshData[],
  render: (preview: TriMeshData[] | null) => void, signal: AbortSignal, zh: boolean,
): Promise<Edit | null> {
  if (signal.aborted) return null;
  const initial = softCreaseInput(options);
  const text = (en:string,cn:string) => zh ? cn : en;
  const panel = document.createElement("section");
  panel.setAttribute("role","dialog");
  panel.setAttribute("aria-label","CreaseSubDEdge");
  panel.style.cssText = "position:fixed;right:18px;top:18%;width:min(278px,85vw);box-sizing:border-box;padding:14px;z-index:2500;color:var(--text-1,#222);background:var(--bg-2,#f6f6f6);border:1px solid #8887;border-radius:10px;box-shadow:0 6px 20px #0002;font:13px/1.5 system-ui;display:grid;gap:8px";
  const title = document.createElement("strong");
  title.textContent = text("Soft crease","软折痕") + " · " + entries.length + text(" edges"," 条边");
  const label = document.createElement("label");
  label.textContent = text("Constant weight (%)","统一权重 (%)");
  const field = document.createElement("input");
  field.type = "text";
  field.inputMode = "decimal";
  field.placeholder = "0–100";
  field.value = initial;
  field.style.cssText = "box-sizing:border-box;width:100%;display:block;font:inherit;padding:6px";
  label.append(field);
  const status = document.createElement("div");
  status.setAttribute("aria-live","polite");
  const actions = document.createElement("div");
  actions.style.cssText = "display:flex;gap:8px;justify-content:flex-end";
  const cancel = document.createElement("button"), apply = document.createElement("button");
  cancel.textContent = text("Cancel","取消");
  apply.textContent = text("Apply","应用");
  apply.disabled = true;
  actions.append(cancel,apply);
  panel.append(title,label,status,actions);
  document.body.append(panel);
  return new Promise(resolve => {
    let done = false, revision = 0, timer = 0;
    let ready: Edit | null = null;
    function finish(edit: Edit | null) {
      if (done) return;
      done = true;
      window.clearTimeout(timer);
      signal.removeEventListener("abort",abort);
      window.removeEventListener("keydown",onKey,true);
      panel.remove();
      render(null);
      resolve(edit);
    }
    function abort() { finish(null); }
    function onKey(event: KeyboardEvent) {
      if (event.isComposing || event.keyCode === 229) return;
      if (event.key === "Escape") {
        event.preventDefault(); event.stopImmediatePropagation(); abort();
      } else if (event.target === field && event.key === "Enter") {
        event.preventDefault(); event.stopImmediatePropagation();
        if (!event.repeat && ready && !apply.disabled) finish(ready);
      }
    }
    function update() {
      const myRevision = ++revision;
      window.clearTimeout(timer);
      ready = null;
      apply.disabled = true;
      const value = softCreasePercent(field.value.trim().replace(/%$/,""));
      if (value === null) {
        render(null);
        status.textContent = text("Enter 0–100. 0 clears soft weights; 100 stays soft.","输入 0–100。0 清除软折痕，100 仍为软折痕。");
        return;
      }
      status.textContent = text("Updating preview…","正在预览…");
      timer = window.setTimeout(async () => {
        try {
          const edit = await stageNativeSubDEdit("CreaseSubDEdge",{Weight:String(value)},entries,cages);
          if (done || revision !== myRevision) return;
          if (!edit.ok) throw Error(edit.message);
          const preview = meshes.map(m => {
            if (!edit.touched.has(m.id)) return m;
            const cage = edit.nextCages.get(m.id)!;
            // Keep authored display settings on commit, even if previewing a box cage.
            return {...m,...subdCageToMesh({...cage,smooth:true,level:Math.max(1,cage.level)},m.id)};
          });
          render(preview);
          ready = edit;
          apply.disabled = !edit.changed;
          status.textContent = edit.changed
            ? text("Smooth preview · Enter applies · Esc cancels","平滑预览 · 回车应用 · Esc 取消")
            : text("No change","权重未变");
        } catch(error) {
          if (done || revision !== myRevision) return;
          render(null);
          status.textContent = error instanceof Error ? error.message : String(error);
        }
      },90);
    }
    signal.addEventListener("abort",abort,{once:true});
    window.addEventListener("keydown",onKey,true);
    panel.onkeydown = e => e.stopPropagation();
    cancel.onclick = abort;
    apply.onclick = () => { if (ready && !apply.disabled) finish(ready); };
    field.oninput = update;
    field.focus(); field.select();
    update();
  });
}
