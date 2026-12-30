#!/usr/bin/env python3
"""Validate production browser evidence and publish an honest B4 benchmark.

No synthetic timings or default estimates: metrics must come from the actual
production browser proof. Nearest-rank p50/p95 retain slow measurements.
"""
import argparse
from collections import Counter
import hashlib
import json
import math
from pathlib import Path

HERE = Path(__file__).resolve().parent
MIB = 1024**2


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def number(value, label):
    require(type(value) in (int, float) and math.isfinite(value) and value >= 0,
            f'{label}: expected finite nonnegative measurement')
    return value


def quantile(values, p):
    require(values, 'empty measurement series')
    ordered = sorted(values)
    return ordered[math.ceil(len(ordered) * p) - 1]


def distribution(values):
    return {'samples': len(values), 'min': min(values), 'p50': quantile(values, .5),
            'p95': quantile(values, .95), 'max': max(values)}


def raw_metrics(repeats, min_intervals):
    series = {name: [] for name in (
        'startupMs', 'browserLaunchMs', 'navigationToDrawMs', 'loadWallMs', 'loadToFullDrawMs', 'loadDrawAfterReadMs', 'loadStageRpcMs', 'loadReadRpcMs', 'loadReadBytes',
        'orbitFrameP95Ms', 'orbitRenderSubmitP95Ms', 'editWallMs', 'editExecuteRpcMs',
        'editReadRpcMs', 'editReadBytes', 'editDrawAfterReadMs', 'saveWallMs', 'saveBytes', 'reopenWallMs', 'reopenToFullDrawMs', 'reopenDrawAfterReadMs', 'reopenStartupMs',
        'reopenStageRpcMs', 'reopenReadRpcMs', 'reopenReadBytes', 'jsHeapUsedMiB',
        'chromiumTreeRssMiB', 'chromiumTreePssMiB')}
    frames, submits = [], []
    for repeat in repeats:
        require('swiftshader' in str(repeat['renderer']['renderer']).lower(), 'actual renderer was not SwiftShader')
        require(not repeat['errors'], f'browser error: {repeat["errors"]}')
        load, edit, save, reopen, memory, orbit = (repeat[k] for k in (
            'load', 'edit', 'save', 'reopen', 'memory', 'orbit'))
        for child, prefix in [(load, 'load'), (reopen, 'reopen')]:
            series[prefix+'ToFullDrawMs'].append(number(child['loadToFullDrawMs'], prefix+'ToFullDrawMs'))
            series[prefix+'DrawAfterReadMs'].append(number(child['drawAfterReadMs'], prefix+'DrawAfterReadMs'))
            for key in ('wallMs', 'stageRpcMs', 'readRpcMs', 'readBytes'):
                series[prefix + key[0].upper() + key[1:]].append(number(child[key], prefix + key))
        for key in ('wallMs', 'executeRpcMs', 'readRpcMs', 'readBytes', 'drawAfterReadMs'):
            series['edit' + key[0].upper() + key[1:]].append(number(edit[key], 'edit' + key))
        for key in ('wallMs', 'bytes'):
            series['save' + key[0].upper() + key[1:]].append(number(save[key], 'save' + key))
        for key in ('startupMs','browserLaunchMs','navigationToDrawMs'):
            series[key].append(number(repeat[key], key))
        series['reopenStartupMs'].append(number(reopen['startupMs'], 'reopenStartupMs'))
        for key in ('jsHeapUsed', 'chromiumTreeRss', 'chromiumTreePss'):
            series[key + 'MiB'].append(number(memory[key + 'Bytes'], key) / MIB)
        require(orbit['cameraMoved'], 'orbit camera never moved')
        require(memory['processCount'] == memory['rssProcessCount'] == memory['pssProcessCount'], 'incomplete measured process-tree memory')
        f = [number(x, 'frame interval') for x in orbit['frameMs']]
        s = [number(x, 'render submission') for x in orbit['renderSubmitMs']]
        require(len(f) >= min_intervals and s, 'insufficient observed orbit render intervals')
        require(min(f) > 0 and len(f) <= orbit['frames'] + 1, 'invalid render sample count')
        frames.extend(f)
        submits.extend(s)
        series['orbitFrameP95Ms'].append(quantile(f, .95))
        series['orbitRenderSubmitP95Ms'].append(quantile(s, .95))
    return {name: distribution(values) for name, values in series.items()}, {
        'frameMs': distribution(frames), 'renderSubmitMs': distribution(submits)}


