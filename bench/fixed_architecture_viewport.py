#!/usr/bin/env python3
"""Measure fixed native buildings in real production Chromium/SwiftShader.

The page opens the exact native archive through the real workbench file picker,
orbits via actual RMB input, downloads a save, then reopens and re-saves it in a
fresh process. A strict native compact re-import proves the save/cold save
match the original fixture bytes; no display mesh replaces native topology.
"""
import argparse
import hashlib
import json
import math
import os
import platform
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import time
from playwright.sync_api import expect, sync_playwright

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
BASE = runpy.run_path(str(HERE / 'b4_browser.py'))
observe = (HERE / 'fixed_architecture_viewport_observer.js').read_text()
BASE['Workbench'].__init__.__globals__['OBSERVE'] = observe
COUNTS = (200, 1500, 10000)
MIB = 1024**2
BUDGETS = json.loads((HERE / 'fixed_architecture_viewport_budgets.json').read_text())


def check(condition, message):
    if not condition:
        raise ValueError(message)


def sha(path):
    with path.open('rb') as file:
        return hashlib.file_digest(file, 'sha256').hexdigest()


def emit(path, data):
    temp = path.with_suffix('.tmp')
    temp.write_text(json.dumps(data, indent=2, allow_nan=False) + '\n')
    temp.replace(path)


def dist_stats(values):
    check(values and all(math.isfinite(v) and v >= 0 for v in values),
          f'invalid/empty measurement distribution: {len(values)} values')
    ordered = sorted(values)
    p = lambda q: ordered[math.ceil(len(ordered) * q) - 1]
    return {'samples': len(ordered), 'min': ordered[0], 'p50': p(.5),
            'p95': p(.95), 'max': ordered[-1]}


class Workbench(BASE['Workbench']):
    def load_exact(self, source, count, revision):
        mark = self.mark()
        start = BASE['now']()
        self.page.evaluate('count => b4.armDraw(count)', count)
        self.page.locator('input[type=file][accept*=".3dm"]').set_input_files(str(source))
        stage = self.receipt(mark, 'stage_open', revision)
        expect(self.page.locator('.command-bar__log-text').filter(has_text=source.name)).to_be_visible(timeout=120000)
        read = self.receipt(mark, 'read', revision)
        self.fit()
        try:
            draw = self.wait('()=>b4.arm.done')
        except Exception:
            max_drawn = self.page.evaluate('b4.arm?.maxSubmitted')
            raise RuntimeError(f'no fitted perspective paint submitted all {count} native bodies (max {max_drawn})')
        wall = BASE['now']() - start
        arm_start = self.page.evaluate('b4.arm.start')
        return {'wallMs': wall, 'toFullDrawMs': draw['at'] - arm_start,
                'stageRpcMs': stage['rpcMs'], 'readRpcMs': read['rpcMs'],
                'readReplyCodeUnits': read['replyCodeUnits'], 'revision': revision, 'draw': draw}

    def orbit_exact(self):
        # Same physical scripted motion as B4. Frame starts include actual
        # browser/input scheduling; draw submission is a separate CPU metric.
        self.fit()
        box = self.canvas.bounding_box()
        x = box['x'] + box['width']*.50
        y = box['y'] + box['height']*.48
        before = self.page.evaluate('b4.pose()')
        self.page.mouse.move(x, y)
        self.page.evaluate('b4.startOrbit()')
        self.page.mouse.down(button='right')
        try:
            for i in range(1, 181):
                t = i / 180
                self.page.mouse.move(x + 160*t, y + 32*math.sin(t*math.pi))
                time.sleep(1/60)
        finally:
            self.page.mouse.up(button='right')
        o = self.page.evaluate('b4.finishOrbit()')
        after = self.page.evaluate('b4.pose()')
        check(before != after, 'physical RMB motion did not move the camera')
        check(len(o['frames']) >= BUDGETS['minOrbitIntervalsPerRepeat'], 'too few actual perspective render intervals')
        return {'cameraBefore': before, 'cameraAfter': after, 'rendererCadence': dist_stats(o['frames']),
                'cpuSubmit': dist_stats(o['submit']), 'drawCalls': dist_stats(o['calls']),
                'triangles': dist_stats(o['triangles']), 'lines': dist_stats(o['lines']),
                'frameMs': o['frames'], 'submitMs': o['submit'], 'elapsedMs': o['end']-o['start'],
                'effectiveDpr': sorted(set(o['effectiveDpr'])), 'inputSteps': 180, 'inputSleepMs': 1000/60}

    def download_exact(self, path):
        start = BASE['now']()
        with self.page.expect_download(timeout=180_000) as event:
            self.issue('Save File=' + path.name)
        event.value.save_as(path)
        return {'wallMs': BASE['now']()-start, 'file': path.name, 'bytes': path.stat().st_size,
                'sha256': sha(path)}


