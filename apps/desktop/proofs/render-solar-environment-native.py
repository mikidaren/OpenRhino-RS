"""Actual production renderer GPU and GL evidence. Serve apps/desktop over localhost; run with URL /proofs/render-solar-environment-native.html and new output directory. Requires generated production render WASM."""
from playwright.sync_api import sync_playwright
from pathlib import Path
import sys,json
from PIL import Image,ImageChops
from io import BytesIO

url=sys.argv[1]
out=Path(sys.argv[2]);out.mkdir(exist_ok=False)
def diff(a,b):
    x=ImageChops.difference(a.convert("RGB"),b.convert("RGB"))
    return sum(1 for v in x.getdata() if max(v)>8)
def receipt(page):
    return page.evaluate("JSON.parse(JSON.stringify(proof.stats))")
def image(page,mode,name):
    page.evaluate("()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))")
    data=page.locator("canvas").screenshot(path=str(out/f"{mode}-{name}.png"))
    return Image.open(BytesIO(data))
results={}
with sync_playwright() as p:
    browser=p.chromium.launch(executable_path=r"C:\Program Files\Google\Chrome\Application\chrome.exe",headless=True,args=["--enable-unsafe-webgpu","--use-angle=d3d11","--no-first-run"])
    for mode in ["gpu","gl"]:
        page=browser.new_page(viewport={"width":350,"height":350})
        errors=[];page.on("pageerror",lambda e:errors.append(str(e)));page.on("console",lambda m:errors.append(m.text) if m.type=="error" else None)
        page.goto(url+f"?mode={mode}",wait_until="domcontentloaded")
        page.wait_for_function("window.proof!==undefined",timeout=60000)
        a=image(page,mode,"shadow-on"); initial=receipt(page)
        page.evaluate("proof.draw(false,1)"); off=image(page,mode,"shadow-off"); offStats=receipt(page)
        assert diff(a,off)>100,(mode,"shadow did not change",diff(a,off))
        # Unoccluded region remains just as bright with direct sunlight.
        assert max(abs(a.convert("RGB").getpixel((210,150))[i]-off.convert("RGB").getpixel((210,150))[i]) for i in range(3)) <= 3
        page.evaluate("proof.draw(false,-1)"); offMoved=image(page,mode,"off-sun-moved"); movedStats=receipt(page)
        page.evaluate("proof.draw(true,-1)"); changed=image(page,mode,"shadow-moved"); changedStats=receipt(page)
        assert diff(offMoved,changed)>100 and diff(a,changed)>100
        page.evaluate("proof.setSky('b'); proof.draw(true,-1)"); skySame=image(page,mode,"sky-same-size"); skySameStats=receipt(page)
        assert diff(skySame,changed)>1000
        page.evaluate("proof.setSky('c'); proof.draw(true,-1)"); skyResize=image(page,mode,"sky-resize"); skyResizeStats=receipt(page)
        assert diff(skyResize,skySame)>1000
        page.evaluate("proof.setSky('c',true); proof.draw(true,-1)"); full=image(page,mode,"sky-full"); fullStats=receipt(page)
        assert ImageChops.difference(skyResize.convert("RGB"),full.convert("RGB")).getbbox() is None,(mode,"sky-only differed from full update")
        if mode=="gpu":
            assert initial["depthPasses"] >= 1
            assert offStats["depthPasses"]==movedStats["depthPasses"]==initial["depthPasses"]
            assert changedStats["depthPasses"]==initial["depthPasses"]+1
            assert skySameStats["depthPasses"]==skyResizeStats["depthPasses"]==changedStats["depthPasses"]
            assert skySameStats["atlasUploads"]==skyResizeStats["atlasUploads"]==changedStats["atlasUploads"]
            assert skySameStats["skyAllocations"]==changedStats["skyAllocations"]
            assert skySameStats["bindGroups"]==changedStats["bindGroups"]
            assert skyResizeStats["skyAllocations"]==skySameStats["skyAllocations"]+1
            assert fullStats["atlasUploads"]==skyResizeStats["atlasUploads"]+1
        else:
            assert skySameStats["glTexture3DUploads"]==skyResizeStats["glTexture3DUploads"]==changedStats["glTexture3DUploads"]
            assert fullStats["glTexture3DUploads"]>skyResizeStats["glTexture3DUploads"]
        assert not errors,errors
        results[mode]={"shadowPixels":diff(a,off),"directionPixels":diff(a,changed),"skySamePixels":diff(skySame,changed),"skyResizePixels":diff(skyResize,skySame),"fullParityPixels":diff(skyResize,full),"initial":initial,"off":offStats,"offMoved":movedStats,"onMoved":changedStats,"skySame":skySameStats,"skyResize":skyResizeStats,"full":fullStats}
        page.close()
    browser.close()
(out/'summary.json').write_text(json.dumps(results,indent=2))
print(json.dumps(results,indent=2))