def gate(metrics, limits):
    return {key: {'observedP95': metrics[key]['p95'], 'limit': limit,
                  'passed': metrics[key]['p95'] <= limit}
            for key, limit in limits.items()}


def checkpoint_inventory(path):
    envelope = json.loads(path.read_bytes())
    if 'app' in envelope:
        require(envelope['app'] == 'TOMO3D' and
                envelope['schemaVersion'] == 'tomo3d.project.kernel-session/2', 'expected native project envelope')
    else:
        require(set(envelope) == {'kernelRevision', 'kernelCheckpoint'}, 'expected native fixture seed envelope')
    archive = json.loads(envelope['kernelCheckpoint'])
    require(archive['revision'] == envelope['kernelRevision'], 'wrong kernel revision')
    current = [archive['snapshots'][i] for i in archive['current']]
    require(len(current) == len(set(archive['current'])), 'duplicate snapshot references')
    if archive['schema'] == 'tomo.session-history/7':
        # Reconstruct the actual graph tables from native compact patches.
        # The B4 model contains only loose session entities, not definitions.
        graph = None
        tables = ('layers', 'materials', 'groups', 'definitions', 'objects', 'instances')
        for edit in archive['edits'][:archive['cursor']]:
            patch = edit.get('document')
            if patch is None:
                continue
            if 'initial' in patch:
                require(graph is None, 'duplicate compact graph header')
                graph = {**patch['initial'], **{name: [] for name in tables}}
            require(graph is not None, 'compact patch lacks initial graph')
            for name in tables:
                delta = patch.get(name, {})
                rows = {r['id']: r for r in graph[name]}
                for id_ in delta.get('remove', []):
                    require(id_ in rows, 'compact graph removes missing row')
                    del rows[id_]
                updates = delta.get('upsert', [])
                require(len({r['id'] for r in updates}) == len(updates), 'duplicate compact graph upsert')
                rows.update((r['id'], r) for r in updates)
                order = delta.get('order', list(rows))
                require(len(order) == len(rows) and set(order) == set(rows), 'incomplete compact graph order')
                graph[name] = [rows[id_] for id_ in order]
        require(graph is not None and not graph['definitions'] and not graph['instances'],
                'B4 compact graph must contain loose source geometry')
    else:
        graph = next((edit['document'] for edit in reversed(archive['edits'][:archive['cursor']])
                      if edit.get('document') is not None), None)
    require(graph is not None, 'missing native document graph')
    kinds, ids, bodies = {}, set(), {}
    for snapshot in current:
        compact_body = snapshot.get('body') if archive['schema'] == 'tomo.session-history/7' else None
        kind = 'body' if compact_body is not None else snapshot['kind']
        kinds[kind] = kinds.get(kind, 0) + 1
        if kind == 'body':
            body = compact_body if compact_body is not None else json.loads(snapshot['archive'])
            id_ = body['id']
            bodies[id_] = body
        else:
            id_ = snapshot['id']
        require(id_ not in ids, 'duplicate native entity id')
        ids.add(id_)
    return {'entities': len(current), 'kinds': kinds, 'ids': ids, 'bodies': bodies,
            'graph': graph, 'checkpointSha256': hashlib.sha256(envelope['kernelCheckpoint'].encode()).hexdigest(),
            'checkpointBytes': len(envelope['kernelCheckpoint'].encode()),
            'objects': len(graph['objects']), 'instances': len(graph['instances']),
            'layers': len(graph['layers']), 'groups': len(graph['groups']),
            'rootObjects': sum(o['owner']['kind'] == 'model' for o in graph['objects']),
            'rootInstances': sum(o['owner']['kind'] == 'model' for o in graph['instances'])}


