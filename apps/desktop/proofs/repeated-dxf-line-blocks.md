# Repeated DXF line block pilot

This is an opt-in development-only path. Do not try it before the ordinary Block Delete transaction fix is present (#612). Start Vite with `VITE_DXF_LINE_BLOCK_PILOT=1`; production builds ignore it.

- Start with an ordinary ASCII DXF containing two or more INSERTs of the same LINE-only definition, declared layers, uniform positive XYZ scale and normal XY extrusion. Fit, Save and SelLast use the normal imported curves; a block is not an additional renderer object.
- World curves stay unchanged. The import appends a shared local definition and a placement record with exactly those post-allocation member IDs. Whole-block Move is supported; this pilot does not extend other editing commands.
- Partial layer picks, warnings, nested/mirrored/tilted/array blocks, meshes, notes and files over 512 converted curves stay on the existing path. It never replaces or omits fallback geometry to get a Block.
- Packed DXF proof and read-only retained-reference flows are separate. This pilot is not large drawing acceleration or DWG preservation.

The synthetic `stageDxfLineBlocks.test.ts` covers center/no center, mm conversion, block base, rotation and scale, ownership collision, layer filters and locks, unread block records, original geometry, SelLast receipt, Move, and strict Save/Open.
