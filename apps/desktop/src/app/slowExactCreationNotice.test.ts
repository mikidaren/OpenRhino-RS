import {expect,it,vi} from "vitest";
import {slowExactCreationNotice} from "./slowExactCreationNotice";
it("only announces a genuinely slow, still-current capture",()=>{
  vi.useFakeTimers();
  try{
    const report=vi.fn();let current=true;
    const cancel=slowExactCreationNotice(()=>current,report);cancel();vi.advanceTimersByTime(200);expect(report).not.toHaveBeenCalled();
    slowExactCreationNotice(()=>current,report);current=false;vi.advanceTimersByTime(200);expect(report).not.toHaveBeenCalled();
    current=true;slowExactCreationNotice(()=>current,report);vi.advanceTimersByTime(200);expect(report).toHaveBeenCalledTimes(1);
  }finally{vi.useRealTimers();}
});
