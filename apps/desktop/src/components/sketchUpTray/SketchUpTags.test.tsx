import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { SketchUpTags, type SketchUpTagsProps } from "./SketchUpTags";

const nop=()=>{};
const props:SketchUpTagsProps={
  layers:[{name:"Default",color:"#abc",visible:true,locked:false},{name:"CAD_01",color:"#def",visible:false,locked:false}],
  activeLayer:"Default",language:"en",onSelectActiveLayer:nop,onToggleVisible:nop,onToggleLocked:nop,onChangeColor:nop,onAddLayer:nop,onDeleteLayer:nop,
};

it("shows only real tags, with accessible filtering, visibility and the current tag",()=>{
  const html=renderToStaticMarkup(<SketchUpTags {...props}/>);
  expect(html).toContain("Add Tag");
  expect(html).toContain('aria-label="Filter tags"');
  expect(html).toContain('aria-label="Hide Default"');
  expect(html).toContain('aria-label="Show CAD_01"');
  expect(html).toContain('aria-current="true">Default');
  expect(html).toContain('aria-label="Make CAD_01 current"');
  expect(html).not.toMatch(/DXF|Import CAD|Layer States|Delete tag/);
});

it("localizes Default without fabricating an additional tag",()=>{
  const html=renderToStaticMarkup(<SketchUpTags {...props} language="zh-CN"/>);
  expect(html).toContain('aria-current="true">默认');
  expect(html.match(/class="tomo-su-tags__row"/g)).toHaveLength(2);
});
