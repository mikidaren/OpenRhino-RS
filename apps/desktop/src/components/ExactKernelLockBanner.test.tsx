import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { ExactKernelLockBanner } from "./ExactKernelLockBanner";

describe("ExactKernelLockBanner", () => {
  it("renders nothing when healthy or without a controller", () => {
    expect(renderToStaticMarkup(<ExactKernelLockBanner controller={undefined} zh={true} onNewDocument={() => {}} />)).toBe("");
    const healthy = { lockReason: () => undefined, subscribeState: () => () => {} };
    expect(renderToStaticMarkup(<ExactKernelLockBanner controller={healthy} zh={true} onNewDocument={() => {}} />)).toBe("");
  });

  it("renders a status banner for previewActive and an alert with recovery for quarantined", () => {
    const preview = { lockReason: () => "previewActive" as const, subscribeState: () => () => {} };
    expect(renderToStaticMarkup(<ExactKernelLockBanner controller={preview} zh={true} onNewDocument={() => {}} />)).toContain("exact-preview-lock-banner");
    const quarantined = { lockReason: () => "quarantined" as const, subscribeState: () => () => {} };
    const html = renderToStaticMarkup(<ExactKernelLockBanner controller={quarantined} zh={true} onNewDocument={() => {}} />);
    expect(html).toContain("exact-quarantine-banner");
    expect(html).toContain("新建恢复");
  });
});