def compare(baseline, candidate):
    # Browser configuration/hardware and source fixture must match. A prior
    # tree is useful for verification, not a promise of acceleration from
    # mechanical extraction; the absolute budget is the separate gate.
    for key in ('chromium', 'platform', 'cpu', 'viewport', 'renderer'):
        require(baseline['environment'][key] == candidate['environment'][key],
                f'baseline/candidate environment mismatch: {key}')
    old = {r['count']: r for r in baseline['fixtures']}
    out = []
    for current in candidate['fixtures']:
        previous = old[current['count']]
        require(previous['fixtureSha256'] == current['fixtureSha256'], 'baseline fixture mismatch')
        ratio = {}
        for key in current['metrics']:
            x, y = previous['metrics'][key]['p95'], current['metrics'][key]['p95']
            ratio[key] = {'baselineP95': x, 'candidateP95': y,
                          'changePercent': 100 * (y - x) / x if x else None}
        out.append({'count': current['count'], 'metrics': ratio})
    return out


def markdown(report):
    env = report['environment']
    lines = ['# Pack B4 production-Web building benchmark' + (' — baseline only' if report['phase'] == 'baseline' else ''), '',
             'Fixed native building fixtures; synthetic public architectural examples, not a measured existing building.',
             '', f"- Browser: {env['chromium']}", f"- Platform/CPU: {env['platform']}; {env['cpu']}",
             f"- Viewport: {env['viewport']}", f"- Renderer: {env['renderer']}",
             f"- Build source: `{env['buildSha']}`", f"- WASM: `{env['wasmSha256']}`", '',
             'Fresh browser processes, OS page cache not cleared. Successive perspective-render start intervals include scheduling and software rendering; render-call durations measure CPU submission, not GPU completion. Browser process-tree RSS double-counts shared pages; PSS apportions them. This is not Windows/Tauri or hardware-GPU evidence.',
             '', 'Startup = fresh Chromium process launch to first workbench draw. Load/reopen wall = real file picker to fitted view and complete native draw; loadToFullDraw and drawAfterRead isolate actual draw timing. Edit wall = physical selected target Move command to revised native read and complete draw. Save wall = user Save command through completed browser download. Memory is one process-tree snapshot after full load, not peak allocation.', '',
             'Gate: nearest-rank p95 across independent repeats; for orbit, each repeat contributes its own frame-interval p95. Limits declared in `b4_budgets.json` before measurement; failures are retained, not averaged away.', '']
    if report['phase'] == 'baseline':
        lines += ['This is the measured pre-extraction baseline only. No candidate performance or improvement is inferred.', '']
    for case in report['fixtures']:
        lines += [f"## {case['count']} native entities", '',
                  f"Fixture SHA-256: `{case['fixtureSha256']}`; {case['repeats']} runs.", '',
                  '| Measurement | p50 | p95 | Limit | Result |', '|---|---:|---:|---:|---|']
        for key, row in case['metrics'].items():
            rule = case['budgets'].get(key)
            lines.append(f"| {key} | {row['p50']:.3f} | {row['p95']:.3f} | " +
                         (f"{rule['limit']:.3f} | {'PASS' if rule['passed'] else 'MISS'} |" if rule else '— | observed |'))
        o = case['orbit']
        ratios = sorted({v for r in case['rawRepeats'] for v in r['orbit']['effectiveDpr']})
        lines += ['', f"Actual render DPR during orbit: {ratios}.", f"Pooled perspective render intervals: {o['frameMs']['samples']} samples, p50 {o['frameMs']['p50']:.3f} ms, p95 {o['frameMs']['p95']:.3f} ms. "
                  f"CPU render submissions: {o['renderSubmitMs']['samples']} samples, p95 {o['renderSubmitMs']['p95']:.3f} ms.",
                  f"Resident reuse across single-body edit: {case['residentReuse']}. Actual saves and cold reopens were verified.", '']
    if report.get('baselineComparison'):
        lines += ['## Before/after measurement', '', 'The extraction changes module boundaries, not the rendering algorithm. Three sequential repeats are descriptive, not a causal estimate. The identical kernel WASM and separate native RPC/draw timings make the measured variation visible.', '']
        for case in report['baselineComparison']:
            lines += [f"### {case['count']} entities", '', '| Gate metric | Before p95 | After p95 | Change |', '|---|---:|---:|---:|']
            for key, row in case['metrics'].items():
                if key in report['limits'][str(case['count'])]:
                    change = '—' if row['changePercent'] is None else f"{row['changePercent']:+.1f}%"
                    lines.append(f"| {key} | {row['baselineP95']:.3f} | {row['candidateP95']:.3f} | {change} |")
            lines.append('')
    lines += [f"**Reference budget: {'PASS' if report['budgetPassed'] else 'NOT MET'}**. "
              'The ROADMAP milestone is not certified by Linux software-only measurements.', '']
    return '\n'.join(lines)


