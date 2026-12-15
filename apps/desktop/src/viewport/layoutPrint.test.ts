import { expect, it, vi } from "vitest";
import { layoutPrintCss, printLayoutSvg } from "./layoutPrint";

it("prints the selected physical sheet and waits for its isolated SVG image", async () => {
  expect(layoutPrintCss("A1")).toContain("@page { size: 841mm 594mm; margin: 0; }");
  const events: string[] = [];
  let decoded!: () => void;
  const imageReady = new Promise<void>(ok => { decoded = ok; });
  const host = new EventTarget();
  const view = Object.assign(host,{
    document:{
      createElement:(tag:string)=>({
        setAttribute:vi.fn(), appendChild:vi.fn(), decode:()=>imageReady,
        remove:()=>events.push("remove "+tag),
      }),
      head:{appendChild:()=>events.push("page styles")},
      body:{appendChild:()=>events.push("isolated sheet")},
    },
    print:()=>events.push("native print"),
  }) as unknown as Window;
  const pending = printLayoutSvg("A4",'<svg xmlns="http://www.w3.org/2000/svg"/>',view);
  expect(events).toEqual(["page styles","isolated sheet"]);
  decoded();
  await pending;
  expect(events[events.length-1]).toBe("native print");
  host.dispatchEvent(new Event("afterprint"));
  expect(events.slice(-2)).toEqual(["remove style","remove div"]);
});
