import {expect,it} from "vitest";
import {renderToStaticMarkup} from "react-dom/server";
import {DEFAULT_RHINO_OPTIONS} from "../../rhino/arch";
import {SketchupEnvironmentPanel} from "./SketchupEnvironmentPanel";
import {DEFAULT_SKETCH_ENVIRONMENT,FIRST_COLLECTION,chooseEnvironment,environmentRenderPatch,
  environmentSettingsFromOptions,isSketchUpEnvironmentPresetId,moveEnvironmentCollection} from "./settings";

it("applies real background, directional light style, exposure and sun angle only",()=>{
  const settings=chooseEnvironment({...DEFAULT_SKETCH_ENVIRONMENT,exposure:1.85,sunAzimuthDeg:265},"clear-coast");
  expect(environmentRenderPatch(settings)).toEqual({
    appearance:{viewportBgTop:"#c8e5f3"},render:{envStyle:"sky",exposure:1.85,sunAzimuthDeg:265},
  });
  expect(environmentRenderPatch(chooseEnvironment(settings,"soft-overcast")).render.envStyle).toBe("overcast");
  expect(environmentRenderPatch({...settings,exposure:Infinity,sunAzimuthDeg:-35,backgroundTop:"url(untrusted)"}))
    .toEqual({appearance:{viewportBgTop:"#c8e5f3"},render:{envStyle:"sky",exposure:1,sunAzimuthDeg:325}});
});

it("uses a known persisted preset only and preserves explicit project display settings",()=>{
  for(const invalid of [undefined,null,"external.hdr","CLEAR-COAST",1,{}])
    expect(isSketchUpEnvironmentPresetId(invalid)).toBe(false);
  expect(isSketchUpEnvironmentPresetId("none")).toBe(true);
  expect(isSketchUpEnvironmentPresetId("clear-coast")).toBe(true);
  expect(environmentRenderPatch(environmentSettingsFromOptions(DEFAULT_RHINO_OPTIONS)))
    .toEqual(environmentRenderPatch(DEFAULT_SKETCH_ENVIRONMENT));
  const options={appearance:{...DEFAULT_RHINO_OPTIONS.appearance,viewportBgTop:"#112233"},
    render:{...DEFAULT_RHINO_OPTIONS.render,sketchUpEnvironmentPreset:"clear-coast",envStyle:"studio" as const,
      sketchUpEnvironmentBackground:"#abcabc",sketchUpEnvironmentLightStyle:"overcast" as const}};
  const reopened=environmentSettingsFromOptions(options);
  expect(reopened.presetId).toBe("clear-coast");
  expect(environmentRenderPatch(reopened)).toMatchObject({
    appearance:{viewportBgTop:"#abcabc"},render:{envStyle:"overcast"},
  });
  expect(environmentRenderPatch({...reopened,exposure:1.5})).toMatchObject({
    appearance:{viewportBgTop:"#abcabc"},render:{envStyle:"overcast",exposure:1.5},
  });
  expect(environmentRenderPatch(environmentSettingsFromOptions({...options,render:{...options.render,
    sketchUpEnvironmentBackground:undefined,sketchUpEnvironmentLightStyle:undefined}})))
    .toMatchObject({appearance:{viewportBgTop:"#c8e5f3"},render:{envStyle:"sky"}});
  expect(environmentSettingsFromOptions({...options,render:{...options.render,
    sketchUpEnvironmentPreset:"invalid"}}).presetId).toBe("none");
});

it("None restores the supplied baseline or defaults without erasing exposure and azimuth",()=>{
  const picked=chooseEnvironment({...DEFAULT_SKETCH_ENVIRONMENT,exposure:1.65,sunAzimuthDeg:265},"warm-courtyard");
  expect(environmentRenderPatch(chooseEnvironment(picked,"none",{backgroundTop:"#223344",envStyle:"overcast"})))
    .toEqual({appearance:{viewportBgTop:"#223344"},render:{envStyle:"overcast",exposure:1.65,sunAzimuthDeg:265}});
  expect(environmentRenderPatch(chooseEnvironment(picked,"none")).appearance.viewportBgTop)
    .toBe(DEFAULT_RHINO_OPTIONS.appearance.viewportBgTop);
});

it("supports back, forward, home, and truncates forward history after a new choice",()=>{
  const landscape=moveEnvironmentCollection(FIRST_COLLECTION,"landscape");
  expect(moveEnvironmentCollection(landscape,1)).toBe(landscape);
  const studio=moveEnvironmentCollection(landscape,"studio");
  const back=moveEnvironmentCollection(studio,-1);
  expect(back.entries[back.index]).toBe("landscape");
  expect(moveEnvironmentCollection(back,1)).toEqual(studio);
  expect(moveEnvironmentCollection(back,"all")).toEqual({entries:["all","landscape","all"],index:2});
});

it("uses original illustrations and starts with a white no-environment preview",()=>{
  const html=renderToStaticMarkup(<SketchupEnvironmentPanel settings={DEFAULT_SKETCH_ENVIRONMENT} onChange={()=>{}}/>);
  for(const label of ["Environment tray","No environment","Exposure","Sun direction","Add environment preset",
    "Environment collection","Previous environment collection","Next environment collection","Clear coast","Soft overcast"])
    expect(html).toContain(label);
  expect(html).toContain('data-environment-preset="none"');
  expect(html).toContain('aria-orientation="vertical"');
  expect(html).not.toMatch(/<img|(?:src|href)="https?:\/\//);
});
