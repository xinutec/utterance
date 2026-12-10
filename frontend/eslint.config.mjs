// @ts-check
// ESLint flat config for the Angular frontend. Type-aware: typescript-eslint
// recommendedTypeChecked + stylisticTypeChecked (parserOptions.projectService)
// for usage bugs tsc and syntactic lint miss (floating/misused promises, unsafe
// `any`, await-thenable), plus the Angular rules — external templates only, and
// template accessibility.

import angular from "angular-eslint";
import tseslint from "typescript-eslint";

export default tseslint.config(
  // An eslint-disable that disables nothing is dead debt; ESLint only warns by default.
  { linterOptions: { reportUnusedDisableDirectives: 'error' } },
  // A bare takeUntilDestroyed() throws outside an injection context (NG0203).
  {
    files: ['src/**/*.ts'],
    rules: { '@angular-eslint/no-implicit-take-until-destroyed': 'error' },
  },
  // ts-rs writes src/app/generated/ from the Rust types — don't lint generated code.
  { ignores: ["src/app/generated/**"] },
  {
    files: ["src/**/*.ts"],
    extends: [
      ...tseslint.configs.recommendedTypeChecked,
      ...tseslint.configs.stylisticTypeChecked,
      ...angular.configs.tsRecommended,
    ],
    languageOptions: {
      parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname },
    },
    processor: angular.processInlineTemplates,
    rules: {
      "@angular-eslint/component-max-inline-declarations": ["error", { template: 0, styles: 0 }],
      // `x as Shape` is a claim, not a check — and it is the one hole in the
      // otherwise-total protection against a value reaching the screen in the
      // wrong shape. dev-lint's DL-ANGULAR-STRINGIFIED-OBJECT types every
      // template expression honestly, so the only way to fool it is with a type
      // we manufactured ourselves. Narrow at the boundary instead.
      "@typescript-eslint/no-unsafe-type-assertion": "error",
      "@typescript-eslint/no-empty-function": "off",
    },
  },
  {
    // Tests legitimately use `any` for mocks, DOM stubs and fixtures — relax the
    // unsafe-any family here; app code stays fully type-checked.
    files: ["src/**/*.spec.ts"],
    rules: {
      // A double asserted into the interface it stands in for is the whole
      // point of a double; getting it wrong fails a test, it never reaches a
      // user. App code stays strict.
      "@typescript-eslint/no-unsafe-type-assertion": "off",
      "@typescript-eslint/no-unsafe-member-access": "off",
      "@typescript-eslint/no-unsafe-call": "off",
      "@typescript-eslint/no-unsafe-assignment": "off",
      "@typescript-eslint/no-unsafe-argument": "off",
      "@typescript-eslint/no-unsafe-return": "off",
    },
  },
  {
    // The layout harness and the Playwright config. Named on the lint command
    // too: a path on the command line with no matching block here lints nothing
    // and warns on every run — a check that looks present and is not.
    //
    // No Angular rules: there are no components here, only Playwright specs and
    // the config. Type-aware all the same, because the harness is the only gate
    // that sees what a phone suffers, and one that quietly stopped asserting
    // would look exactly like one that passes.
    files: ["e2e/**/*.ts", "playwright.config.ts"],
    extends: [...tseslint.configs.recommendedTypeChecked, ...tseslint.configs.stylisticTypeChecked],
    languageOptions: {
      // The e2e program itself, so lint sees what `typecheck:e2e` checks —
      // Node's types among it — rather than a default project without them.
      parserOptions: { project: "./tsconfig.e2e.json", tsconfigRootDir: import.meta.dirname },
    },
    rules: {
      // Same reasoning as the specs above: `page.evaluate` hands back whatever
      // the browser had, and a wrong shape fails the harness rather than
      // reaching a user.
      "@typescript-eslint/no-unsafe-type-assertion": "off",
    },
  },
  {
    files: ["src/**/*.html"],
    extends: [...angular.configs.templateRecommended, ...angular.configs.templateAccessibility],
  },
);
