import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import MiddleMousePopup from "./MiddleMousePopup";

const state = vi.hoisted(() => ({ names: [] as string[] }));
vi.mock("../rhino/popupFavorites", async importOriginal => ({
  ...await importOriginal<typeof import("../rhino/popupFavorites")>(),
  usePopupFavorites: () => state.names,
}));

function palette(language: "en" | "zh-CN") {
  const noop = () => {};
  return renderToStaticMarkup(<MiddleMousePopup open position={{x:0,y:0}} pinned={false}
    commands={["Box","Line","Delete"]} logs={[]} busy={false} language={language}
    onClose={noop} onTogglePin={noop} onRunCommand={noop} onPositionChange={noop} />);
}

it("keeps execution separate from labeled, eligible favorite toggles", () => {
  state.names = [];
  const html = palette("en");
  expect(html).toMatch(/data-popup-command="Box"[^]*?<\/button><button[^>]*data-popup-favorite="Box"[^>]*aria-pressed="false"/);
  expect(html).toContain("Add Box to favorites");
  expect(html).not.toContain('data-popup-favorite="Delete"');
});

it("shows saved order ahead of common commands and offers removal in Chinese", () => {
  state.names = ["Line", "Box"];
  const html = palette("zh-CN");
  expect(html).toContain("收藏");
  expect(html.indexOf('data-popup-command="Line"')).toBeLessThan(html.indexOf('data-popup-command="Box"'));
  expect(html).toMatch(/data-popup-favorite="Box"[^>]*aria-pressed="true"/);
  expect(html).toContain("取消收藏");
});
