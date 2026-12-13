import {expect,it} from "vitest";
import {createSubDBoxCage} from "../core/geometry/subd";
import {scheduleVolume,volumeDisplay} from "./scheduleVolume";

it("does not turn an elevated open sheet into scheduled solid volume",()=>{
  const box=createSubDBoxCage(4,2,3);
  expect(scheduleVolume(8,{...box,faces:[box.faces[5]]})).toBeNull();
  expect(scheduleVolume(-24,box)).toBe(24);
  expect(scheduleVolume(8)).toBe(8);
  expect(volumeDisplay(0,0,1,"m³","measured only")).toBe("N/A");
  expect(volumeDisplay(24,1,2,"m³","measured only")).toBe("24.00 m³ (measured only 1/2)");
  expect(volumeDisplay(24,1,1,"m³","measured only")).toBe("24.00 m³");
});
