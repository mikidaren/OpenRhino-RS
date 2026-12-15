import { expect,it } from "vitest";
import { releaseLayerIsolation, stageLayerIsolation } from "./layerIsolation";

it("returns previous hides, preserves subsequent hides, and switches layers without overwriting ownership",()=>{
  const old={meshIds:["private"],curveIds:["hidden-curve"]};
  const a=stageLayerIsolation(old,{meshIds:["b","private"],curveIds:["hidden-curve","guide"]});
  expect(a.owned).toEqual({meshIds:["b"],curveIds:["guide"]});
  const during={...a.hidden,meshIds:[...a.hidden.meshIds,"late"]};
  const b=stageLayerIsolation(during,{meshIds:["a","private"],curveIds:["hidden-curve"]},a.owned);
  expect(b.hidden).toEqual({meshIds:["private","late","a"],curveIds:["hidden-curve"]});
  expect(releaseLayerIsolation(b.hidden,b.owned)).toEqual({meshIds:["private","late"],curveIds:["hidden-curve"]});
});

it("re-isolating the same layer preserves the same temporary ownership",()=>{
  const old={meshIds:["private"],curveIds:[]}, excluded={meshIds:["other","private"],curveIds:[]};
  const a=stageLayerIsolation(old,excluded);
  expect(stageLayerIsolation(a.hidden,excluded,a.owned)).toEqual(a);
});
