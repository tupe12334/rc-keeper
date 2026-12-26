import js from "@eslint/js";
import agent from "eslint-config-agent/recommended-incremental";
import reactHooks from "eslint-plugin-react-hooks";
import globals from "globals";
import tseslint from "typescript-eslint";

// The preset reports everything as a warning. Re-apply the rules this repo
// already enforced so they stay errors. Rules only: the preset registers the plugins.
const enforcedRules = Object.assign(
  {},
  js.configs.recommended.rules,
  ...tseslint.configs.recommended.map((config) => config.rules),
);

// The preset bundles an older react-hooks plugin under "react-hooks", so the
// repo's v7 recommended rules run under an alias to keep that coverage.
const hooksV7Rules = Object.fromEntries(
  Object.entries(reactHooks.configs.recommended.rules).map(([name, level]) => [
    name.replace("react-hooks/", "react-hooks-v7/"),
    level,
  ]),
);

export default [
  ...agent,
  { ignores: ["dist", "node_modules"] },
  {
    files: ["**/*.{ts,tsx}"],
    languageOptions: { globals: globals.browser },
    plugins: { "react-hooks-v7": reactHooks },
    rules: { ...enforcedRules, ...hooksV7Rules },
  },
];