def source_envelope(source, template, revision, destination):
    # Stream the opaque source bytes into the real v2 save envelope. One
    # complete read is only necessary for the re-saved JS project, not here.
    check(template.get('schemaVersion') == 'tomo3d.project.kernel-session/2', 'wrong actual Save format')
    envelope = dict(template, kernelRevision=revision)
    envelope.pop('kernelCheckpoint')
    with destination.open('wb') as out, source.open('r', encoding='utf-8', newline='') as inp:
        out.write(json.dumps(envelope, separators=(',', ':')).encode()[:-1] + b',"kernelCheckpoint":"')
        for chunk in iter(lambda: inp.read(1024*1024), ''):
            out.write(json.dumps(chunk, ensure_ascii=False)[1:-1].encode())
        out.write(b'"}\n')
    return {'file': destination.name, 'bytes': destination.stat().st_size, 'sha256': sha(destination)}


def verify_saved(path, native, expected):
    # Off the timed browser path; this subprocess strictly decodes and re-saves
    # the entire native state/history even when the browser chose another schema.
    payload = json.loads(path.read_bytes())
    check(payload['schemaVersion'] == 'tomo3d.project.kernel-session/2', 'not a real native Save')
    check(payload['kernelRevision'] == expected['revision'], 'incorrect native Save revision')
    scratch = path.with_suffix('.checkpoint.json')
    compact = path.with_suffix('.compact.json')
    try:
        with scratch.open('w', encoding='utf-8', newline='') as file:
            file.write(payload['kernelCheckpoint'])
        del payload
        check(scratch.is_file() and scratch.stat().st_size, 'missing native checkpoint payload')
        result = subprocess.run([str(native), 'save', str(scratch), str(compact)], capture_output=True, check=True)
        receipt = json.loads(result.stdout)
        check(receipt['revision'] == expected['revision'] and
              receipt['bytes'] == expected['checkpointBytes'] and
              receipt['sha256'] == expected['checkpointSha256'] and
              sha(compact) == expected['checkpointSha256'],
              'strict compact re-serialization differs from original exact project')
        return {'archiveSha256': sha(scratch), 'archiveBytes': scratch.stat().st_size,
                'compactSha256': receipt['sha256'], 'compactBytes': receipt['bytes'],
                'revision': receipt['revision']}
    finally:
        scratch.unlink(missing_ok=True)
        compact.unlink(missing_ok=True)


