import {expect,it,vi} from "vitest";
import {renderToStaticMarkup} from "react-dom/server";
import {createSunStudyState,patchSunStudyState} from "../../rhino/sunStudy";
import {SketchUpShadows,readShadowDate,readShadowPercent,readShadowTime,shadowClockMinutes,shadowSolarHour} from "./SketchUpShadows";

it("displays UTC offsets across midnight without changing the modeled date",()=>{
  const model=createSunStudyState({month:12,day:31,solarHour:20.25,northAngleDeg:18,shadows:false});
  expect(shadowClockMinutes(model.solarHour,480)).toBe(255);
  expect(shadowSolarHour(255,480)).toBe(20.25);
  expect(shadowClockMinutes(1,-210)).toBe(1290);
  expect(shadowSolarHour(1290,-210)).toBe(1);
  const next=patchSunStudyState(model,{solarHour:shadowSolarHour(readShadowTime("00:15")!,480)});
  expect(next).toMatchObject({month:12,day:31,solarHour:16.25,hour:16.25,northAngleDeg:18,shadows:false});
});
it("requires valid actual model dates, hh:mm and bounded whole percentages",()=>{
  expect(readShadowTime("23:59")).toBe(1439);
  for(const v of ["24:00","12:60","1:5"])expect(readShadowTime(v)).toBeNull();
  expect(readShadowDate("02/28")).toEqual({month:2,day:28});
  for(const v of ["02/29","4/31"])expect(readShadowDate(v)).toBeNull();
  const state=createSunStudyState({month:1,day:31,solarHour:9.25});
  expect(patchSunStudyState(state,{month:2})).toMatchObject({month:2,day:28,solarHour:9.25});
  expect(readShadowPercent(" 0 ")).toBe(0);expect(readShadowPercent("100")).toBe(100);
  for(const v of ["-1","101","25.5","25%","50e0"])expect(readShadowPercent(v)).toBeNull();
});
it("reads real controlled lighting and leaves the two shadow toggles independent",()=>{
  const props={state:createSunStudyState({month:12,day:31,solarHour:20.25,shadows:false}),
    onChange:vi.fn(),lighting:{sunIntensity:3.2,ambientIntensity:.9},onLightingChange:vi.fn(),
    language:"en" as const,timeZone:480,onTimeZoneChange:vi.fn(),
    sunlightFaces:true,onSunlightFacesChange:vi.fn()};
  const html=renderToStaticMarkup(<SketchUpShadows {...props}/>);
  for(const fragment of ['aria-label="Shadows"','value="480" selected=""','aria-valuetext="04:15"','value="12/31"',
    'aria-valuetext="80%"','aria-valuetext="45%"','type="checkbox"/>Show shadows',
    'type="checkbox" checked=""/>Use sun settings to distinguish light and dark faces',"not a geolocation setting"]){
    expect(html).toContain(fragment);
  }
  for(const f of [props.onChange,props.onLightingChange,props.onTimeZoneChange,props.onSunlightFacesChange])expect(f).not.toHaveBeenCalled();
});
