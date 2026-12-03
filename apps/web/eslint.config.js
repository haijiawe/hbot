import js from '@eslint/js'
import babelParser from '@babel/eslint-parser'
import reactHooks from 'eslint-plugin-react-hooks'
import reactRefresh from 'eslint-plugin-react-refresh'

/**
 * ESLint 9 flat config.
 *
 * 仓库使用 TypeScript 7 原生编译器，而 typescript-eslint 8 会直接拒绝 TS 7；
 * 因此这里用 Babel 的 TypeScript 语法解析器做“语法 + React 规则”检查，类型
 * 正确性仍由 `tsc --noEmit` 与 `check:no-any` 负责，避免为了 lint 降级 TS。
 */
const tsParserOptions = {
  requireConfigFile: false,
  sourceType: 'module',
  ecmaFeatures: { jsx: true },
  babelOptions: {
    presets: [
      ['@babel/preset-typescript', { allExtensions: true, isTSX: true }],
      ['@babel/preset-react', { runtime: 'automatic' }],
    ],
  },
}

export default [
  {
    ignores: [
      'dist/**',
      'coverage/**',
      'node_modules/**',
      'playwright-report/**',
      'test-results/**',
      'src/generated/**',
      'e2e/**/*-snapshots/**',
    ],
  },
  js.configs.recommended,
  {
    files: ['**/*.{ts,tsx}'],
    languageOptions: {
      parser: babelParser,
      parserOptions: tsParserOptions,
    },
    plugins: {
      'react-hooks': reactHooks,
      'react-refresh': reactRefresh,
    },
    rules: {
      'react-hooks/rules-of-hooks': 'error',
      'react-hooks/exhaustive-deps': 'warn',
      'react-refresh/only-export-components': 'off',
      // tsc 的 noUnusedLocals / noUnusedParameters 已覆盖；核心规则会误报类型引用。
      'no-unused-vars': 'off',
      'no-undef': 'off',
      'no-empty': 'warn',
    },
  },
  {
    files: ['**/*.{js,mjs}'],
    languageOptions: {
      ecmaVersion: 'latest',
      sourceType: 'module',
    },
    rules: {
      'no-undef': 'off',
    },
  },
]