def xyz(obj):
    return tuple(obj[k] for k in ('x', 'y', 'z'))


def bbox(bodies):
    # Independent bound for the fixed planar building and full-circle risers.
    # A cylindrical cap's complete-circle extrema must be included even when
    # the seam vertex alone would understate the physical envelope.
    points = []
    for body in bodies.values():
        placement = body['placement']
        origin = xyz(placement['origin'])
        axes = [xyz(placement[k]) for k in ('x_axis', 'y_axis', 'normal')]
        def vector(v):
            return tuple(sum(v[j] * axes[j][i] for j in range(3)) for i in range(3))
        def world(v):
            return tuple(a + b for a, b in zip(origin, vector(v)))
        for vertex in body['vertices']:
            points.append(world(xyz(vertex['position'])))
        for edge in body['edges']:
            curve = edge['curve']
            if curve['kind'] == 'circle':
                require(abs(edge['domain']['max']-edge['domain']['min']-2*math.pi) < 1e-9, 'expected full circle riser edge')
                frame = curve['frame']; centre = world(xyz(frame['origin']))
                x, y = vector(xyz(frame['x_axis'])), vector(xyz(frame['y_axis']))
                radius = [curve['radius'] * math.hypot(a,b) for a,b in zip(x,y)]
                points.extend(tuple(a + sign*b for a,b in zip(centre,radius)) for sign in (-1,1))
            else:
                require(curve['kind'] == 'line', 'unexpected curved edge in fixed building')
    return {'min': [min(p[i] for p in points) for i in range(3)],
            'max': [max(p[i] for p in points) for i in range(3)]}


def near(a, b):
    return len(a) == len(b) and all(abs(x-y) <= 1e-9 for x, y in zip(a, b))


def fixture(path, row, count):
    require(path.stat().st_size == row['seedBytes'] and digest(path) == row['seedSha256'], 'fixture seed bytes/hash mismatch')
    inv = checkpoint_inventory(path)
    require(inv['checkpointSha256'] == row['checkpointSha256'] and
            inv['checkpointBytes'] == row['checkpointBytes'], 'fixture native checkpoint bytes/hash mismatch')
    require(inv['entities'] == count == row['rootCount'] == row['leafCount'] == inv['rootObjects'] == inv['objects']
            and inv['kinds'] == {'body': count} and inv['instances'] == 0, 'fixture must be expected native body/root count')
    require(inv['layers'] == row['layerCount'] and inv['groups'] == row['groupCount'], 'fixture graph count mismatch')
    layer_names = {l['id']: l['name'] for l in inv['graph']['layers']}
    categories = {'Columns': 'columns', 'Beams': 'beams', 'Slabs': 'slabs', 'Envelope walls': 'walls',
                  'Core partitions': 'core', 'Window frames': 'frames', 'Service risers': 'service', 'Stair flights': 'stairs'}
    by_layer = Counter(categories[layer_names[o['layer']]] for o in inv['graph']['objects'])
    require(by_layer == row['categoryCounts'], 'native architectural category counts differ')
    members = [id_ for group in inv['graph']['groups'] for id_ in group['members']]
    require(len(members) == len(set(members)) == row['levels'] * row['groupMemberCountPerFloor'], 'floor group membership mismatch')
    holes = Counter()
    for obj in inv['graph']['objects']:
        b = inv['bodies'][obj['geometry']['id']]
        require(len(b['shells']) == 1 and b['shells'][0]['kind'] == 'outer' and all(c['twin'] is not None for c in b['coedges']), 'non-closed fixture topology')
        if sum(bool(f['inner_loops']) for f in b['faces']) == 2:
            holes[categories[layer_names[obj['layer']]]] += 1
    require(holes['walls'] == row['piercedPanelCount'] and holes['slabs'] == row['holedSlabCount'], 'native through-loop count mismatch')
    bounds = bbox(inv['bodies'])
    require(all(near(bounds[k], row['bboxM'][k]) for k in ('min', 'max')), f'fixture physical bounds mismatch: {bounds}')
    target = row['editTarget']
    obj = next((o for o in inv['graph']['objects'] if o['id'] == target['objectId']), None)
    require(obj and obj['geometry']['id'] == target['entityId'] and obj['name'] == target['name'],
            'fixture edit target identity mismatch')
    return inv


