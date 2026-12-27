import {describe,it,expect} from "vitest";
import {Scene,Vector3} from "three";
import {createCadReferenceRenderOwner} from "./cadReferenceRenderOwner";
import type {NativeDwgOverlay,NativeDwgOverlayView} from "./nativeDwgReferenceOverlay";
const pin="1".repeat(64);
function sample():NativeDwgOverlayView {
 const vertices=new Float32Array([-2,-1,0,2,1,0]);const data=btoa(String.fromCharCode(...new Uint8Array(vertices.buffer)));
 const source:NativeDwgOverlay={schema:"tomoai.native-dwg-reference-overlay/1",attachment_id:"attachment-test",source_sha256:pin,source_units:"Unitless",physical_scale_verified:false,unitless_display_only:true,display_scale:1,source_bounds_xy:[98,199,102,201],raw_origin_xy:[100,200],projection:"native_visible_source_xy",groups:[{source_layer:"drawing-layer",rgb:[255,0,0],segment_count:1,positions_f32le_base64:data}],segment_count:1,native_display_curve_count:1,native_display_mesh_count:0,source_layer_count:1,source_block_definition_count:1,decoded_annotation_count:0,text_glyphs_rendered:false,source_unchanged:true,provider_calls:0,project_writes:0};
 return {source,shown:true};
}
describe("native drawing presentation ownership",()=>{
 it("preserves raw display placement and only highlights matching source receipt regions",()=>{
  const scene=new Scene(),owner=createCadReferenceRenderOwner(scene,()=>{}),view=sample();
  expect(owner.setNativeDwg(view)).toBe(true);expect(scene.children.length).toBe(1);expect(scene.children[0].position).toEqual(new Vector3(100,200,0));expect(owner.bounds()?.min).toEqual(new Vector3(98,199,0));
  owner.setNativeDwg({...view,region:{sourceSha256:"wrong",region:[99,199,101,201],label:"wrong",receiptSha256:pin}});expect(scene.children[0].children.length).toBe(1);
  owner.setNativeDwg({...view,region:{sourceSha256:pin,region:[99,199,101,201],label:"candidate",receiptSha256:pin}});expect(scene.children[0].children.length).toBe(2);
  owner.setNativeDwg({...view,selectedLayer:"other"});expect(scene.children[0].children[0].visible).toBe(false);
  owner.setNativeDwg({...view,selectedLayer:"drawing-layer"});expect(scene.children[0].children[0].visible).toBe(true);
  owner.setNativeDwg({...view,shown:false});expect(scene.children[0].visible).toBe(false);expect(owner.bounds()).toBeNull();
  owner.setNativeDwg(view);expect(scene.children[0].visible).toBe(true);expect(scene.children[0].children.length).toBe(1);
  owner.setNativeDwg(undefined);expect(scene.children.length).toBe(0);owner.dispose();
 });
});