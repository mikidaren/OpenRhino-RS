import { afterEach, describe, expect, it, vi } from "vitest";
import { readGrasshopperFile } from "./readGrasshopperFile";

const declaration = '<?xml version="1.0" encoding="utf-8"?>';
const archive = [
  '<Archive name="Root"><chunks count="1"><chunk name="Definition"><chunks count="1">',
  '<chunk name="DefinitionObjects"><items count="1"><item name="ObjectCount" type_code="3">1</item></items>',
  '<chunks count="1"><chunk name="Object" index="0"><items count="2">',
  '<item name="GUID" type_code="9">12345678-1234-4abc-8123-876543210000</item>',
  '<item name="Name" type_code="10">Number Slider</item></items><chunks count="1">',
  '<chunk name="Container"><items count="2">',
  '<item name="InstanceGuid" type_code="9">12345678-1234-4abc-8123-876543210001</item>',
  '<item name="Name" type_code="10">Number Slider</item></items><chunks count="1"><chunk name="Slider">',
  '<items count="3"><item name="Value" type_code="6">2.5</item>',
  '<item name="Min" type_code="6">-5</item><item name="Max" type_code="6">7</item></items>',
  '</chunk></chunks></chunk></chunks></chunk></chunks></chunk></chunks></chunk></chunks></Archive>',
].join("");
const sample=declaration+archive;
const utf8=(xml:string)=>new TextEncoder().encode(xml);
function utf16(xml:string,little:boolean){
  const bytes=new Uint8Array((xml.length+1)*2), view=new DataView(bytes.buffer);
  view.setUint16(0,0xfeff,little);
  for(let i=0;i<xml.length;i++)view.setUint16((i+1)*2,xml.charCodeAt(i),little);
  return bytes;
}
const sample16=sample.replace("utf-8","UTF-16");

function observeXmlParser() {
  // The converter still consumes the real GHX. Browser tests exercise the DOM parser itself.
  const parse=vi.fn((_source:string,_type:string)=>({getElementsByTagNameNS:()=>[]}));
  vi.stubGlobal("DOMParser",class { parseFromString=parse; });
  return parse;
}
afterEach(()=>vi.unstubAllGlobals());
describe("Grasshopper XML file boundary",()=>{
  it.each([
    ["UTF-8",utf8(sample),sample],
    ["UTF-8 BOM",utf8("\uFEFF"+sample),sample],
    ["UTF-16LE BOM",utf16(sample16,true),sample16],
    ["UTF-16BE BOM",utf16(sample16,false),sample16],
    ["declaration text in a comment",utf8(declaration+"<!-- Example: <!DOCTYPE Archive> -->"+archive),
      declaration+"<!-- Example: <!DOCTYPE Archive> -->"+archive],
  ] as const)("retains the authored Slider value for %s",async (_label,bytes,source)=>{
    const parse=observeXmlParser();
    const result=await readGrasshopperFile(new File([bytes],"value.ghx"));
    expect(parse).toHaveBeenCalledTimes(1);
    expect(parse).toHaveBeenCalledWith(source,"application/xml");
    expect(result.unmappedCount).toBe(0);
    const sliders=result.graph.nodes.filter(node=>node.kind==="input.float_slider");
    expect(sliders).toHaveLength(1);
    expect(sliders[0].params.value).toEqual({kind:"Float",value:2.5});
  });
  it("rejects a real document type after a comment before any browser parser call",async()=>{
    const parse=observeXmlParser();
    const xml=declaration+"<!-- Documentation: <!DOCTYPE Archive> --><!DOCTYPE Archive>"+archive;
    await expect(readGrasshopperFile(new File([utf16(xml,true)],"doctype.ghx"))).rejects.toThrow("GHX document types are not supported");
    expect(parse).not.toHaveBeenCalled();
  });
});
