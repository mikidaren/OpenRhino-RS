# TOMO3D Commercial Licensing, Open-Core & Plugin SDK Exception

Copyright (c) 2026 mikidaren.

TOMO3D (图谋) is the brand used for this product and its commercial licensing.

## Dual Licensing (Core Platform)

The core platform (`crates/*`, `apps/desktop`) is available under **GNU AGPL-3.0-only**
(see [LICENSE](LICENSE)).

Commercial entities wishing to embed, modify, white-label, distribute in
closed-source products, or operate hosted commercial SaaS services without the
AGPL-3.0 source-disclosure requirements may obtain a **Commercial License** by
contacting `@mikidaren` via GitHub.

## Open-Core Architecture

Foundational CAD/NURBS/SubD/Blueprint kernels and open research plugins are
developed in this public repository. Advanced commercial, enterprise, cloud and
AI extensions may be distributed separately under commercial terms.

## TOMO3D Core vs. TOMO3D + TOMOAI Commercial Bundle

The desktop crate (`apps/desktop/src-tauri`) gates the embedded `tomoai-core`
engine behind the optional Cargo feature `tomoai` (enabled by default):

- **TOMO3D Core (Pure CAD)**: build with `--no-default-features` to compile the
  desktop app with zero `tomoai-core` linkage or external Git dependency.
- **TOMO3D + TOMOAI Commercial Bundle**: commercial licenses may be issued as a
  single **Bundle License** explicitly covering both the `TOMO3D` core platform
  and the embedded `TOMOAI` engine, eliminating dual-contract ambiguity.

## Plugin SDK Exception (MIT)

The public plugin interface (`apps/desktop/src/plugins/sdk.ts` and future public
plugin SDK crates/headers marked `SPDX-License-Identifier: MIT`) is licensed under
the **MIT License**.

Third-party developers, universities, and studios may build and distribute
open-source or proprietary commercial plugins against the SDK without AGPL-3.0
copyleft extending to independent plugins.

## Contributor License Agreement (CLA)

By submitting a pull request or patch, contributors grant `mikidaren` a
perpetual, worldwide, non-exclusive, royalty-free, irrevocable license to use,
modify, distribute, and relicense the contribution under AGPL-3.0-only, MIT (for
SDK files), and Commercial Licenses.

External pull requests are expected to complete recorded CLA confirmation (e.g.
via CLA Assistant) in addition to passing automated commit attribution checks.
