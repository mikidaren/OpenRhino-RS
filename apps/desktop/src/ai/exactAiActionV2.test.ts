import {describe,expect,it,vi} from "vitest";
import {prepareExactAiActionV2} from "./exactAiActionV2";

const metres={unit:"m",width:4,depth:3,height:2} as const;
describe("acknowledged exact AI Box action",()=>{
  it("awaits the one write; repeat confirmation cannot submit another",async()=>{
    let ack!:(result:string)=>void;
    const execute=vi.fn(()=>new Promise<string>(resolve=>ack=resolve));
    const action=prepareExactAiActionV2(metres,execute,()=>true,()=>true)!;
    const pending=action.confirm();
    expect(execute).toHaveBeenCalledWith("Width=4m Depth=3m Height=2m",expect.any(Function));
    expect(await action.confirm()).toBe("expired");
    ack("published");
    expect(await pending).toBe("published");
    expect(execute).toHaveBeenCalledTimes(1);
  });
  it("refuses unreasonable input, cancelled plans and stale revisions before mutation",async()=>{
    const execute=vi.fn(async()=>"published");
    expect(prepareExactAiActionV2({...metres,width:NaN},execute,()=>true,()=>true)).toBeUndefined();
    const stale=prepareExactAiActionV2(metres,execute,()=>false,()=>true)!;
    expect(await stale.confirm()).toBe("expired");
    const cancelled=prepareExactAiActionV2(metres,execute,()=>true,()=>true)!;
    cancelled.cancel();
    expect(await cancelled.confirm()).toBe("expired");
    expect(execute).not.toHaveBeenCalled();
  });
  it("never claims success after rejection, uncertainty, or a project switch",async()=>{
    expect(await prepareExactAiActionV2(metres,async()=>"rejected",()=>true,()=>true)!.confirm()).toBe("refused");
    expect(await prepareExactAiActionV2(metres,async()=>"quarantined",()=>true,()=>true)!.confirm()).toBe("unconfirmed");
    expect(await prepareExactAiActionV2(metres,async()=>"published",()=>true,()=>false)!.confirm()).toBe("expired");
  });
});
