# Third-Party Notices & Provenance Ledger

Copyright (c) 2026 mikidaren.

This document records licensing boundaries, public specification references,
fixture provenance rules, and trademark notices for **TOMO3D（图谋）**.

## 1. Repository License Boundaries

- **Core platform (`crates/*`, `apps/desktop`)**: dual-licensed under
  **GNU AGPL-3.0-only** ([LICENSE](LICENSE)) and **Commercial Licenses**
  ([LICENSE-COMMERCIAL.md](LICENSE-COMMERCIAL.md)).
- **Public Plugin SDK exception**: SDK interface files explicitly marked
  `SPDX-License-Identifier: MIT` are licensed under MIT so third-party plugins
  do not inherit AGPL-3.0 copyleft.
- **Optional embedded AI engine (`tomoai-core`)**: maintained separately in
  [`mikidaren/TOMOAI`](https://github.com/mikidaren/TOMOAI) and linked in the
  desktop build only when the optional Cargo feature `tomoai` is enabled
  (default). Building pure CAD with `--no-default-features` excludes all
  `tomoai-core` code.

## 2. Third-Party Dependencies

All Rust and npm runtime/build dependencies are pinned and audited in:

- `Cargo.lock` (and crate/bench/tool lockfiles)
- `apps/desktop/package-lock.json`

- ncoding_rs 0.8.35: pure-Rust text encoding conversion only (legacy DWG
  GB2312/ANSI-936); (Apache-2.0 OR MIT) AND BSD-3-Clause. See the
  [upstream license notices](https://crates.io/crates/encoding_rs/0.8.35).
  No geometry kernel or CAD parser is provided by this dependency.

## 3. Public Interchange Specifications

TOMO3D implements pure-Rust readers and writers from public documentation and
open standards (zero C++ / zero OCCT linkage):

- **STEP (ISO 10303-21, AP214 / AP242)**
- **IFC4 (ISO 16739-1, OpenBIM)**
- **OpenNURBS `.3dm` (V7 / V8)** public format documentation
- **AutoCAD DXF / DWG** public reference documentation
- **glTF / GLB (Khronos Group)**, OBJ, STL, PLY, SVG

## 4. Test Fixtures & Sample Provenance Policy

- All files in `corpus/failures/`, `crates/*/tests/`, and `bench/` must be
  **synthetic**, **author-created**, or **explicitly redistributable open
  samples**.
- No private client drawings, copyrighted architectural models, or unlicensed
  third-party datasets may be committed to this repository.

## 5. Trademark Notice

`Rhinoceros`, `Rhino`, `Grasshopper`, and `openNURBS` are trademarks or
registered trademarks of Robert McNeel & Associates. `SketchUp` is a trademark
of Trimble Inc. `AutoCAD` and `Revit` are trademarks of Autodesk, Inc.

**TOMO3D（图谋）** is an independent open-source project and is **not**
affiliated with, endorsed by, or sponsored by any of the above trademark owners.
References such as *"Rhino-compatible workflow"* describe interoperability and
user-workflow familiarity only.
