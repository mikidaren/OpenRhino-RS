# G3 native standard occurrence fixture

`author-m-v7.3dm` is newly authored synthetic fixture geometry, not a customer or third-party drawing. It was written and cold-read with the official McNeel `rhino3dm` 9.2.0 Python wheel (PyPI wheel SHA-256 `644ee2ef8f10102368432eee8a3590fe074e0a391cc54a237ad1632085a3a1d4`). Source geometry is authored by this test project, with the project's fixture licensing; the external library is only an independent test tool, not a runtime dependency.

Original file length: 21,306 bytes. SHA-256:
`19553754687a8fa5d22e50f0baa849f91ad7121a3d37c5ff78e949b701b32717`

Create a local exact box using `Brep.CreateFromBox` with corners `(0,0,0)` and `(2,1,5/1024)` in metres. Create one static definition `G3 shared local slab` with this single member and one layer. Place three instances sharing the definition, distinct GUIDs, same occurrence name, proper 90-degree rotation about Z (rows `(0,-1,0)`, `(1,0,0)`, `(0,0,1)`). For `b=0,1e7,1e8`, origin `(b+5/1024,b-2,3+5/1024)`. The member stays local and is never baked. Native V7 writes this original archive. McNeel cold read verified the single solid member (8 vertices, 12 edges, 6 faces) and all authored matrices, member and occurrence IDs. A fresh regeneration may assign different GUIDs/metadata and is not expected to be byte-identical to this immutable fixture.

The original file legitimately has native table data outside the TOMO canonical graph. Test first verifies that normal strict writer refuses that external source and leaves its session unchanged. The positive cases deliberately create a new explicit authored supported graph of the known geometry and relations from this synthetic specimen, in metres/millimetres and native V7/V8. This is **not** a lossless rewrite of the original external archive or recovery of arbitrary original root-body identity. The test verifies complete exact canonical graph and geometry, native GUID/geometry-handle relationship, exact unit conversion, cold read and byte-identical re-export. Test also proves nonreversible mm/SI coordinate and ordinary placed-root writer refusal are atomic.

No geometry, ID, or original source omission is silently restored by ordinary 3DM graph import.
