// The rules that keep V2 clean. They are errors, not suggestions: CI fails on any warning.
// See docs/ui/README.md for the reasoning behind each rule.
import js from '@eslint/js'
import reactHooks from 'eslint-plugin-react-hooks'
import tseslint from 'typescript-eslint'
import { engineLogic } from './eslint.engine-logic.config.js'

const NO_MOCK = { group: ['@/mock', '@/mock/**', '**/mock/**'], message: 'Only main.tsx may import the mock. Use the data layer (@/data).' }
const NO_ENGINE = { group: ['@engine/**', '**/engine/**'], message: 'The mock engine is not part of the UI. Use generated contract types from @/data.' }
const NO_FEATURES = { group: ['@/features/**'], message: 'Only the app shell may import features.' }
const NO_APP = { group: ['@/app/**'], message: 'Lower layers cannot import the app shell.' }
const NO_DATA = { group: ['@/data/**'], message: 'Shared UI is presentational and cannot import the data layer.' }
const NO_SHARED = { group: ['@/shared/**'], message: 'This layer cannot import shared UI.' }
const NO_ESCAPE = { group: ['../../*', '../../../*'], message: 'A feature cannot reach outside its own folder. Use @/shared or @/data.' }
const NO_OTHER_FEATURE = { group: ['@/features/**'], message: 'Features cannot import each other. Move shared code to @/shared.' }
const NO_TAURI = { group: ['@tauri-apps/**'], message: 'Only src/data/bridge.ts may import Tauri.' }

// A later block replaces the rule of an earlier one, so every list but the bridge's names NO_TAURI.
const imports = (...patterns) => ({ 'no-restricted-imports': ['error', { patterns }] })
const restrict = (...patterns) => imports(NO_TAURI, ...patterns)
const DATA_LAYER = [NO_MOCK, NO_APP, NO_FEATURES, NO_SHARED]

export default tseslint.config(
  { ignores: ['dist', 'node_modules', 'test-results', 'playwright-report', 'coverage', '*.config.js', '*.config.ts'] },
  js.configs.recommended,
  ...tseslint.configs.strictTypeChecked,
  ...tseslint.configs.stylisticTypeChecked,
  {
    languageOptions: { parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname } },
    plugins: { 'react-hooks': reactHooks },
    rules: {
      ...reactHooks.configs.recommended.rules,
      ...restrict(),
      '@typescript-eslint/no-explicit-any': 'error',
      '@typescript-eslint/no-non-null-assertion': 'error',
      '@typescript-eslint/consistent-type-imports': 'error',
      '@typescript-eslint/restrict-template-expressions': ['error', { allowNumber: true }],
      'max-lines': ['error', { max: 300, skipBlankLines: true, skipComments: true }],
      'max-lines-per-function': ['error', { max: 60, skipBlankLines: true, skipComments: true }],
      complexity: ['error', 12],
      'max-depth': ['error', 4],
      'max-params': ['error', 5],
      eqeqeq: ['error', 'always', { null: 'ignore' }],
      'no-console': ['error', { allow: ['warn', 'error'] }],
      'no-var': 'error',
      'prefer-const': 'error',
      'no-restricted-globals': ['error',
        { name: 'fetch', message: 'Only the data layer (src/data) may call fetch.' },
        { name: 'WebSocket', message: 'Only the data layer (src/data) may open sockets.' },
        { name: 'EventSource', message: 'Only the data layer (src/data) may open event streams.' },
      ],
      'no-restricted-syntax': ['error',
        { selector: "JSXAttribute[name.name='style']", message: 'No inline styles. Use a CSS Module and the tokens in theme/tokens.css.' },
        { selector: "JSXOpeningElement[name.name='div'] > JSXAttribute[name.name='onClick']", message: 'A clickable div is not accessible. Use a <button>.' },
        { selector: 'ImportExpression[source.value=/^@tauri-apps/]', message: 'Only src/data/bridge.ts may import Tauri.' },
      ],
    },
  },
  // Layer boundaries (one-way: app → features → shared / data → contract).
  { files: ['src/features/**'], rules: restrict(NO_MOCK, NO_ENGINE, NO_APP, NO_OTHER_FEATURE, NO_ESCAPE) },
  { files: ['src/shared/**'], rules: restrict(NO_MOCK, NO_ENGINE, NO_APP, NO_FEATURES, NO_DATA) },
  { files: ['src/data/**'], rules: restrict(...DATA_LAYER) },
  { files: ['src/data/bridge.ts'], rules: imports(...DATA_LAYER) },
  { files: ['src/app/**'], rules: restrict(NO_MOCK, NO_ENGINE) },
  { files: ['src/engine/**'], rules: restrict({ group: ['@/**', 'react', 'react-dom'], message: 'The engine is pure TypeScript and depends on nothing else.' }) },
  { files: ['src/mock/**'], rules: restrict(NO_FEATURES, NO_SHARED, NO_APP) },
  // The data layer and the mock are the only places that touch the network.
  { files: ['src/data/**', 'src/mock/**'], rules: { 'no-restricted-globals': 'off' } },
  // No engine logic in the UI (REQ-UI-056). The frozen mock is the only exception, by name, and its
  // two lines go when it goes (ADR-0028).
  {
    files: ['**/*.{ts,tsx,js,jsx,mjs,cjs}'],
    ignores: ['src/engine/**', 'src/mock/**'],
    plugins: { engine: engineLogic },
    rules: { 'engine/no-logic': 'error' },
  },
  // Tests may be long and may poke at internals.
  {
    files: ['**/*.test.{ts,tsx}', 'tests/**'],
    rules: { 'max-lines-per-function': 'off', 'max-lines': 'off', '@typescript-eslint/no-non-null-assertion': 'off' },
  },
  // Generated by `cargo xtask gen-contract`, never edited by hand: only the rules its output breaks are off.
  {
    files: ['src/contract/**'],
    rules: {
      'max-lines': 'off',
      '@typescript-eslint/consistent-type-definitions': 'off',
      '@typescript-eslint/consistent-indexed-object-style': 'off',
      '@typescript-eslint/array-type': 'off',
    },
  },
)
