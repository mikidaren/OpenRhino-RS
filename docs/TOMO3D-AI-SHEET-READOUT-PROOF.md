# TOMO AI drawing recognition UI, local preview proof

This review-only candidate is based on the exact tree of the mixed DXF contour-preview draft. It adds advisory local evidence to the real App, not a drawing authority, executable plan, document mutation, or project-file field. By default the route is off. Use `VITE_TOMO_AUTOMATIC_SHEET_READOUT=1` to exercise it with an independently generated synthetic DXF. The explicit selected-outline pilot stays separate; it is not a fallback for the automatic wish.

## Expected workflow

1. Enter **给我按照图纸建模** in the existing TOMO AI prompt, then **规划生成 Plan** (or use `TomoAI Prompt="给我按照图纸建模"`). This route does not use a hosted provider or populate a command script, even if the user has one configured.
2. With a live, supported local DXF source, display automatically identified plan/elevation/section regions, source records, unit evidence, corresponding views and height from source levels. The UI may display candidate regions, but never treats them as source-supported without attributed evidence. A paper layout scale does not by itself establish model units.
3. If a material ambiguity remains, show the **first** targeted question. Display the other evidence without asking the user to mark every region or enter height before recognition. Without a live source, say it was not identified; do not assume that visible curves, archived results, or old DXF import previews are authority.
4. Only a complete live advisory projection permits **确认识图结果**, once. That action acknowledges the preview in memory. It does not approve, execute, or stage geometry. App retains its normal model/selection/history.

`DrawingSheetReader` projects source-backed evidence for presentation, not parser DTOs or an authorization token. Its opaque scope spans active document, source and evidence revision; its identity must change on source invalidation and cannot come back on reopen of identical bytes. The optional reader is fed only by a successful real CAD import of the same immutable local File. Its dedicated worker runs on the wish, never on import: selecting a replacement invalidates immediately, even before file reading finishes; a canceled replacement does not revive the old source. A cold-open project contains scene geometry but no live raw-source lease. The read-only module worker locally decodes up to 16 MiB, using the four exact browser modules from the paired-analyzer checkpoint `8f800dc`. This bounded trial covers the independently verified ASCII/UTF-8 DXF subset, not arbitrary DWG/PDF or comprehensive architectural plan reading. Paper-space annotations are not proof of model dimensions.

## Verify

- From `apps/desktop`: `npm test -- src/ai/drawingSheetReadout.test.tsx src/ai/drawingIntent.test.ts`; `npx tsc --noEmit`.
- With the opt-in local App, prepare `node tools/cad-smoke/ai-sheet-readout-route.cjs http://127.0.0.1:5173/` (Playwright + Chromium). It covers actual Plan and command entry points without a reader, a configured but forbidden external provider, and no Save diff. Run the separate independent A-A React replay to verify actual synthetic DXF source, a conflicting title, cold Open and late Worker deliveries; do not count the isolated projection and transport unit tests as browser evidence.
