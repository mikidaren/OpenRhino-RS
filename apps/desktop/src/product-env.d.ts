declare module "*.md?raw" {
  const content: string;
  export default content;
}

interface ImportMetaEnv {
  readonly VITE_SKETCH_RECTANGLE_REGIONS?: string;
  readonly VITE_WALL_CUT?: string;
  readonly BASE_URL: string;
  readonly VITE_COMMUNITY_DWG_LINES?: string;
  readonly VITE_RETAINED_DXF_LINES?: string;
  readonly VITE_TOMO_MIXED_CONTOUR_PREVIEW?: string;
  readonly VITE_TOMO_AUTOMATIC_SHEET_READOUT?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
