# HST4 source audit independent proof

Actual native CLI built locally from af8101e plus this source-audit candidate
SHA-256 `21efa1d30babfbbaec18e0cd1f8cf10027434daa072a9e986c918a47cd4197f4`.
Actual frozen CC0 fixture, ezdxf1.4.5 audit 0 errors/0 fixes, 15 attributed
INSERT sequences and 21 reachable model annotation records checked by
original handle, physical lines, owner/instance path and exact report.
Original v1 report still retains 67 omitted records and 442 exact curves;
new v1 CLI output byte-identical to previous baseline sha94e94313… .
No geometry promotion, persistent annotation carrier, wall/height inference
or arbitrary DWG success claim.

Reproduce with newly built `tomo3d`, actual original fixture:
```bash
tomo3d kernel dxf-source-audit crates/tomo-cad/tests/fixtures/hst4/house-plan.dxf --units declared > /tmp/hst4-source.json
tomo3d kernel dxf-inspect-exact crates/tomo-cad/tests/fixtures/hst4/house-plan.dxf --units declared > /tmp/hst4-exact.json
python -B bench/hst4_source_audit/verify.py crates/tomo-cad/tests/fixtures/hst4/house-plan.dxf /tmp/hst4-source.json /tmp/hst4-exact.json
```

## Reviewed partial native source bundle (v2)

After upstream #870, an explicitly reviewed partial import can opt into
the same-command `--with-source-evidence` mode. It stores original UTF-8
source bytes, typed raw source audit and 441 native entity bindings inside
the same atomic bundle; strict and ordinary reviewed /1 modes are unchanged.
An actual source-to-native independent verification checked 438 lines and
three circles (all endpoint/support/domain data), 441 ordinal/segment and
raw handle/path links, original byte identity, v1/v2 raw checkpoint
identity, and exact cold undo/redo. Strict refuses the 67 source omissions
without output, reviewed mode separately omits one ellipse. ezdxf1.4.5
0 errors/0 fixes. Explicit local opt-in retains project source text;
no external transfer or full drawing claim.

```bash
mkdir /tmp/hst4-reviewed
tomo3d kernel dxf-import-exact crates/tomo-cad/tests/fixtures/hst4/house-plan.dxf --reviewed-partial-out /tmp/hst4-reviewed/v1.json
tomo3d kernel dxf-import-exact crates/tomo-cad/tests/fixtures/hst4/house-plan.dxf --reviewed-partial-out /tmp/hst4-reviewed/v2.json --with-source-evidence
tomo3d kernel dxf-inspect-exact crates/tomo-cad/tests/fixtures/hst4/house-plan.dxf --units declared > /tmp/hst4-reviewed/exact.json
python -B bench/hst4_source_audit/verify-reviewed.py /tmp/hst4-reviewed crates/tomo-cad/tests/fixtures/hst4/house-plan.dxf /path/to/tomo3d
```