def reuse_count(value):
    if isinstance(value, list):
        require(len(value) == len(set(value)), 'duplicate resident reuse IDs')
        return len(value)
    require(type(value) is int and value >= 0, 'invalid resident reuse count')
    return value


def check_edit(repeat, inv, source, metrics_dir, count):
    for phase in ('load', 'reopen'):
        row = repeat[phase]
        require(row['drawnCount'] == count and row['actualResidentCount'] == count,
                f'{phase}: expected {count} actual native drawn residents')
    edit = repeat['edit']
    require(edit['residentsBefore'] == count == edit['residentsAfter'] == edit['drawnCount'], 'edit changed resident count or did not draw all residents')
    require(edit['deltaRows'] == 1 and edit['removedRows'] == 0, 'expected exactly one updated native delta, no removals')
    objects = reuse_count(edit['reusedObjectIds']); geometry = reuse_count(edit['reusedGeometryIds'])
    require(count-1 <= objects <= count and count-1 <= geometry <= count, 'untouched residents were rebuilt')
    save = repeat['save']
    require(len(save['sha256']) == 64 and save['bytes'] > 0 and save['file'], 'missing actual save evidence')
    path = metrics_dir / save['file']
    require(path.stat().st_size == save['bytes'] and digest(path) == save['sha256'], 'saved project bytes/hash mismatch')
    saved = checkpoint_inventory(path)
    require(saved['ids'] == inv['ids'] and saved['graph'] == inv['graph'], 'saved native IDs/graph changed')
    target = source['editTarget']['entityId']; before = inv['bodies']; after = saved['bodies']
    require(edit['targetId'] == target and edit['changedPlacementCount'] == 1, 'reported edit did not target exactly one intended body')
    require(all(before[id_] == after[id_] for id_ in before if id_ != target), 'unselected native body changed')
    expected_origin = [a+b for a,b in zip(xyz(before[target]['placement']['origin']), source['editTarget']['deltaM'])]
    require(near(expected_origin, xyz(after[target]['placement']['origin'])), 'saved edited native body did not move by expected delta')
    require(all(v == after[target][k] for k,v in before[target].items() if k != 'placement'), 'moved body native topology changed')
    reopen = repeat['reopen']; cold = checkpoint_inventory(metrics_dir / reopen['coldSaveFile'])
    require(reopen['checkpointSha256'] == saved['checkpointSha256'] == cold['checkpointSha256'],
            'cold reopen native checkpoint differs from actual save')
    return {'objects': objects, 'geometry': geometry, 'deltaRows': edit['deltaRows']}


