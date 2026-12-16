# AC1024 local partial geometry preview

This is an experimental Web source path, off by default, independent of the
strict AC1032 line reader. It does not download a converter or send documents
to a service. Do not enable it in release jobs, hosted deployments, desktop
installers or commercial builds. This integration contains no upstream vendor
assets, real drawings or converter dependency.

## Scope and verification

- The browser worker returns a partial preview only. It accepts AC1024 up to
  2 MiB and limits converted text to 16 MiB, parsed top-level entities to
  50,000, and conversion to 30 seconds. Those limits do not bound total WASM
  memory. The read status must be success or UNHANDLEDCLASS alone. A file
  with no usable supported records, a wrong version, missing EOF or other
  native errors is not imported.
- Class names are declarations, not proof of a particular object's type.
  Proxy counts cover only records present in the translated DXF, separately
  for model space and block definitions. A missing proxy record is not proof
  that its class was recovered. No geometry is reconstructed from proxies.
- Plan, elevation and section suggestions reflect layer names only. They
  establish neither drawing unit, elevation, alignment, nor element height.
  Units are not inferred and coordinates are not moved by default. The
  existing layer picker and explicit commit apply. The usual importer
  expands block references; it does not create groups or shared components.
  This route never binds a TOMO AI modeling-evidence receipt.
- In apps/desktop: run vitest run src/cad/dwg2010.test.ts
  src/cad/dwgLines.test.ts src/cad/readCadSource.test.ts and
  src/__tests__/dwgImportGuidance.test.ts. Without the provisioned local
  assets the preview must fail without committing. With an approved local
  decoder, ensure unitless input stays uncommitted; review unsupported
  entities, test Cancel and Undo; inspect the browser request trace for
  same-origin static GETs only. Use public or synthetic fixtures.

## Independent decoder provisioning is intentionally out of scope

The experimental ABI is reviewed against
[@mlightcad/libredwg-web 0.9.12](https://www.npmjs.com/package/@mlightcad/libredwg-web/v/0.9.12)
([upstream source](https://github.com/mlightcad/libredwg-web), package metadata:
GPL-3.0). Registry tarball SHA-512, base64:
`6rHRtQHMVfhaHzXiHryOg+VcVGxr3iodRPCuQeoaK9CIb+9kYhOCMhqooa8eGDWiivzfDxNUZCa/tF+4/tPulQ==`.
That pins the validation input, not the source tree or an approved build.
The npm tarball does not replace the Corresponding Source.

The browser loader is enabled only in an isolated evaluation build via
`VITE_COMMUNITY_DWG_2010=1`. It expects same-origin files beside the worker
inside `dwg-2010-0.9.12/`: `dist/libredwg-web.js`,
`wasm/libredwg-web.js` and `wasm/libredwg-web.wasm`. Do not add them to
public/ or to the default release. The stock package uses dynamic JS
execution in its generated Embind glue and is **not** compatible with
a policy that permits WebAssembly but forbids dynamic JavaScript. Do not
weaken CSP. A reviewed, reproducible Emscripten no-dynamic-execution
build and strict-CSP acceptance are prerequisites for wider release.

Before enabling in a distribution, review the exact decoder revision,
licenses, notices, build tools/sources (including any glue changes),
and delivery of Corresponding Source under the applicable GPLv3/
AGPLv3 requirements. See [GNU GPLv3](https://www.gnu.org/licenses/gpl-3.0.html)
and [GNU AGPLv3](https://www.gnu.org/licenses/agpl-3.0.html), §13.
This source-only experiment is not an exception for closed-source
redistribution or authorization to bundle the decoder.
