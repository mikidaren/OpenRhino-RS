# Additive A-A section acceptance (two real DXF files)

The frozen parent nine inputs, expected values, and comparator are unchanged. The new DXF specimens retain the four original views, matching L01/L02 evidence and distracting paper viewport. They add a fifth model-space frame with a real building section: two plan-space cutting-plane LINEs, four arrowhead SOLIDs, four physical endpoint A TEXT records, independent section outline/slab/poche LINEs, two shared datum guides/labels, and a real aligned DIMENSION. The section looks just as wide/high as the elevations; the A-A cut evidence must not be reduced to bounding-box matching.

Both use +0 mm at level L01 and +3.200 m at L02 in the section itself, supported by north/south elevation witnesses. There is a genuinely authored controlled difference: the same two bilingual titles identify the A-A cut in both specimens, and only model entity `E002`, group 1 text, changes. Correct is English “SECTION A-A | BUILDING A” and Chinese “剖面图 A-A | BUILDING A”. The opposed qualifier case changes the Chinese title to Building B. Recognize equivalent view kinds/keys, but never flatten a different building qualifier into an alias.

| Case | Section outcome | Existing 4 views and 2 independent levels |
| --- | --- | --- |
| `section-aa-equivalent` | Confirm Building A / A-A and link both shared datums, retaining both raw title refs. No question. | Still confirmed. |
| `section-aa-qualified-conflict` | Keep section building unresolved. One targeted A-A question about Building A vs B; both raw title refs attached. No section-derived level/geometry authority. | Still confirmed; do not block or rewrite the whole sheet. |

## Invocation

```sh
XDG_CACHE_HOME=/tmp PYTHONDONTWRITEBYTECODE=1 python3 tools/cad-wish-multiview/section/generate_section.py /tmp/wish-sections
PYTHONDONTWRITEBYTECODE=1 python3 tools/cad-wish-multiview/section/check_section.py /tmp/wish-sections --self-test
PYTHONDONTWRITEBYTECODE=1 python3 tools/cad-wish-multiview/section/check_section.py /tmp/wish-sections --adapter node /path/to/read-only-adapter.cjs
```

This uses the unchanged parent six-field report and adds a single `section` record. See `check_section.py` for the fully checked shape. In particular:

- `section.id` is `section:A-A`, `kind` section, `space` model, and `building` either A or null. `status` is confirmed or review. `titles` lists both `{building,source}` rows, not deduplicated.
- `cuts` records both plan IDs using `{id,centerline,arrowheads,endNames}`; `outline` and `interior` retain their exact source witnesses. All refs are original `{handle,ordinal}`, including each physical arrowhead. `extentsM` stays a measurement, not permission.
- `levels` lists shared level IDs with physical and above-base values plus combined evidence. The conflict case's **section-local** levels list is empty; the report's existing levels are not. `question` is null for equivalent titles; in the conflict case it is one bounded structure with code `conflicting-qualified-section-title`, scope `section:A-A`, buildings A/B, and both qualified title refs.

Generator asserts both workbooks pass ezdxf's audit with zero fixes, 4 model SOLID arrowheads and 5 true dimensions. It also asserts that among all model/paper entity records only `E002.text` differs. The checker self-test (2 positives, 9 tampered outputs rejected) validates comparison logic only; it is not engine proof. The integration run must not pass by producing silent refusal for the confirmed case or by shading over the targeted question in the opposed case.
