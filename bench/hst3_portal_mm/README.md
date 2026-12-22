# Exact native whole-millimetre planar portal STEP

The original W0/W1 dimensional checkpoint is not replaced by a dyadic
substitute. The bounded STEP route emits the normal AP214/AP242 planar
faces, line curves, original topology labels and real SI millimetres.
Only the labelled native representation context selects integer-domain
reconstruction; ordinary legacy metre/mm STEP paths are unchanged.
No topology-only mesh, private geometry record or tolerance relaxation.

Actual FreeCAD 1.0.0 readback: original before, moved W0 and placed W1,
both STEP schemas, **6/6** single valid closed solids and **270/270** actual
material probes; each volume 5.31 m³, surface 58.94 m². Native cold
structural equality, actual STEP byte re-export, and further certified
whole-mm opening movement all passed. **Raw native archive bytes are not
identical**: each read-back exhibits 14 signed-zero representation changes.
This is explicit; native source archives are left untouched, IDs and all
nonzero geometry/parameters compare structurally equal. No claim of
raw native byte equality across STEP. The previous four wall refusals
remain recorded in the earlier relation proof.

Frozen input hashes, native binary SHA and artifact STEP hashes are in
`receipt.json`. Re-run with:
`PYTHONPATH=/usr/lib/freecad-python3/lib /usr/bin/python3 -B verify.py --cli /path/to/tomo3d --before /path/to/original-before.json --after /path/to/original-moved.json --out /path/to/new-proof`.
