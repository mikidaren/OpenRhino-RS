import {describe,expect,it} from "vitest";
import {PreviewBatchReuse} from "./previewBatchReuse";

const graph=(value:number,expression?:string)=>({
  nodes:[{id:"thickness",kind:"input.float_slider",params:{value:{kind:"Float",value}}},
    {id:"derived",kind:"solid.box",params:{height:{kind:"Float",value:3}}},
    {id:"other",kind:"solid.box",params:{height:{kind:"Float",value:2}}}],
  wires:[],
  ...(expression===undefined?{}:{parameterSurface:{schema:"tomo.blueprint.parameter-surface/1",parameters:[{formula:expression}]}}),
});
const chunks=[[{node:"derived",port:"geometry",body:"a"}],[{node:"other",port:"geometry",body:"b"}]];
describe("derived formula native preview receipts",()=>{
  it("does not reuse disconnected old geometry after a referenced public slider changes",()=>{
    const cache=new PreviewBatchReuse<string>(1000);
    cache.begin(graph(200,"2.8m + thickness"),chunks,.001).commit(["old derived","other"],1);
    expect(cache.begin(graph(400,"2.8m + thickness"),chunks,.001).reusable).toEqual([undefined,undefined]);
  });
  it("can reuse an identical formula snapshot and invalidates a changed formula",()=>{
    const cache=new PreviewBatchReuse<string>(1000);
    const previous=graph(200,"2.8m + thickness");
    cache.begin(previous,chunks,.001).commit(["derived","other"],1);
    const same=cache.begin(previous,chunks,.001);expect(same.reusable).toEqual(["derived","other"]);
    same.commit(["derived","other"],1);
    expect(cache.begin(graph(200,"3m + thickness"),chunks,.001).reusable).toEqual([undefined,undefined]);
  });
  it("keeps legacy wire-only reuse for graphs without formulas",()=>{
    const cache=new PreviewBatchReuse<string>(1000);
    cache.begin(graph(200),chunks,.001).commit(["unrelated","other"],1);
    expect(cache.begin(graph(400),chunks,.001).reusable).toEqual(["unrelated","other"]);
  });
});