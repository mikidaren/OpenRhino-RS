import {expect,it,vi} from "vitest";
import {readLayoutPreference} from "./layoutPreference";
import {changeWorkspaceLayout as change,decodeWorkspaceLayoutPreferences as decode,enterWorkspaceLayout as enter,
  readWorkspaceLayoutPreferences as read,writeWorkspaceLayoutPreferences as write,WORKSPACE_LAYOUT_KEY} from "./workspaceLayoutPreference";

it("starts with the current explicit legacy layout and saves no empty cards",()=>{
  for(const legacy of ["split","viewport"] as const){
    vi.stubGlobal("localStorage",{getItem:(key:string)=>key==="tomo.workbench.layout.v1"?legacy:null});
    try{
      const a=enter(decode(null),"rhino",{mode:readLayoutPreference(),ratio:.71});
      expect(a.live).toEqual({mode:legacy,ratio:.71});
      expect(change(a,{kind:"activate",profile:"rhino"})).toEqual({state:a,persist:false});
      const b=change(a,{kind:"activate",profile:"sketchup"});
      expect(b.state.live).toBe(a.live);
      expect(b.state.prefs.profiles).toEqual({});
      expect(b.persist).toBe(false);
    }finally{vi.unstubAllGlobals();}
  }
});

it("remembers only explicit per-controls choices, in one normalized record",()=>{
  let a=enter(decode(null),"rhino",{mode:"split",ratio:.68});
  // Clicking the already visible 3D/Split choice is still a deliberate pin.
  const mode=change(a,{kind:"choose",mode:"split"});expect(mode.persist).toBe(true);
  const ratio=change(mode.state,{kind:"commit-split",ratio:.59});expect(ratio.persist).toBe(true);a=ratio.state;
  expect(a.prefs.profiles).toEqual({rhino:{mode:"split",ratio:.59}});
  const activated=change(a,{kind:"activate",profile:"sketchup"});
  expect(activated.state.live).toEqual({mode:"split",ratio:.59});
  expect(activated.persist).toBe(false);
  const b=change(activated.state,{kind:"choose",mode:"viewport"});
  expect(b.persist).toBe(true);
  const clean=change(b.state,{kind:"activate",profile:"rhino"});
  expect(clean.state.live).toEqual({mode:"split",ratio:.59});
  const storage={setItem:vi.fn()};
  expect(write(storage,b.state.prefs)).toBe(true);
  expect(storage.setItem).toHaveBeenCalledTimes(1);
  expect(storage.setItem).toHaveBeenCalledWith(WORKSPACE_LAYOUT_KEY,
    JSON.stringify({version:1,profiles:{rhino:{mode:"split",ratio:.59},sketchup:{mode:"viewport"}}}));
  const again=decode(storage.setItem.mock.calls[0]![1]);
  expect(enter(again,"sketchup",{mode:"split",ratio:.76}).live).toEqual({mode:"viewport",ratio:.76});
});

it("keeps a split ratio independent of the mode and never inherits a missing profile from a hard default",()=>{
  const a=enter(decode(null),"rhino",{mode:"split",ratio:.68});
  const b=change(a,{kind:"commit-split",ratio:.55});
  expect(b.state.prefs.profiles).toEqual({rhino:{ratio:.55}});
  const other=change(b.state,{kind:"activate",profile:"sketchup"}).state;
  const recorded=change(change(other,{kind:"choose",mode:"split"}).state,{kind:"commit-split",ratio:.74});
  const returned=change(recorded.state,{kind:"activate",profile:"rhino"});
  expect(returned.state.live).toEqual({mode:"split",ratio:.55});
  const repeated=change(returned.state,{kind:"commit-split",ratio:.55});
  expect(repeated.state).toBe(returned.state);expect(repeated.persist).toBe(false);
});

