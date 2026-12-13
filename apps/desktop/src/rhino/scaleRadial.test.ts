import { expect, it } from "vitest";
import {applyInteractivePoint as pick, applyInteractiveTextInput as type, computeInteractivePreview as preview, startInteractiveSession as start} from "./interactive";

it("Scale Copy retries coincident references without silently multiplying size by 1e12", () => {
  const base = pick(start("Scale",{Copy:"Yes"},["m"]), [0,0,0],"Default",[]).session!;
  for (const value of ["0","-2"]) expect(type(base,value,[1,1,0],"Default",[]).status).toBe("continue");
  const retry = pick(base,[0,0,0],"Default",[]).session!;
  const target: [number,number,number] = [0,0,4];
  const reference = pick(retry,[0,2,0],"Default",[]);
  expect(reference.transformAction).toBeUndefined();
  const s = reference.session!;
  const ghost = preview(s,target,[{id:"m",name:"M",layer:"Default",color:[1,2,3],positions:[[1,2,3]],edges:[],indices:[],normals:[]}]);
  expect(ghost.meshes[0]?.positions).toEqual([[2,4,6]]);
  expect(pick(s,target,"Default",[]).transformAction).toMatchObject({kind:"scale",scaleFactor:2,copy:true,targetIds:["m"]});
});
