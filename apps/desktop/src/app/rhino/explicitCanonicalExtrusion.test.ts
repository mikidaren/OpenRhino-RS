import { expect,it } from "vitest";
import { resolveCommandInput } from "../../rhino/commands";
import { explicitCanonicalExtrusion } from "./explicitCanonicalExtrusion";

const context={enabled:true,profile:"rhino",units:"m",selectedCurveIds:["retained-l"],selectedMeshIds:[],selectedHasClosedProfile:true} as const;
const run=(text:string,options:Partial<Parameters<typeof explicitCanonicalExtrusion>[1]>={})=>
  explicitCanonicalExtrusion(resolveCommandInput(text)!,{...context,...options});

it.each([["Height=150mm",.15],["Height=-150mm",-.15],["hEiGhT = -150 mm",-.15]])(
  "turns %s into one shared signed-metre request, not a geometry command", (height,expected) => {
    expect(run("ExtrudeCrv "+height+" Solid=Yes")).toEqual({kind:"prepare",input:{profileId:"retained-l",height:expected}});
  },
);
it("uses document units for a bare numeric value in the explicit Height field",()=>{
  expect(run("ExtrudeCrv Height=150 Solid=YES",{units:"mm"})).toEqual({kind:"prepare",input:{profileId:"retained-l",height:.15}});
});
it("leaves gate-off, SU, other commands, and old default/no-solid paths alone",()=>{
  const command="ExtrudeCrv Height=150mm Solid=Yes";
  expect(run(command,{enabled:false}).kind).toBe("legacy");
  expect(run(command,{profile:"sketchup"}).kind).toBe("legacy");
  for(const text of ["Box","ExtrudeCrv","ExtrudeCrv 150mm","ExtrudeCrv Height=150mm Solid=No"])
    expect(run(text).kind,text).toBe("legacy");
});
it.each(["Direction=0,0,1","Both=No","CPlane","Direction=0,1,0"])(
  "does not infer or silently fall back for %s on an explicit exact request", option=>{
    expect(run("ExtrudeCrv Height=150mm Solid=Yes "+option)).toEqual({kind:"reject",reason:"unsupportedOptions"});
  },
);
it("rejects duplicate flags and invalid or implicit height",()=>{
  expect(run("ExtrudeCrv Height=150mm Solid=Yes Solid=No")).toEqual({kind:"reject",reason:"invalidSolid"});
  for(const text of ["150mm","Height=1m Height=2m","Distance=1m","","Height"])
    expect(run("ExtrudeCrv "+text+" Solid=Yes")).toEqual({kind:"reject",reason:"explicitHeightRequired"});
  for(const text of ["Height=0m","Height=NaN","Height=1e309","Height=1mm unsafe"])
    expect(run("ExtrudeCrv "+text+" Solid=Yes")).toEqual({kind:"reject",reason:"invalidHeight"});
});
it("requires one explicit profile and no competing mesh selections",()=>{
  for(const o of [{selectedCurveIds:[]},{selectedCurveIds:[""]},{selectedMeshIds:["body"]}])
    expect(run("ExtrudeCrv Height=150mm Solid=Yes",o)).toEqual({kind:"reject",reason:"selectOneProfile"});
});
it("will not automate the preview confirmation from a macro",()=>{
  expect(explicitCanonicalExtrusion({...resolveCommandInput("ExtrudeCrv Height=150mm Solid=Yes")!,inMacro:true},context))
    .toEqual({kind:"reject",reason:"interactiveOnly"});
});

it.each([[150,.15],[-150,-.15]])("routes the default closed solid %s mm to the same owner transaction",(height,expected)=>{
  expect(run("ExtrudeCrv Height="+height+"mm")).toEqual({kind:"prepare",input:{profileId:"retained-l",height:expected}});
});
it("keeps the default open curve as a face, but passes explicit Solid=Yes to host validation",()=>{
  expect(run("ExtrudeCrv Height=150mm",{selectedHasClosedProfile:false})).toEqual({kind:"legacy"});
  expect(run("ExtrudeCrv Height=150mm Solid=Yes",{selectedHasClosedProfile:false}).kind).toBe("prepare");
});
it("does not silently mesh a closed default with competing selection or direction",()=>{
  expect(run("ExtrudeCrv Height=150mm",{selectedMeshIds:["peer"]})).toEqual({kind:"reject",reason:"selectOneProfile"});
  expect(run("ExtrudeCrv Height=150mm",{selectedCurveIds:["retained-l","loose-line"]})).toEqual({kind:"reject",reason:"selectOneProfile"});
  expect(run("ExtrudeCrv Height=150mm Direction=0,0,1")).toEqual({kind:"reject",reason:"unsupportedOptions"});
});

it("requires Solid=Yes for two distinct live closed curves, preserving original no-solid and sheet paths",()=>{
  const selectedCurveIds=["slab","opening"],selectedClosedProfileIds=["opening","slab"];
  const chosen={selectedCurveIds,selectedClosedProfileIds};
  expect(run("ExtrudeCrv Height=250mm Solid=Yes",chosen))
    .toEqual({kind:"prepare",input:{profileId:"slab",secondProfileId:"opening",height:.25}});
  expect(run("ExtrudeCrv Height=-250mm Solid=YES",{...chosen,selectedCurveIds:[...selectedCurveIds].reverse()}))
    .toEqual({kind:"prepare",input:{profileId:"opening",secondProfileId:"slab",height:-.25}});
  expect(run("ExtrudeCrv Height=250mm",chosen)).toEqual({kind:"reject",reason:"selectOneProfile"});
  expect(run("ExtrudeCrv Height=250mm Solid=No",chosen)).toEqual({kind:"legacy"});
  for(const extra of [{selectedClosedProfileIds:[]},{selectedClosedProfileIds:["slab"]},{selectedCurveIds:["slab","slab"]},{selectedMeshIds:["body"]}])
    expect(run("ExtrudeCrv Height=250mm Solid=Yes",{...chosen,...extra})).toEqual({kind:"reject",reason:"selectTwoClosedProfiles"});
});
