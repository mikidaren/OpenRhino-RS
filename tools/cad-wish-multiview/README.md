# CAD wish: multiview black-box acceptance lab

Nine anonymous, synthetic, valid R2013 DXF specimens. There are two similar floor plans and two independent elevation frames; titles, levels, datum guides, true aligned DIMENSION records, and paper-space viewport/notes are included. The model uses one shared wall layer rather than encoding membership in each layer name. Nothing here builds a model, interprets CAD geometry, prompts an AI, issues commands, or changes production code.

## Cases and independent expected outcomes

| Fixture | Expected model result |
| --- | --- |
| `mm-print-decoy` | 12 × 8 m plan, L02 at +3.2 m; 1:100 paper viewport and a false +9.900 m datum never become model witnesses. |
| `cm-local-missing` | Actual centimetre header; one south L02 label intentionally absent (other labels include 標高). L02 needs clarification, but L01 is confirmed. |
| `m-cross-view-conflict` | North is +3.2 m, south's actual line and datum are +3.6 m. Do not average or suppress the conflict; L01 is still valid. |
| `ft-clean`, `in-clean` | Same 40′ × 26′ plan in physically equivalent but different raw units; 10′6″ is **3.2004 m**, not 3.2. Printed imperial scale is presentation only. |
| `mm-absolute-base` | Real absolute L01/L02 values +42.0/+45.2 m versus relative 0/+3.2 m; independent vertical drawing origins are not the building datum. |
| `m-display-dimension-conflict` | Actual L02 geometry and labels agree on +3.2 m, but the south DIMENSION's displayed override is 3.60 m. Flag only L02; do not use or hide the override. |
| `mm-wrong-building` | Physically identical south view is explicitly Building B. Building A still lacks its own counterpart; no same-footprint match as a fallback. |
| `unitless-only-printed-scale` | Model units stay unresolved; no metre extents or model heights, even though there is a 1:100 label and paper has an explicit metre decoy. |

`expected.json` is declarative, authored independently of both the DXF reader and target algorithm. Fixed original group-5 handles **and** 1-based full top-level ENTITIES ordinals are required. Ordinals count model + paper records, not render fragments, parser reordering, or anonymous DIMENSION block children.

## Run

```bash
XDG_CACHE_HOME=/tmp python3 tools/cad-wish-multiview/generate.py /tmp/wish-fixtures
python3 tools/cad-wish-multiview/check.py /tmp/wish-fixtures --self-test
python3 tools/cad-wish-multiview/check.py /tmp/wish-fixtures --adapter node /path/to/your-read-only-adapter.cjs
```

Generator uses pinned already-installed ezdxf 1.4.5 and independently audits every generated archive on read-back, requiring zero audit repairs and all four true DIMENSION plus the actual paper viewport. It will not overwrite a DXF. File digests can differ across generation runs because DXF includes writer metadata; handle/ordinal assertions and geometry cases are the repeatability boundary. The runner passes each file as **raw stdin bytes only**, not the file name, case ID, or oracle. Each adapter process must report exactly one JSON object under this schema:

- `schema`: `"tomo-cad-wish-multiview-v1"`.
- `units`: `{status,source,unit,metresPerRawUnit}`; unverified means `review`, `none`, and null for both numbers/units. The model unit authority in resolved fixtures is `header`.
- `views`: four model records `{id,kind,space,title,outline,extentsM}`; use explicit building/level/direction to derive IDs such as `A:L01:plan` and `A:north:elevation`; evidence refs are `{handle,ordinal}`; `extentsM` is two metric axis extents (or null). Outline means the source four boundary LINEs, not datum or DIMENSION helper segments.
- `levels`: two Building A records `{id,status,reason,elevationM,aboveBaseM,witnesses}`; concrete reasons are in the oracle and distinguish missing, cross-view, dimension-override, wrong building, and units. Never attach a geometric value to a review result. `witnesses` lists those scope-specific source refs, including a DIMENSION in the override case.
- `ignoredPaper`: source refs for the four explicit C-series paper decoys; they may never appear as model witnesses. The default system paperspace viewport is outside this comparison.
- `effects`: `{documentWrites:0,historyWrites:0,editableObjects:0,commands:[]}`. This checks the adapter's output protocol; an actual workbench test must independently inspect saved geometry and history to prove no hidden side effects.

The self-test verifies the checker only (9 authored cases and 12 mutated reports rejected). It does not use the expected answers to implement an engine and does not imply product support. A missing report field is deliberately red. No direct browser, network, real project, credentials, or publication needed.
