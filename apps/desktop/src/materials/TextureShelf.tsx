import { Trash2 } from "lucide-react";
import { previewTexture, readTexture } from "./localTexture";
import { PbrImport } from "./PbrImport";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import type { LibraryTexture, TextureLibrary } from "./textureLibrary";
import "./library.css";

type Props = {
  library: TextureLibrary;
  zh: boolean;
  apply?: (image: LibraryTexture) => void;
  disabled?: boolean;
  choose: (image: LibraryTexture) => void;
  active?: string;
  ruler: React.ReactNode;
  calibration: React.ReactNode;
  inUse: ReadonlySet<string>;
};

export function TextureShelf({
  ruler,
  calibration,
  library,
  zh,
  apply,
  choose,
  active,
  inUse,
  disabled,
}: Props) {
  const input = useRef<HTMLInputElement>(null);
  const images = useSyncExternalStore(library.subscribe, library.snapshot);
  const [query, search] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, report] = useState("");
  const [pending, confirmRemoval] = useState<string>();
  const tr = (cn: string, en: string) => (zh ? cn : en);
  const visible = [...images.values()].filter((image) =>
    !image.companion && image.name.toLowerCase().includes(query.trim().toLowerCase()),
  );
  const selected = pending && images.get(pending);
  useEffect(() => {
    void library.open().catch((e) => report(String(e)));
  }, [library]);

  async function importFiles(files: File[]) {
    setBusy(true);
    search("");
    report("");
    confirmRemoval(undefined);
    const batch: LibraryTexture[] = [];
    const failed: string[] = [];
    // Decode one full-size image at a time, then store the batch in one transaction.
    try {
      for (const file of files) {
        try {
          const source = await readTexture(file.name, file);
          batch.push({ ...source, ...(await previewTexture(source)) });
        } catch {
          failed.push(file.name);
        }
      }
      await library.add(batch);
      if (failed.length) report(tr("无法读取 ", "Cannot read ") + failed.join(", "));
    } catch (error) {
      report(String(error));
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <div className="fl-bar">
        <input
          ref={input}
          type="file"
          multiple
          hidden
          accept="image/png,image/jpeg,image/webp"
          onChange={(e) => {
            const files = Array.from(e.currentTarget.files!);
            e.currentTarget.value = "";
            void importFiles(files);
          }}
        />
        <button type="button" disabled={busy} onClick={() => input.current!.click()}>
          {busy ? tr("导入中…", "Importing…") : tr("导入贴图", "Import textures")}
        </button>
        <input
          type="search"
          aria-label={tr("搜索贴图", "Search textures")}
          placeholder={tr("搜索贴图", "Search textures")}
          value={query}
          onChange={(e) => {
            search(e.target.value);
            confirmRemoval(undefined);
          }}
        />
        {ruler}
        <span>{visible.length}</span>
      </div>
      <PbrImport zh={zh} report={report} save={async tile => {
        await library.add([tile]);
        search("");
        choose(tile);
      }} />
      {calibration}
      {message && <small role="status">{message}</small>}
      <div className="fl-items">
        {visible.map((image) => (
          <div className="fl-local-item" key={image.id}>
            <button
              type="button"
              title={image.name}
              disabled={disabled}
              aria-pressed={active === image.id}
              onDoubleClick={() => {
                apply?.(image);
              }}
              onClick={() => {
                confirmRemoval(undefined);
                choose(image);
              }}
            >
              <span style={{ backgroundImage: "url(" + image.thumb + ")" }} />
              <b>{image.name}</b>
              <small>
                {image.width ? image.width + " × " + image.height : tr("项目贴图", "Project texture")}
              </small>
            </button>
            {library.isLocal(image.id) && (
              <button
                type="button"
                className="fl-remove"
                aria-label={tr("移除 ", "Remove ") + image.name}
                title={tr("从本机库移除", "Remove from local library")}
                onClick={() => confirmRemoval(image.id)}
              >
                <Trash2 />
              </button>
            )}
          </div>
        ))}
      </div>
      {selected && library.isLocal(selected.id) && (
        <div className="fl-bar">
          {inUse.has(selected.id) ? (
            <small role="status">{tr("当前工程正在使用此贴图", "Used in this project")}</small>
          ) : (
            <>
              <span>
                {tr("从本机库移除", "Remove from device")} · {selected.name}?
              </span>
              <button
                type="button"
                onClick={async () => {
                  try {
                    await library.remove(selected.id);
                    confirmRemoval(undefined);
                  } catch (error) {
                    report(String(error));
                  }
                }}
              >
                {tr("移除", "Remove")}
              </button>
              <button type="button" onClick={() => confirmRemoval(undefined)}>
                {tr("取消", "Cancel")}
              </button>
            </>
          )}
        </div>
      )}
    </>
  );
}
