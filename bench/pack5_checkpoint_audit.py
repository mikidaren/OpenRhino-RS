#!/usr/bin/env python3
"""Independent structural audit of actual saved TOMO3D native projects.

This reads archive bytes only, never authors geometry. It complements (not
replaces) the native validator invoked by real cold-open. Vertex bounds are not
surface extrema for analytic curves/SRFs. Run against the UI's real downloads.
"""
import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path


def digest(obj):
    return hashlib.sha256(json.dumps(obj, sort_keys=True, separators=(',', ':')).encode()).hexdigest()


def audit(path):
    wrapper = json.loads(path.read_text())
    raw = wrapper['kernelCheckpoint']
    doc = json.loads(raw)
    assert wrapper['kernelRevision'] == doc['revision'], 'revision mismatch'
    assert 0 <= doc['cursor'] <= len(doc['edits'])
    live = {}
    bodies = []
    for index in doc['current']:
        entry = doc['snapshots'][index]
        body = json.loads(entry['archive']) if entry['kind'] == 'body' else None
        eid = body['id'] if body else entry['id']
        assert eid not in live, f'duplicate native ID {eid}'
        live[eid] = entry
        if body is None:
            continue
        tables = {key: {r['id']: r for r in body[key]} for key in ('shells', 'faces', 'loops', 'coedges', 'edges', 'vertices')}
        for key, table in tables.items():
            assert len(table) == len(body[key]), f'{eid}: duplicate {key} IDs'
        for e in body['edges']:
            assert e['start'] in tables['vertices'] and e['end'] in tables['vertices'], f'{eid}: dangling edge'
        for c in body['coedges']:
            assert c['edge'] in tables['edges'], f'{eid}: dangling coedge'
            if c['twin'] is not None:
                t = tables['coedges'][c['twin']]
                assert t['twin'] == c['id'] and t['edge'] == c['edge'], f'{eid}: nonreciprocal coedge'
        for loop in body['loops']:
            assert all(c in tables['coedges'] for c in loop['coedges']), f'{eid}: dangling loop'
        for f in body['faces']:
            assert all(l in tables['loops'] for l in [f['outer_loop'], *f['inner_loops']]), f'{eid}: dangling face loop'
        for s in body['shells']:
            assert all(f in tables['faces'] for f in s['faces']), f'{eid}: dangling shell face'
            if s['kind'] in ('outer', 'inner'):
                shell_coedges = {c for f in s['faces'] for l in [tables['faces'][f]['outer_loop'], *tables['faces'][f]['inner_loops']] for c in tables['loops'][l]['coedges']}
                assert all(tables['coedges'][c]['twin'] in shell_coedges for c in shell_coedges), f'{eid}: open coedge on closed shell'
        bodies.append({'id': eid, 'schema': body['schema'], 'shells': Counter(s['kind'] for s in body['shells']), 'faces': len(body['faces']), 'edges': len(body['edges']), 'vertices': len(body['vertices']), 'inner_loops': sum(len(f['inner_loops']) for f in body['faces']), 'topology_digest': digest({k: sorted(t) for k,t in tables.items()})})
    graph = next((e['document'] for e in reversed(doc['edits'][:doc['cursor']]) if 'document' in e), None)
    graph_summary = None
    if graph:
        layers = {l['id']: l for l in graph['layers']}
        definitions = {d['id'] for d in graph['definitions']}
        rows = [*graph['objects'], *graph['instances']]
        assert len({o['id'] for o in rows}) == len(rows), 'duplicate document UUID'
        for o in rows:
            assert o['layer'] in layers, 'missing layer'
            if o['owner']['kind'] == 'definition':
                assert o['owner']['id'] in definitions, 'missing owner definition'
        for o in graph['objects']:
            g = o['geometry']
            if g['kind'] == 'session_entity':
                assert g['id'] in live, f"missing live native entity {g['id']}"
        for i in graph['instances']:
            assert i['definition'] in definitions, 'missing instance definition'
        graph_summary = {'units': graph['unit_system'], 'metres_per_unit': graph['metres_per_unit'], 'layers': {l['name']: {'id': l['id'], 'color': l['color'], 'visible': l['visible'], 'locked': l['locked']} for l in layers.values()}, 'objects': len(graph['objects']), 'instances': len(graph['instances']), 'definitions': len(definitions), 'groups': len(graph['groups']), 'ids': sorted(o['id'] for o in rows), 'digest': digest(graph)}
    return {'file': path.name, 'revision': doc['revision'], 'cursor': doc['cursor'], 'history_edits': len(doc['edits']), 'checkpoint_sha256': hashlib.sha256(raw.encode()).hexdigest(), 'live_entity_digest': digest(live), 'live_counts': Counter(e['kind'] for e in live.values()), 'bodies': bodies, 'graph': graph_summary}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('files', nargs='+', type=Path)
    ap.add_argument('--same-native', action='store_true', help='require byte-identical native checkpoints on actual cold resave')
    args = ap.parse_args()
    records = [audit(path) for path in args.files]
    if args.same_native:
        assert len({r['checkpoint_sha256'] for r in records}) == 1, 'cold reopen native checkpoint differs'
    print(json.dumps(records, indent=2))


if __name__ == '__main__':
    main()
