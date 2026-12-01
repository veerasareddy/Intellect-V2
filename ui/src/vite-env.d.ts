/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** `mock` (default) or `live`. See src/data/source.ts. */
  readonly VITE_DATA_SOURCE?: string
}

interface ImportMeta {
  readonly env: ImportMetaEnv
}