def tier_summary(tier):
    fields = {'startupMs': lambda r:r['startupMs'], 'loadWallMs': lambda r:r['load']['wallMs'],
              'orbitFrameP95Ms': lambda r:r['orbit']['rendererCadence']['p95'],
              'saveWallMs': lambda r:r['save']['wallMs'], 'reopenWallMs': lambda r:r['reopen']['wallMs'],
              'chromiumTreePssMiB': lambda r:r['memory']['chromiumTreePssBytes']/MIB}
    good = [r for r in tier['repeats'] if 'errors' in r and not r['errors'] and 'reopen' in r]
    enough = len(good) >= BUDGETS['minRepeats'] and len(good) == len(tier['repeats'])
    limits = BUDGETS['limits'][str(tier['count'])]
    rows = {}
    for name, take in fields.items():
        observations = []
        for r in good:
            try:
                observations.append(take(r))
            except (KeyError, TypeError):
                pass
        stats = dist_stats(observations) if observations else None
        rows[name] = dict(stats=stats, limit=limits[name],
            status='UNVERIFIED' if not enough or len(observations) != len(good)
                   else 'PASS' if stats['p95'] <= limits[name] else 'MISS')
    return {'completeRepeats': len(good), 'gates': rows,
            'pooledOrbitCadence': dist_stats([d for r in good for d in r['orbit']['frameMs']]) if good else None,
            'allGatesPassed': all(r['status'] == 'PASS' for r in rows.values())}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--fixture-dir', required=True, type=Path)
    ap.add_argument('--native-helper', required=True, type=Path)
    ap.add_argument('--out', required=True, type=Path)
    ap.add_argument('--build-worktree', type=Path, default=ROOT)
    ap.add_argument('--counts', nargs='+', type=int, choices=COUNTS, default=COUNTS)
    ap.add_argument('--repeats', type=int, default=3)
    ap.add_argument('--check', action='store_true', help='fail on missing evidence or any performance miss')
    args = ap.parse_args()
    check(args.repeats > 0 and len(set(args.counts)) == len(args.counts), 'invalid repeats or duplicate counts')
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    path = out / 'viewport-raw.json'
    root = args.build_worktree.resolve()
    desktop = root/'apps/desktop'
    dist = desktop/'dist'
    environment = {'platform': platform.platform(), 'viewport': {**BASE['VIEWPORT'], 'dpr': BASE['DPR']},
                   'osCaches': 'not cleared; fresh process per repeat and cold reopen',
                   'measurementScope': 'actual perspective render start-to-start cadence (includes input/browser); CPU submit excludes asynchronous GPU completion'}
    report = {'schema': 'tomo.fixed-architecture.viewport/1', 'status': 'incomplete', 'environment': environment,
              'budgetsSha256': sha(HERE / 'fixed_architecture_viewport_budgets.json'),
              'fixtures': [], 'errors': []}
    try:
        chrome = os.environ.get('CHROMIUM_PATH') or shutil.which('chromium-headless-shell') or shutil.which('chromium')
        check(chrome, 'set CHROMIUM_PATH to a supported official Chromium executable')
        native = args.native_helper.resolve()
        environment.update(buildHead=subprocess.check_output(['git','rev-parse','HEAD'], cwd=root, text=True).strip(),
            changedTrackedFiles=subprocess.check_output(['git','diff','--name-only','HEAD'], cwd=root, text=True).splitlines(),
            chromiumExecutableSha256=sha(Path(chrome)), nativeHelperSha256=sha(native))
        subprocess.run(['node','scripts/build-kernel.mjs','--verify-dist'], cwd=desktop, check=True)
        for key, pattern in (('wasmSha256', 'prism_bg-*.wasm'), ('workerSha256', 'kernelSessionV2.worker-*.js')):
            matches = list((dist/'assets').glob(pattern))
            check(len(matches) == 1, f'expected exactly one production asset: {pattern}')
            environment[key] = sha(matches[0])
        manifest = json.loads((args.fixture_dir/'manifest.json').read_text())
        check(manifest['schema']=='tomo.fixed-architecture-bench/1', 'not a fixed native architecture manifest')
        by_count = {f['count']: f for f in manifest['fixtures']}
        with BASE['BRIDGE']['server'](dist) as url, sync_playwright() as pw:
            template = BASE['make_template'](pw, url, chrome, out)
            for count in args.counts:
                fixture = by_count[count]
                source = args.fixture_dir / fixture['file']
                check(source.stat().st_size == fixture['checkpointBytes'] and sha(source)==fixture['checkpointSha256'],
                      f'fixture {count} source bytes or SHA drift')
                project = out/f'building-{count}.tomo3d.json'
                tier = {'count': count, 'fixtureSha256': fixture['checkpointSha256'],
                        'fixtureBytes': fixture['checkpointBytes'], 'repeats': []}
                report['fixtures'].append(tier)
                tier['projectEnvelope'] = source_envelope(source, template, fixture['revision'], project)
                for rep in range(1,args.repeats+1):
                    row = {'repeat': rep,'errors': []}
                    tier['repeats'].append(row)
                    w = None
                    try:
                        w = Workbench(pw, url, chrome)
                        check('swiftshader' in w.renderer['renderer'].lower(), 'not the declared SwiftShader renderer')
                        environment['chromium'] = w.browser.version
                        row.update(startupMs=w.startupMs, renderer=w.renderer, browserLaunchMs=w.launchMs,
                                   navigationToDrawMs=w.navigationToDrawMs)
                        row['load'] = w.load_exact(project,count,fixture['revision'])
                        row['memory'] = BASE['process_memory'](w.browser,w.page)
                        row['orbit'] = w.orbit_exact()
                        saved = out/f'building-{count}-r{rep}-saved.tomo3d.json'
                        row['save'] = w.download_exact(saved)
                        row['errors'].extend(w.errors)
                        w.close()
                        w = None
                        row['save'].update(verify_saved(saved,native,fixture))
                        cold = Workbench(pw,url,chrome)
                        try:
                            row['reopen'] = cold.load_exact(saved,count,fixture['revision'])
                            row['reopen']['startupMs'] = cold.startupMs
                            cold_file = out/f'building-{count}-r{rep}-cold.tomo3d.json'
                            row['reopen']['save'] = cold.download_exact(cold_file)
                            row['errors'].extend(cold.errors)
                        finally:
                            cold.close()
                        row['reopen']['save'].update(verify_saved(cold_file,native,fixture))
                        check(row['reopen']['save']['archiveSha256']==row['save']['archiveSha256'],
                              'browser cold re-save changed the returned native checkpoint bytes')
                        saved.unlink()
                        cold_file.unlink()
                    except Exception as e:
                        row['errors'].append(str(e))
                        if w is not None:
                            row['errors'].extend(w.errors)
                            w.close()
                    print('viewport',count,'repeat',rep,'OK' if not row['errors'] else row['errors'],flush=True)
                    tier['summary'] = tier_summary(tier)
                    emit(path,report)
                project.unlink()
        report['status'] = 'complete' if len(report['fixtures']) == len(args.counts) and all(
            len(f['repeats']) == args.repeats and all(not r['errors'] for r in f['repeats']) for f in report['fixtures']
        ) else 'incomplete'
    except Exception as e:
        report['errors'].append(str(e))
    finally:
        emit(path, report)
    outcome = (report['status']=='complete' and set(args.counts)==set(COUNTS)
               and all(f['summary']['allGatesPassed'] for f in report['fixtures']))
    print('measured results:', path, '|', report['status'], '| gates pass:', outcome)
    if report['status'] != 'complete':
        print('incomplete:', report['errors'], file=sys.stderr)
    return int(report['status']!='complete' or args.check and not outcome)


if __name__ == '__main__':
    sys.exit(main())
