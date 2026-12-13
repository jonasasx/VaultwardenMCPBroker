import js from '@eslint/js';
import tseslint from 'typescript-eslint';
import reactHooks from 'eslint-plugin-react-hooks';

export default tseslint.config(
  { ignores: ['dist', 'node_modules', 'e2e/screenshots', 'test-results', 'playwright-report', 'public'] },
  js.configs.recommended,
  {
    files: ['mock/**', 'scripts/**', '*.config.*'],
    languageOptions: { globals: { process: 'readonly', Buffer: 'readonly', setTimeout: 'readonly', URL: 'readonly', console: 'readonly' } },
  },
  ...tseslint.configs.recommended,
  // исходники UI-kit копируются как есть, их не правим
  { files: ['src/components/ui/**', 'src/components/{StateViews,ThemeToggle,PageContainer}.tsx', 'src/pages/KitPage.tsx', 'e2e/kit.spec.ts'], rules: { '@typescript-eslint/no-unused-vars': 'off' } },
  {
    files: ['**/*.{ts,tsx}'],
    plugins: { 'react-hooks': reactHooks },
    rules: {
      ...reactHooks.configs.recommended.rules,
      '@typescript-eslint/no-explicit-any': 'off',
      'no-console': ['error', { allow: ['warn'] }],
    },
  },
);
