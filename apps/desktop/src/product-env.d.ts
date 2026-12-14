declare module "*.md?raw" {
  const content: string;
  export default content;
}

interface ImportMetaEnv {
  readonly BASE_URL: string;
  readonly VITE_COMMUNITY_DWG_LINES?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
