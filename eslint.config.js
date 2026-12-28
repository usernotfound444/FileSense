import js from '@eslint/js'
import ts from 'typescript-eslint'
export default ts.config({ ignores: ['dist/**', 'node_modules/**', 'src-tauri/**', '.tools/**', 'coverage/**'] }, js.configs.recommended, ...ts.configs.recommended, { files: ['**/*.cjs'], languageOptions: { globals: { module: 'readonly' } } }, { files: ['**/*.{ts,tsx}'], languageOptions: { globals: { window: 'readonly', document: 'readonly', navigator: 'readonly', setTimeout: 'readonly', clearTimeout: 'readonly', console: 'readonly', HTMLElement: 'readonly' } } })

