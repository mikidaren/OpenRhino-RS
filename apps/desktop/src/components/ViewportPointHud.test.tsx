import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { SnapHit } from "../types/blueprint";
import { ViewportPointHud } from "./ViewportPointHud";

const raw: SnapHit = {point:[1,2,0],kind:"Vertex",screenX:12,screenY:18};
const projected: SnapHit = {...raw,sourcePoint:[1,2,5],sourceScreen:{x:32,y:54}};
const render = (hoverSnap: SnapHit, language: "en"|"zh-CN" = "en") =>
  renderToStaticMarkup(<ViewportPointHud isInteractive hoverScreen={null} packedProofStatus={null}
    packedProofSupports={false} osnapEnabled language={language} hoverSnap={hoverSnap} smartTrackHud={null}
    interactivePreview={null} dimensionScreen={null} sketchHint="" />);

describe("projected OSnap feedback", () => {
  it("marks the projected point and guides from the original point", () => {
    const html = render(projected);
    expect(html).toContain("Projected Vertex");
    expect(html).toMatch(/<line x1="32" y1="54" x2="12" y2="18"[^>]*stroke-dasharray="4 3"/);
    expect(render(projected,"zh-CN")).toContain("已投影 Vertex");
  });

  it("does not render a projection guide for an ordinary or visually coincident snap", () => {
    expect(render(raw)).not.toMatch(/Projected|<line /);
    expect(render({...projected,sourceScreen:{x:12,y:18}})).not.toContain("<line ");
  });
});
