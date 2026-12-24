import {expect,it,vi} from "vitest";
import {DocumentStore} from "../../documentStore";
import {WORLD_FRONT_CPLANE,WORLD_RIGHT_CPLANE,WORLD_TOP_CPLANE} from "../../../viewport/cplane";
import {bindCommandConstructionPlane} from "./bindCommandConstructionPlane";

it.each([true,false])("keeps CPlane navigation separate from model history only on a pristine Rhino document (%s)",pristineRhino=>{
  const store=new DocumentStore<null>();
  const cplaneRef={current:WORLD_TOP_CPLANE}, cplaneStackRef={current:{stack:[WORLD_TOP_CPLANE],index:0}};
  const ports={cplaneRef,cplaneStackRef,setCplane:vi.fn(),log:vi.fn(),pristineRhino:()=>pristineRhino,
    pushHistory:()=>{store.checkpoint(()=>null);}};
  const cplane=bindCommandConstructionPlane(ports);
  cplane.setCPlaneLive(WORLD_FRONT_CPLANE,"Front");
  cplane.setCPlaneLive(WORLD_RIGHT_CPLANE,"Right");
  expect(cplaneStackRef.current.index).toBe(2);
  expect(cplaneRef.current.name).toBe(WORLD_RIGHT_CPLANE.name);
  expect(store.hasHistory).toBe(!pristineRhino);
  expect(!!store.bindKernelReadProjectionV2("first")).toBe(pristineRhino);
});
