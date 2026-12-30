"""Compare the frozen TOMO's emitted native ordered-rim and segmented-rail rows
with separate closed OCCT B-Reps made from the actual source dimensions.
Usage: python crates/tomo-nurbs/tests/kernel_blind_fillet_shell/fillet_repaired_occt.py result.log
"""
import json
import sys
from math import dist
from pathlib import Path

sys.path.insert(0, str(Path('crates/tomo-nurbs/tests/kernel_blind_fillet_shell')))
from fillet_occt import add, occt_mass, prism, OCP, ZERO

def xyz(p):
    return tuple(p[k] for k in 'xyz')

def world(pose, p):
    o=xyz(pose['origin'])
    axes=[xyz(pose[a]) for a in ('x_axis','y_axis','normal')]
    return tuple(o[j]+sum(axes[i][j]*p[i] for i in range(3)) for j in range(3))

def rebuild(row):
    setup, = row['setup']
    command = row['command']
    if row['family'] == 'fillet_ordered_perimeter':
        assert setup['type'] == 'box'
        w,d,h = [setup[k] for k in ('width','depth','height')]
        axis_x=(w,0.,0.)
        axis_y=(0.,d,0.)
        axis_z=(0.,0.,h)
        stock=prism(axis_x,axis_y,axis_z)
        rim=(axis_z, add(axis_x,axis_z), add(add(axis_x,axis_y),axis_z), add(axis_y,axis_z))
        out=occt_mass(stock,list(zip(rim,rim[1:]+rim[:1])),command['radius'],True)
        return out,setup['placement']
    assert row['family'] == 'fillet_straight_chain' and setup['type']=='import_brep'
    body=json.loads(setup['archive'])
    pts=[xyz(v['position']) for v in body['vertices']]
    assert tuple(min(p[i] for p in pts) for i in range(3)) == ZERO
    w,d,h=[max(p[i] for p in pts) for i in range(3)]
    rail=(0.,0.,h)
    # Verify the actual selected source spans cover the same vertical rail
    # without altering any wire metadata or modeling tolerance.
    ids=set(command['edges'])
    lookup={v['id']:xyz(v['position']) for v in body['vertices']}
    segments=[]
    for e in body['edges']:
        if e['id'] in ids:
            a,b=lookup[e['start']],lookup[e['end']]
            assert a[:2] == b[:2] == (0.,0.)
            segments.append(tuple(sorted((a[2],b[2]))))
    segments.sort()
    assert len(segments)==len(ids)
    assert segments[0][0]==0. and segments[-1][1]==h
    assert all(a[1]==b[0] for a,b in zip(segments,segments[1:]))
    out=occt_mass(prism((w,0.,0.),(0.,d,0.),rail),[(ZERO, rail)],command['radius'],True)
    return out,body['placement']

log=Path(sys.argv[1]).read_text().splitlines()
rows=[json.loads(line.split('kernel_blind_feature_oracle ',1)[1]) for line in log if 'kernel_blind_feature_oracle {' in line]
counts={}
maxd=[0.,0.,0.]
for row in rows:
    if row['family'] not in ('fillet_ordered_perimeter','fillet_straight_chain'):
        continue
    ref,pose=rebuild(row)
    expected=row['expected']
    def residual(data):
        return [abs(data['volume']-ref.volume),abs(data['area']-ref.area),dist(xyz(data['centroid']),world(pose,ref.centroid))]
    limit=[2e-9*max(1.,expected['volume']),3e-9*max(1.,expected['area']),2e-8]
    analytic=residual(expected)
    assert all(x <= lim for x,lim in zip(analytic,limit)), (row['family'],row['index'],analytic,limit)
    if row['actual'] is not None:
        assert row['status']=='accepted_oracle'
        native=residual(row['actual'])
        assert all(x <= lim for x,lim in zip(native,limit)), (row['family'],row['index'],native,limit)
        maxd=[max(x,y) for x,y in zip(maxd,native)]
        counts[row['family']]=counts.get(row['family'],0)+1
        print(row['family'],row['index'],'closed Euler=2; |ΔV|, |ΔA|, |ΔC|:',native)
print('OCCT', OCP.__version__, counts, 'native maxima',maxd)
assert counts=={'fillet_ordered_perimeter':8,'fillet_straight_chain':8}
