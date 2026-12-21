"""Physical clicks and exact-worker receipts for the three U6a curve commands."""
import argparse
import os
import runpy
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

obs = runpy.run_path(str(Path(__file__).with_name("exact-interactions.py")))["OBSERVE"]
obs += r"""
proof.pathGuide = () => {
  for(const [scene,{canvas}] of proof.frames) {
    if(!canvas.isConnected) continue;
    const guide=scene.getObjectByName('preview_guide_0');
    if(guide?.visible && guide.material?.isLineDashedMaterial) {
      return Array.from(guide.geometry.getAttribute('position').array);
    }
  }
  return null;
};
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    args = parser.parse_args()
    if urlsplit(args.url).hostname not in {"localhost", "127.0.0.1", "::1"}:
        parser.error("Use a loopback URL.")
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
                                    args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        page = browser.new_page(viewport={"width": 1550, "height": 950}, locale="en-US")
        page.add_init_script(obs)
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.goto(args.url)
        command = page.locator(".command-bar__input")
        canvas = page.locator(".viewport3d canvas").first
        expect(canvas).to_be_visible(timeout=30000)

        def type_command(value):
            if command.evaluate("el=>el.readOnly"):
                command.focus()
                command.evaluate("""(el,value)=>{el.select(); const d=new DataTransfer();d.setData('text/plain',value);
                      el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""", value)
                expect(command).to_have_value(value)
            else:
                command.fill(value)
            command.press("Enter")

        def viewport_point(x,y):
            rect = canvas.bounding_box()
            return rect["x"] + x*rect["width"], rect["y"] + y*rect["height"]

        def click_canvas(x,y):
            page.mouse.click(*viewport_point(x,y))

        def start_from_palette(name):
            if name == "Polyline":
                action = page.locator('[data-slot-id="lines"] button.rhino-sidebar-btn')
            else:
                page.locator('[data-slot-id="curves"] button.rhino-left-palette__corner').click()
                flyout = page.locator('[data-flyout-group="curves"]')
                expect(flyout).to_be_visible()
                cell = "curves-1-1" if name=="Curve" else "curves-1-2"
                action = flyout.locator(f'[data-item-id="{cell}"] button.rhino-left-palette__action')
            expect(action).to_be_visible()
            assert action.get_attribute("aria-disabled") != "true", name
            action.click()
            prompt = page.locator(".command-bar__prompt-text")
            expect(prompt).to_have_text({
                "Polyline":"Polyline: First polyline vertex",
                "Curve":"Curve: First control point",
                "InterpCrv":"InterpCrv: First point to interpolate",
            }[name], timeout=10000)
            return prompt

        def witness_hover():
            page.mouse.move(*viewport_point(.46,.48))
            before = page.wait_for_function("()=>proof.pathGuide()",timeout=10000).json_value()
            page.mouse.move(*viewport_point(.58,.42))
            after = page.wait_for_function("before=>{const now=proof.pathGuide();"
                +"return now&&JSON.stringify(now)!==JSON.stringify(before)?now:null}",arg=before,timeout=10000).json_value()
            assert before[:3] == after[:3] and before[3:] != after[3:], (before,after)
            return {"anchor":before[:3],"hoverA":before[3:],"hoverB":after[3:]}

        def writes(mark):
            return page.evaluate("m=>proof.calls.slice(m).filter(c=>c.request.op==='execute')", mark)

        for name, mode in [("Polyline", None), ("Curve", "controls"), ("InterpCrv", "interpolate")]:
            mark = page.evaluate("proof.calls.length")
            prompt=start_from_palette(name)
            click_canvas(.40, .55)
            expect(prompt).to_contain_text("Next")
            hover=witness_hover()
            click_canvas(.46, .48)
            click_canvas(.54, .48)
            click_canvas(.60, .55)
            assert not writes(mark), f"{name} wrote before Enter"
            page.keyboard.press("Enter")
            typ = "polyline" if mode is None else "nurbs_curve"
            page.wait_for_timeout(650); print("STEPS", name, page.locator(".command-bar__log-text").all_text_contents(), page.evaluate("m=>proof.calls.slice(m).map(c=>[c.request,c.reply.ok,c.reply.error,c.reply.result?.command])",mark), flush=True)
            state = page.wait_for_function("""([m,t])=>proof.calls.slice(m).find(c=>c.request.op==='execute'&&
                c.request.command?.type===t&&c.reply.ok)""", arg=[mark,typ], timeout=30000).json_value()
            entity = state["request"]["command"]["id"]
            if mode is not None:
                prepared = page.wait_for_function("""([m,mode,id])=>proof.calls.slice(m).find(c=>
                  c.request.op==='prepare_surface_feature'&&c.request.feature?.mode===mode&&
                  c.request.feature.bodyId===id&&c.reply.ok)""", arg=[mark,mode,entity]).json_value()
                assert prepared["reply"]["revision"] == state["request"]["expectedRevision"]
                authored = [[point[axis] for axis in ("x","y","z")]
                            for point in prepared["request"]["feature"]["points"]]
                controls = [point[:3] for point in state["request"]["command"]["controls"]]
                assert len(authored) == 4 and len(controls) == 4
                if mode == "controls":
                    assert controls == authored, (controls,authored)
                else:
                    assert controls[0] == authored[0] and controls[-1] == authored[-1]
                    assert controls[1:-1] != authored[1:-1], (controls,authored)
            page.wait_for_function("""([id,rev])=>proof.calls.some(c=>c.request.op==='read'&&c.reply.ok&&
                c.reply.revision===rev&&c.reply.result.views.some(v=>v.entityId===id))""",
                arg=[entity,state["reply"]["revision"]])
            assert len(writes(mark)) == 1
            print(f"{name} palette first phase, actual moving viewport guide {hover}, native revision {state['reply']['revision']}",flush=True)
            type_command("Undo")
            page.wait_for_function("""([m,id,rev])=>proof.calls.slice(m).some(c=>c.request.op==='read'&&c.reply.ok&&
                c.reply.revision===rev+1&&!c.reply.result.views.some(v=>v.entityId===id))""",
                arg=[mark,entity,state["reply"]["revision"]])

        mark = page.evaluate("proof.calls.length")
        start_from_palette("Curve")
        click_canvas(.43, .55)
        click_canvas(.50, .49)
        page.keyboard.press("Escape")
        expect(page.locator(".command-bar__prompt-text")).to_have_count(0)
        page.wait_for_function("()=>!proof.pathGuide()",timeout=10000)
        assert not writes(mark)
        assert not errors, errors
        print("PASS: Polyline, Curve and InterpCrv physical picks; exact preparation, one publish/Undo, Escape without writes")
        browser.close()


if __name__ == "__main__":
    main()
