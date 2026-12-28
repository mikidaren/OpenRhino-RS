import {describe,expect,it,vi} from "vitest";
import {beginSurfaceAnalysisOptionsV2} from "../../surfaceAnalysisOptionsV2";
import type {InteractiveSessionState} from "../../../types/blueprint";
import {routeDisplayAids,type DisplayAidsPorts} from "./displayCommands";

const ports = () => ({
  setDisplayMode:vi.fn(),aids:{} as DisplayAidsPorts["aids"],setRhinoOptions:vi.fn(),log:vi.fn(),toggleAid:vi.fn(),
});

describe("surface analysis display routing",()=>{
  it.each([["","curvature-gaussian"],["Mode=Mean","curvature-mean"],["Minimum","curvature-minimum"],["_Maximum","curvature-maximum"]])(
    "routes CurvatureAnalysis %s to native display mode %s",(raw,mode)=>{
    const p=ports();
    routeDisplayAids(p,{name:"CurvatureAnalysis",raw});
    expect(p.setDisplayMode.mock.calls).toEqual([[mode]]);
  });
  it("shows zebra reflection mode and clears either analysis without geometry edits",()=>{
    const p=ports();
    routeDisplayAids(p,{name:"Zebra"});
    routeDisplayAids(p,{name:"ZebraOff"});
    routeDisplayAids(p,{name:"CurvatureAnalysis",raw:"Mode=Mean"});
    routeDisplayAids(p,{name:"CurvatureAnalysisOff"});
    expect(p.setDisplayMode.mock.calls).toEqual([["zebra"],["shaded"],["curvature-mean"],["shaded"]]);
    expect(p.setRhinoOptions).not.toHaveBeenCalled();
  });
  it("offers immediate clickable modes; Off clears analysis and closes the controls",()=>{
    let session:InteractiveSessionState|null=null;
    const applied=vi.fn();
    beginSurfaceAnalysisOptionsV2("Zebra",{
      session:()=>session,setSession:value=>{session=value;},apply:applied,report:vi.fn(),
    });
    const current=()=>session!;
    expect(current().options.Zebra).toBe("Active");
    expect(current().exactDocumentText?.("Mean")).toBe(true);
    expect(current().options.Mean).toBe("Active");
    expect(current().exactDocumentText?.("Mode=Maximum")).toBe(true);
    const stale=current();
    expect(current().exactDocumentText?.("Off")).toBe(true);
    expect(session).toBeNull();
    expect(stale.exactDocumentText?.("Gaussian")).toBe(false);
    expect(applied.mock.calls).toEqual([["Mean"],["Maximum"],["Off"]]);
  });

});