def summarize(raw_path, manifest_path, budget):
    raw, manifest = (json.loads(p.read_bytes()) for p in (raw_path, manifest_path))
    require(raw['schema'] == 'tomo.b4.browser/1' and manifest['schema'] == 'tomo.benchmark.architecture/1', 'unsupported evidence schema')
    env = raw['environment']
    for key in ('chromium', 'platform', 'cpu', 'viewport', 'renderer', 'buildSha', 'wasmSha256', 'workerSha256'):
        require(env.get(key), f'missing environment provenance {key}')
    require('swiftshader' in str(env['renderer']).lower(), 'different renderer needs separately identified budget')
    require({r['count'] for r in raw['fixtures']} == {100, 500} and len(raw['fixtures']) == 2, 'expected exactly 100 and 500 cases')
    cases = []
    for run in sorted(raw['fixtures'], key=lambda r:r['count']):
        count = run['count']; source = manifest['fixtures'][str(count)]
        inv = fixture(manifest_path.parent / source['file'], source, count)
        require(run['fixtureSha256'] == source['seedSha256'], 'browser measured different fixture bytes')
        repeats = run['repeats']
        require(len(repeats) >= budget['minRepeats'], 'insufficient independent repeats')
        reuse = [check_edit(r, inv, source, raw_path.parent, count) for r in repeats]
        metrics, orbit = raw_metrics(repeats, budget['minOrbitIntervalsPerRepeat'])
        limits = gate(metrics, budget['limits'][str(count)])
        cases.append({'count': count, 'fixtureSha256': source['seedSha256'], 'checkpointSha256': source['checkpointSha256'],
                      'nativeInventory': {k:v for k,v in inv.items() if k not in ('ids', 'bodies', 'graph')},
                      'bboxM': source['bboxM'], 'repeats': len(repeats), 'residentReuse': reuse,
                      'metrics': metrics, 'orbit': orbit, 'budgets': limits, 'rawRepeats': repeats})
    return {'schema': 'tomo.b4.public-report/1', 'environment': env, 'fixtures': cases,
            'rawMetricsSha256': digest(raw_path), 'fixtureManifestSha256': digest(manifest_path), 'fixtureManifest': manifest,
            'limits': budget['limits'], 'budgetPassed': all(v['passed'] for c in cases for v in c['budgets'].values())}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--manifest', type=Path, required=True, help='native fixture generator manifest')
    p.add_argument('--metrics', type=Path, required=True, help='production Chromium raw benchmark JSON')
    phase = p.add_mutually_exclusive_group()
    phase.add_argument('--baseline', type=Path, help='same machine/fixture raw JSON before extraction')
    phase.add_argument('--baseline-only', action='store_true', help='publish pre-extraction baseline under separate filenames')
    p.add_argument('--budget', type=Path, default=HERE / 'b4_budgets.json')
    p.add_argument('--out', type=Path, required=True, help='destination directory for public JSON and Markdown')
    p.add_argument('--check', action='store_true', help='exit nonzero if reference budget misses (still write evidence)')
    o = p.parse_args()
    budget = json.loads(o.budget.read_bytes())
    report = summarize(o.metrics, o.manifest, budget)
    report['budgetSha256'] = digest(o.budget)
    report['phase'] = 'baseline' if o.baseline_only else 'candidate'
    if o.baseline:
        old = summarize(o.baseline, o.manifest, budget)
        report['baselineComparison'] = compare(old, report)
        report['baselineRawMetricsSha256'] = old['rawMetricsSha256']
        report['baselineBuildSha'] = old['environment']['buildSha']
    o.out.mkdir(parents=True, exist_ok=True)
    name = 'B4_PUBLIC_BASELINE_MEASUREMENTS' if o.baseline_only else 'B4_PUBLIC_MEASUREMENTS'
    (o.out / (name + '.json')).write_text(json.dumps(report, ensure_ascii=False, indent=2)+'\n', encoding='utf-8')
    (o.out / (name + '.md')).write_text(markdown(report), encoding='utf-8')
    print(json.dumps({'budgetPassed':report['budgetPassed'], 'cases':{c['count']:{k:v for k,v in c['budgets'].items() if not v['passed']} for c in report['fixtures']}}, indent=2))
    return int(o.check and not report['budgetPassed'])


if __name__ == '__main__':
    raise SystemExit(main())
