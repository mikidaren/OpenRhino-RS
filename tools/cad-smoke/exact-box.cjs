// Serve VITE_PRISM_WASM=1 build, then optionally a separate default build.
// node tools/cad-smoke/exact-box.cjs 16718 [16717]  (127.0.0.1 only)
// Requires playwright-core and CHROMIUM_PATH, or Playwright's installed binary.
const { chromium } = require("playwright-core"), fs = require('fs'), assert = require('assert/strict');
(async () => {
    const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
    try {
        let valid;
        async function smoke(port, disabled = false) {
            assert.ok(Number.isInteger(port) && port > 0 && port < 65536);
            const p = await b.newPage({ viewport: { width: 1366, height: 760 }, deviceScaleFactor: .65, acceptDownloads: true });
            const errors = [];
            p.on('pageerror', e => errors.push(e.message));
            await p.route('**/*', r => r.request().url().startsWith('http://127.0.0.1:' + port + '/') ? r.continue() : r.abort());
            p.setDefaultTimeout(45000);
            await p.addInitScript(() => {
                window.resizeRequests = 0;
                const text = File.prototype.text;
                File.prototype.text = async function() {
                    const content = await text.call(this);
                    if (this.name === "slow-exact.tomo3d.json") {
                        await new Promise(resolve => { window.releaseOldOpen = resolve; });
                        window.oldOpenReadFinished = true;
                    }
                    return content;
                };
                const post = Worker.prototype.postMessage;
                Worker.prototype.postMessage = function (data, ...rest) {
                    if (data?.input?.includes("resizeFace")) window.resizeRequests++;
                    if (window.holdResize && (data?.input?.includes("resizeFace") || data?.input?.includes('"translate"'))) {
                        window.releaseResize = () => post.call(this, data, ...rest);
                        return;
                    }
                    post.call(this, data, ...rest);
                };
            });
            await p.addInitScript(()=>{
                window.exactScenes=[];
                const events=window.__THREE_DEVTOOLS__=new EventTarget();
                events.addEventListener("observe",e=>{if(e.detail.isScene)window.exactScenes.push(e.detail)});
            });
            await p.goto('http://127.0.0.1:' + port + '/');
            const cmd = p.locator('.command-bar__input'), canvas = p.locator('.viewport3d canvas').first(), wait = (n = 320) => p.waitForTimeout(n), btn = name => p.getByRole('button', { name, exact: true }).first();
            const logs = async () => (await p.locator('.command-bar__log-text').allTextContents()).slice(-4);
            const run = async (s) => { await cmd.fill(s); await cmd.press('Enter'); await wait(); const a = await logs(); console.log(s, a.at(-1)); return a.at(-1); };
            const save = async () => { let d = p.waitForEvent('download'); await btn('Save').evaluate(e => e.click()); return JSON.parse(fs.readFileSync(await (await d).path())); };
            const geom = j => j.meshes.map(m => [m.id, m.positions, m.indices]);
            const dims = m => [0, 1, 2].map(i => [Math.min(...m.positions.map(v => v[i])), Math.max(...m.positions.map(v => v[i]))]);
            await cmd.waitFor();
            await canvas.waitFor();
            const open = async (d) => { await p.locator('input[aria-label="Open TOMO3D project"]').setInputFiles({ name: "probe.tomo3d.json", mimeType: "application/json", buffer: Buffer.from(JSON.stringify(d)) }); await wait(1100); console.log(await logs()); };
            if(!disabled && process.env.SELECTION_HISTORY_ONLY==="1") {
                await require("./selection-history.cjs")({run,save,assert});
                assert.deepEqual(errors,[]);await p.close();return;
            }
            if(!disabled && process.env.PICK_RECT_ONLY==="1") {
                await require("./pick-rect.cjs")({p,run,open,canvas,wait,cmd,assert});
                assert.deepEqual(errors,[]);await p.close();return;
            }
            if(!disabled && process.env.RECT_ONLY==="1") {
                await require("./rect-exact.cjs")({p,run,save,open,canvas,wait,cmd,assert});
                assert.deepEqual(errors,[]);await p.close();return;
            }
            if(!disabled && process.env.PAIR_ONLY==="1") {
                await require("./pair-exact.cjs")({p,run,save,open,canvas,wait,cmd,assert});
                assert.deepEqual(errors,[]);await p.close();return;
            }
            if(!disabled && process.env.CPLANE_ONLY==="1") {
                await require("./cplane-exact.cjs")({p,run,save,open,canvas,wait,assert});
                assert.deepEqual(errors,[]);await p.close();return;
            }
            if(!disabled && process.env.STORE_ONLY==="1") {
                await run("Box 4 3 2");
                const before=await save();
                await run("SetMaterial r=220 g=20 b=40 Roughness=0.33");
                const edited=await save();
                assert.deepEqual(edited.meshes[0].color,[220,20,40]);
                assert.equal(edited.archPropsMap[edited.meshes[0].id].customColor,"#dc1428");
                await run("Undo");
                const undo=await save();
                console.log("material before/edit/undo", [before,edited,undo].map(d=>d.meshes[0]?.color));
                assert.deepEqual(undo.meshes,before.meshes);
                assert.deepEqual(undo.archPropsMap,before.archPropsMap);
                await run("Redo");
                const redo=await save();
                assert.deepEqual(redo.meshes,edited.meshes);
                assert.deepEqual(redo.archPropsMap,edited.archPropsMap);
                assert.deepEqual(errors,[]);
                console.log("PASS SetMaterial one document change incl. display + properties");
                await p.close();
                return;
            }
            if(!disabled && process.env.DIRECT_ONLY==="1") {
                await require("./direct-exact.cjs")({p,run,save,open,cmd,dims,assert});
                assert.deepEqual(errors,[]);
                await p.close();
                return;
            }
            if(!disabled && process.env.TRANSLATE_ONLY==="1") {
                await require("./translate-exact.cjs")({p,run,save,open,canvas,wait,cmd,assert});
                assert.deepEqual(errors,[]);
                await p.close();
                return;
            }
            if(process.env.STEP_EXPORT_ONLY==="1") {
                await require("./step-exact.cjs")({p,run,open,save,cmd,assert,disabled});
                assert.deepEqual(errors,[]);await p.close();return;
            }
            if(process.env.POINTER_ONLY==="1") {
                await require("./pointer-owner.cjs")({p,run,save,open,canvas,wait,assert});
                assert.deepEqual(errors,[]);await p.close();return;
            }
            if(process.env.NORMAL_ONLY==="1") {
                await require("./normal-exact.cjs")({p,run,save,open,canvas,wait,cmd,assert});
                assert.deepEqual(errors,[]);
                await p.close();return;
            }
            if(process.env.HANDLES_ONLY==="1") {
                await require("./handles-exact.cjs")({p,run,save,open,canvas,wait,cmd,assert,disabled});
                assert.deepEqual(errors,[]);
                await p.close();
                return;
            }
            if(!disabled && process.env.SPLIT_ONLY==="1") {
                await require("./split-exact.cjs")({p,run,save,open,canvas,wait,cmd,assert});
                assert.deepEqual(errors,[]);
                await p.close();
                return;
            }
            if(process.env.CREATE_ONLY==="1") {
                await require("./create-exact.cjs")({p,run,save,open,canvas,wait,cmd,assert,disabled});
                assert.deepEqual(errors,[]);
                await p.close();
                return;
            }
            if(process.env.MIGRATE_ONLY==="1") {
                valid=await require("./migrate-exact.cjs")({p,run,save,open,canvas,wait,cmd,assert,disabled,valid});
                assert.deepEqual(errors,[]);
                await p.close();
                return;
            }
            if(!disabled && (process.env.MULTI_ONLY==="1" || process.env.MOVE_ONLY==="1")) {
                await require("./multi-exact.cjs")({p,run,save,open,canvas,wait,cmd,assert});
                assert.deepEqual(errors,[]);
                await p.close();
                return;
            }
            if(process.env.FRONT_ONLY==="1") {
                await require("./front-exact.cjs")({p,run,save,open,canvas,wait,cmd,assert});
                assert.deepEqual(errors,[]);await p.close();return;
            }
            if(!disabled && process.env.PIERCED_SIDE_ONLY==="1") {
                await require("./pierced-side-exact.cjs")({p,run,save,open,canvas,wait,cmd,assert});
                assert.deepEqual(errors,[]);await p.close();return;
            }
            if(process.env.HOLES_ONLY==="1") {
                await require("./holes-exact.cjs")({p,run,save,open,canvas,wait,cmd,assert,disabled});
                assert.deepEqual(errors,[]);
                await p.close();
                return;
            }
            if(!disabled && process.env.HOLE_ONLY==="1") {
                await require("./pierced-prism.cjs")({p,run,save,open,canvas,wait,cmd,assert});
                assert.deepEqual(errors,[]);
                await p.close();
                return;
            }
            if(!disabled && process.env.PROFILE_ONLY==="1") {
                await require("./profile-prism.cjs")({p,run,save,open,canvas,wait,assert});
                assert.deepEqual(errors,[]);
                await p.close();
                return;
            }
            if(!disabled && process.env.PLACED_ONLY==="1") {
                await require("./placed-box.cjs")({p,run,save,open,canvas,wait,assert});
                assert.deepEqual(errors,[]);
                await p.close();
                return;
            }
            async function rejectImports() {
                await run('Box Width=3 Depth=3 Height=3 Center=0,0,1.5');
                const baseline = await save();
                assert.equal(baseline.schemaVersion, 2);
                const same = async () => { const cur = await save(); for (const d of [cur, baseline])
                    delete d.savedAt; assert.deepEqual(cur, baseline); };
                for (const kind of (disabled ? ["disabled"] : ["point", "identity", "forgedFace"])) {
                    const bad = structuredClone(valid), body = bad.exactBodies[0].body;
                    if (kind === "point")
                        body.solid.faces[0].surface.control_points[0].pos.x += 1;
                    if (kind === "identity")
                        body.shellId = "other";
                    if (kind === "forgedFace")
                        body.solid.faces[0].faceId = "other/face/x+";
                    await open(bad);
                    await same();
                    console.log('PASS old scene', kind);
                }
            }
            if (disabled) {
                await run("ExactBox 6 4 3");
                await p.getByText(/kernelUnavailable/).first().waitFor();
                assert.equal((await save()).meshes.length, 0);
                await rejectImports();
                assert.deepEqual(errors, []);
                return;
            }
            await run("ExactBox 6 4 3");
            await p.getByText(/Rust Prism · 72/).first().waitFor();
            const before = await save();
            assert.equal(before.schemaVersion, 3);
            assert.equal(before.meshes.length, 1);
            assert.equal(before.exactBodies.length, 1);
            const body = d => d.exactBodies[0].body;
            const face = async (xx = .54, yy = .53) => { const c = await canvas.boundingBox(); await p.keyboard.down('Control'); await p.keyboard.down('Shift'); await p.mouse.click(c.x + c.width * xx, c.y + c.height * yy); await p.keyboard.up('Shift'); await p.keyboard.up('Control'); await wait(500); const v = (await logs()).at(-1); console.log('face', v); assert.match(v, /Sub-object selected: Face/); };
            const top = async () => { await run('Top'); await run('ZE'); await wait(800); await face(); };
            await top();
            const preview = p.locator('[data-exact-preview="ready"]');
            const checkShell = async (expectedTop) => {
                const id = body(before).shellId;
                await p.waitForTimeout(850); // include the settled renderer
                const shells = await p.evaluate(id => {
                    const heights = [];
                    for (const scene of window.exactScenes) scene.traverseVisible(node => {
                        if (!node.isMesh || node.userData.meshId !== id) return;
                        const positions = node.geometry.getAttribute("position");
                        let z = -Infinity;
                        for(let i=0;i<positions.count;i++) z=Math.max(z, positions.getZ(i));
                        heights.push(z);
                    });
                    return heights;
                }, id);
                console.log("visible shell tops",shells);
                assert.deepEqual(shells,[expectedTop]);
            };
            await checkShell(3);
            await run("ExactResize -1 Preview");
            await preview.waitFor({timeout:6000});
            await checkShell(2);
            assert.deepEqual(body(await save()),body(before));
            await cmd.press("Escape");
            await preview.waitFor({state:"hidden"});
            await checkShell(3);
            assert.deepEqual(geom(await save()),geom(before));
            // The worker reply, not a second resize at confirmation, is committed.
            await run("ExactResize -1 Preview");
            await preview.waitFor();
            const count=await p.evaluate(()=>window.resizeRequests);
            await preview.getByRole("button",{name:"Confirm"}).press("Enter");
            await preview.waitFor({state:"hidden"});
            assert.equal(await p.evaluate(()=>window.resizeRequests),count);
            await p.getByText(/Rust Prism · 48/).first().waitFor();
            const after = await save();
            valid = after;
            assert.deepEqual(dims(after.meshes[0])[2], [0, 2]);
            console.log('edited', dims(after.meshes[0]), await logs());
            assert.notDeepEqual(body(before), body(after));
            assert.equal(body(before).shellId, body(after).shellId);
            await run("Undo");
            assert.deepEqual(body(await save()), body(before));
            await run("Redo");
            assert.deepEqual(body(await save()), body(after));
            await top();
            await run("ExactResize 1 Preview");
            await preview.waitFor();
            const invalid=structuredClone(after);
            invalid.exactBodies[0].body.shellId="stale";
            await open(invalid);
            // Early codec rejection may happen before the app's project-open transaction.
            if(await preview.count()) await preview.getByRole("button",{name:"Cancel"}).click();
            assert.deepEqual(body(await save()),body(after));
            await top();
            await run("ExactResize 1 Preview");
            await preview.waitFor();
            const forged = structuredClone(after);
            forged.meshes[0].positions[0][0] = 999;
            await open(forged);
            await preview.waitFor({state:"hidden"});
            await checkShell(2);
            const reread = await save();
            assert.deepEqual(geom(after), geom(reread));
            assert.deepEqual(body(after), body(reread));
            // A superseded File.text must not replace or cancel the newer document's preview.
            await p.locator('input[aria-label="Open TOMO3D project"]').setInputFiles({
                name: "slow-exact.tomo3d.json", mimeType: "application/json",
                buffer: Buffer.from(JSON.stringify(before)),
            });
            await p.waitForFunction(() => !!window.releaseOldOpen);
            await open(after);
            await top();
            await run("ExactResize 1 Preview");
            await preview.waitFor();
            await p.evaluate(() => window.releaseOldOpen());
            await p.waitForFunction(() => window.oldOpenReadFinished);
            await checkShell(3);
            assert.equal(await preview.count(), 1);
            assert.deepEqual(body(await save()), body(after));
            await preview.getByRole("button", { name: "Cancel" }).click();
            await checkShell(2);
            console.log("PASS stale open leaves current Rust preview and saved body intact");
            await top();
            await run("ExactResize 1");
            await wait(400);
            assert.deepEqual(body(await save()), body(before));
            await top();
            // A pick on a speculative triangle cancels it; that hit cannot edit the owner.
            await run("ExactResize -1 Preview");
            await preview.waitFor();
            const bounds=await canvas.boundingBox();
            await p.keyboard.down("Control"); await p.keyboard.down("Shift");
            await p.mouse.click(bounds.x+bounds.width*.55,bounds.y+bounds.height*.52);
            await p.keyboard.up("Shift"); await p.keyboard.up("Control");
            await preview.waitFor({state:"hidden",timeout:4000});
            await checkShell(3);
            await run("ExactResize -1");
            assert.deepEqual(body(await save()),body(before));
            await top();
            await p.evaluate(() => window.holdResize = true);
            await run("ExactResize -1 Preview");
            await p.waitForFunction(()=>!!window.releaseResize);
            await cmd.press("Escape");
            await p.evaluate(()=>{window.releaseResize();window.releaseResize=null;});
            await checkShell(3);
            assert.equal(await preview.count(),0);
            assert.deepEqual(body(await save()),body(before));
            await run("ExactResize -1");
            await p.waitForFunction(() => !!window.releaseResize);
            await run("SelAll");
            await run("Lock");
            await p.evaluate(() => window.releaseResize());
            await wait(800);
            console.log("delayed", await logs());
            assert.deepEqual(body(await save()), body(before));
            await run("PushPull Distance=2");
            await run("ExactResize 1");
            assert.deepEqual(body(await save()), body(before));
            assert.deepEqual(errors, []);
            await p.reload();
            await cmd.waitFor();
            await canvas.waitFor();
            await rejectImports();
            assert.deepEqual(errors, []);
            await p.close();
        }
        await smoke(Number(process.argv[2]));
        const disabledPorts=process.env.STEP_EXPORT_ONLY==="1" ? process.argv.slice(3) : process.argv.slice(3,4);
        for(const port of disabledPorts) await smoke(Number(port), true);
        console.log("Exact box pilot passed");
    }
    finally {
        await b.close();
    }
})().catch(e => { console.error(e); process.exitCode = 1; });
