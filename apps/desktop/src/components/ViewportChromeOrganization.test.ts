import {createElement,type ComponentProps} from "react";
import {renderToStaticMarkup} from "react-dom/server";
import {expect,it} from "vitest";
import {ViewportChrome} from "./ViewportChrome";
import {makeBox} from "../core/geometry/meshBuilders";

const v=createElement;
type Props=ComponentProps<typeof ViewportChrome>;
it("renders the selected Group name at the viewport, including with Properties closed",()=>{
  const box={...makeBox(2,2,2,{x:0,y:0,z:0}),id:"seat",name:"Seat witness"};
  const a={allMeshes:[box],allCurves:[],selectedMeshIds:["seat"],selectedCurveIds:[],aids:{},
    displayMode:"shaded",viewportLayout:"single",activePane:"perspective",cameraPreset:"perspective",
    isZh:false,isInteractive:false,showText:true,softwareRenderer:false,gumballDraggingUi:false,
    axisEndOn:false,axisCue:null,inferredAxis:null,referenceCue:null} as unknown as Props;
  const plain=renderToStaticMarkup(v(ViewportChrome,a));
  expect(plain).toContain("Seat witness");
  expect(plain).not.toContain("viewport-selection-organization");
  const grouped=renderToStaticMarkup(v(ViewportChrome,{...a,selectedOrganization:"Group · Seating"}));
  expect(grouped).toMatch(/data-testid="viewport-selection-organization"[^>]*>.*Group · Seating/s);
  expect(grouped).not.toContain("Seat witness");
});
