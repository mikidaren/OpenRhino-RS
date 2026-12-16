import {expect,it,vi} from "vitest";
import {renderToStaticMarkup} from "react-dom/server";
import {MixedCadContourReviewControl} from "./MixedCadContourReviewControl";

function fixture(current:boolean){
  return {
    canPreviewContours:vi.fn(()=>current),
    previewContours:vi.fn(async()=>true),
    readContourPreview:vi.fn(()=>null),
    chooseContourPreview:vi.fn(()=>false),
    closeContourPreview:vi.fn(),
  };
}

it("renders no contour evaluation control without a currently established mixed calibration review",()=>{
  const session=fixture(false);
  expect(renderToStaticMarkup(<MixedCadContourReviewControl session={session} reviewReceipt="expired" zh={false}/>)).toBe("");
  expect(session.previewContours).not.toHaveBeenCalled();
  expect(session.readContourPreview).not.toHaveBeenCalled();
});

it("an established review initially offers an explicit read-only action, not an automatic request or selected shape",()=>{
  const session=fixture(true);
  const html=renderToStaticMarkup(<MixedCadContourReviewControl session={session} reviewReceipt="established" zh={false}/>);
  expect(html).toContain("Read closed contours (read-only)");
  expect(html).not.toContain("<svg");
  expect(session.canPreviewContours).toHaveBeenCalledWith("established");
  expect(session.previewContours).not.toHaveBeenCalled();
  expect(session.chooseContourPreview).not.toHaveBeenCalled();
});