it("auto reveal from import, command or project Open only changes the live layout",()=>{
  const prefs=decode('{"version":1,"profiles":{"rhino":{"mode":"viewport"},"sketchup":{"mode":"split","ratio":0.75}}}');
  const a=enter(prefs,"rhino",{mode:"split",ratio:.69});
  const commandReveal=change(a,{kind:"show-temporarily",mode:"split"});
  expect(commandReveal.state.live).toEqual({mode:"split",ratio:.69});
  expect(commandReveal.state.prefs).toBe(prefs);expect(commandReveal.persist).toBe(false);
  const sketch=change(commandReveal.state,{kind:"activate",profile:"sketchup"}).state;
  expect(sketch.live).toEqual({mode:"split",ratio:.75});
  const cadReveal=change(sketch,{kind:"show-temporarily",mode:"viewport"});
  expect(cadReveal.state.prefs).toBe(prefs);expect(cadReveal.persist).toBe(false);
  const back=change(cadReveal.state,{kind:"activate",profile:"rhino"}).state;
  expect(back.live.mode).toBe("viewport");
  expect(change(back,{kind:"activate",profile:"sketchup"}).state.live).toEqual({mode:"split",ratio:.75});
});

it("does not record Blueprint-only as a workspace target or write a ratio while the splitter is absent",()=>{
  const a=enter(decode(null),"rhino",{mode:"viewport",ratio:.69});
  const b=change(a,{kind:"choose",mode:"blueprint"});
  expect(b.state.live.mode).toBe("blueprint");expect(b.state.prefs.profiles).toEqual({});expect(b.persist).toBe(false);
  expect(change(b.state,{kind:"commit-split",ratio:.77})).toEqual({state:b.state,persist:false});
  // An already-visible Blueprint-only legacy session is not forced to hide
  // or show the viewport just because a new empty card exists.
  const switched=change(b.state,{kind:"activate",profile:"sketchup"});
  expect(switched.state.live.mode).toBe("blueprint");expect(switched.persist).toBe(false);
  const normalized=decode('{"version":1,"profiles":{"rhino":{"mode":"blueprint"}}}');
  expect(enter(normalized,"rhino",{mode:"split",ratio:.64}).live.mode).toBe("split");
});

it("whitelists only known schema fields and rejects invalid layout or ratio independently",()=>{
  const input={version:1,active:"rhino",model:{},camera:{},CPlane:{},profiles:{
    rhino:{mode:"viewport",ratio:-1,toolbar:["invented-tool"],scene:{},selection:["L1"]},
    sketchup:{mode:"bad-mode",ratio:.62,panes:"4view",edit:"block"},other:{mode:"split"},
  }};
  expect(decode(JSON.stringify(input))).toEqual({version:1,profiles:{rhino:{mode:"viewport"},sketchup:{ratio:.62}}});
  expect(decode('{"version":2,"profiles":{"rhino":{"mode":"viewport"}}}').profiles).toEqual({});
  expect(decode('{broken').profiles).toEqual({});
  expect(decode('{"version":1,"profiles":{"rhino":{"ratio":0.8199},"sketchup":{"ratio":0.18001}}}').profiles)
    .toEqual({rhino:{ratio:.8199},sketchup:{ratio:.18001}});
});

it("rejects invalid splitter receipts and storage failures without any model effect",()=>{
  const model={session:{},selection:["mesh-a"],camera:{view:"Top"},cplane:{origin:[0,0,0]},undo:[]};
  const before=structuredClone(model);
  const a=enter(decode(null),"rhino",{mode:"split",ratio:.69});
  for(const ratio of [Infinity,NaN,-10,2])expect(change(a,{kind:"commit-split",ratio}).state).toBe(a);
  const b=change(a,{kind:"commit-split",ratio:.64});
  const unavailable={getItem:()=>{throw new Error("denied");},setItem:()=>{throw new Error("denied");}};
  expect(read(unavailable).profiles).toEqual({});
  expect(write(unavailable,b.state.prefs)).toBe(false);
  expect(b.state.live.ratio).toBe(.64);
  expect(model).toEqual(before);
});
