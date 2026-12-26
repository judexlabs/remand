# Changelog

All notable changes to this package will be documented in this file.

## [0.4.0](https://github.com/judexlabs/remand/compare/remand@0.3.0...remand@0.4.0) - 2026-12-26

### Bug Fixes

- **adapters:** Harden native ts/rust checks and align manifests ([84f08eb](https://github.com/judexlabs/remand/commit/84f08ebfb16392d0200873a29b9b38260a6d3c33))

### Documentation

- Document TS+Rust scope and native-config-first TS ([1a33437](https://github.com/judexlabs/remand/commit/1a3343711a23d2a98c22e84ef7758d53310e3651))

### Features

- **check:** Dedupe Rust RMD-INT-002 when clippy denies panic escapes ([b391c70](https://github.com/judexlabs/remand/commit/b391c70d88b6c1c0a691a8eda8ab4b485f28cb17))
- **adapters:** Run repo-native TS lint/fmt (vite-plus/oxlint) before managed fallback ([d056bf6](https://github.com/judexlabs/remand/commit/d056bf63ec14e5e52cbaf809b5287fbe29c3b599))
- **config:** Add languages.ts source/lint_command/fmt_command ([736e60d](https://github.com/judexlabs/remand/commit/736e60d79f4f85969afa795cc3400507069a3142))
- **[BREAKING]** **remand:** Drop built-in Go and Python support ([517d4bc](https://github.com/judexlabs/remand/commit/517d4bc918d9b61eb0c2216a47f6318ca01a6bf2))

## [0.3.0](https://github.com/judexlabs/remand/compare/remand@0.2.0...remand@0.3.0) - 2026-12-26

### Features

- **cli:** Add live progress reporting and speed up large-repo checks ([8ff3e89](https://github.com/judexlabs/remand/commit/8ff3e89b447e1abdccbd785e43216413c3fed872))

## [0.2.0](https://github.com/judexlabs/remand/compare/remand@0.1.0...remand@0.2.0) - 2026-12-26

### Bug Fixes

- **adapters:** Wire managed tsgolint path and ephemeral oxlint scoping ([6bf41b4](https://github.com/judexlabs/remand/commit/6bf41b43ca3de1ecc6ad5918857d0ecffd80d3a6))
- **adapters:** Switch ureq TLS backend to ring to drop aws-lc-sys and cmake ([443ab28](https://github.com/judexlabs/remand/commit/443ab283921ad153151652b3c6e9269da27ec519))
- **cli:** Hash post-format tree and block fix on any config-lock violation ([8ec7b5a](https://github.com/judexlabs/remand/commit/8ec7b5a4b12ce4f7dbfe12a2294a8ebb42c1b4dd))
- **adapters:** Handle manifest-only custom languages and keep custom tests under 500 lines ([d5409ae](https://github.com/judexlabs/remand/commit/d5409aec5e08e676dad928119e737a9c70039e04))
- **adapters:** Respect monorepo gitignores, cap Windows argv, and default missing Rust edition to 2015 ([b5f297f](https://github.com/judexlabs/remand/commit/b5f297f2db84e7f322d7848c40f9e39ab9012a3e))
- **adapters:** Reject non-leading parent traversal in archive link targets and fix zip symlink fixtures ([316e5cc](https://github.com/judexlabs/remand/commit/316e5cc52905f1b2183255da51c73b21f002f988))
- **adapters:** Block chained symlink escapes, prefer Windows .exe/.cmd shims, and guard cache clean ([6aa9197](https://github.com/judexlabs/remand/commit/6aa9197dabacb67ac35e98b7b5371968772bcbcd))
- **core:** Strictly validate exact semver prerelease, build metadata, and leading zeros ([ace1340](https://github.com/judexlabs/remand/commit/ace1340153ddf480c80fcb24de5dca4a5bfc2e0c))
- **remand-lint:** Eliminate false positives in sleep, silent-catch, and vitest pragmas ([de1d07e](https://github.com/judexlabs/remand/commit/de1d07ed81776a1881f12546e42142ff8d5abb5f))

### Documentation

- **remand:** Align plugin, release manifest tests, adversarial suite, and repo config with v2 ([3dafcc3](https://github.com/judexlabs/remand/commit/3dafcc3a8dc03be71016e34ace964aedda7b3d7c))

### Features

- **mcp:** Add remand_lint, remand_tools_status, remand_fmt, and remand_fix tools ([20fa8b5](https://github.com/judexlabs/remand/commit/20fa8b58b5a98b62959f8380b132177f47ddaef1))
- **cli:** Add lint and tools subcommands, remove test receipts, and default to agent mode ([a213de8](https://github.com/judexlabs/remand/commit/a213de8b13eb9397a532e9c7832401e9c92f2bf8))
- **adapters:** Add declarative custom language adapter with SARIF/JSON/regex/exit-code parsers ([306e680](https://github.com/judexlabs/remand/commit/306e68090347b101db20417290e3db26f45efd4a))
- **adapters:** Add isolated multi-source managed tool cache with SHA-256 and lockfile integrity ([e76f89d](https://github.com/judexlabs/remand/commit/e76f89d1d67a0960a91eba4e8d80c3b3808a115b))
- **release:** Add RemandManifestV1 generator and CLI/MCP parity test ([28f6baf](https://github.com/judexlabs/remand/commit/28f6baf9d6dbf1cc80830af6ad499d1a6ca50fc6))

### Refactoring

- **adapters:** Drive built-in static adapters from managed tools and ephemeral configs ([a98c8b3](https://github.com/judexlabs/remand/commit/a98c8b3d50499e563132c803355b3be903e045ee))
- **adapters:** Replace external config scraping with deterministic ephemeral configs and custom detection ([3e54265](https://github.com/judexlabs/remand/commit/3e54265ff6e59606fd55f3fbe76956e42b6e9731))
- **core:** Introduce config v2, remove evidence receipts, and trim rule catalog to 31 rules ([dc70098](https://github.com/judexlabs/remand/commit/dc700984a4878b71e2c416434181f93c1dd9749b))

## [0.1.0] - 2026-12-22

### Bug Fixes

- Resolve remand self-check violations failing CI ([ffe7ab3](https://github.com/judexlabs/remand/commit/ffe7ab365f4a79f4c8630b3aae19243138f94738))
- Address final whole-branch review findings ([cc4a06e](https://github.com/judexlabs/remand/commit/cc4a06e8da6735ba2cdfc084e43fc67cb5f452e5))
- **cli:** Prioritize base remand.toml on rename+add and guard test receipt hash drift ([4cba618](https://github.com/judexlabs/remand/commit/4cba618ad2bb532c5e36129e6dbe75e7bb81a256))
- **adapters:** Preserve monorepo scope paths, check deleted files, and scope TS tests/ ([745bde6](https://github.com/judexlabs/remand/commit/745bde66ae4918d5e2b4dfc797a8c2480458576f))
- **guards:** Scope test waivers, lex rust lifetimes, and allow go else-if ([b6582f5](https://github.com/judexlabs/remand/commit/b6582f54a05027e086504775502b646d47709821))
- **guards:** Scope inline waivers to same line and allow blank rustdoc lines ([9fc28b8](https://github.com/judexlabs/remand/commit/9fc28b8ced7957292544ae831bd59c83021ed677))
- **core:** Fix skipped_tests ratchet precedence and nested double-counting ([cf4a33a](https://github.com/judexlabs/remand/commit/cf4a33ac8b73e1874b00ffcfe6b6cacca6cdf1a0))
- **core:** Ignore interHunkContext and split diff module under 500 lines ([d18f1c6](https://github.com/judexlabs/remand/commit/d18f1c6bd9b02d5edb813bf8997cb5db4f114602))
- **core:** Reject unknown fields in remand.toml ([f64c568](https://github.com/judexlabs/remand/commit/f64c56887e27c120030db6e31c172b6c4aedef1b))

### Features

- **release:** Add dual-target OIDC release pipeline, crates packaging, and installer ([bc3f457](https://github.com/judexlabs/remand/commit/bc3f4577a7282ba4046643966da657d50458cbac))
- Add multi-harness agent plugin, docs, CI, and self-dogfooding config ([24a0336](https://github.com/judexlabs/remand/commit/24a0336852ee931da35cc7cd0be32b2c4d1b01ef))
- **mcp:** Add read-only stdio MCP server and 4-language adversarial integration tests ([c7c04b8](https://github.com/judexlabs/remand/commit/c7c04b8f77f07e03ea427287295a975b88f10bcf))
- **cli:** Implement check, fmt, test, init, ratchet, and explain commands ([c2663eb](https://github.com/judexlabs/remand/commit/c2663ebe8044a9786e88186a8950ff4ffb313371))
- **adapters:** Add TS/Rust/Python/Go adapters with JSON normalization and fail-closed guards ([91db441](https://github.com/judexlabs/remand/commit/91db44103504840c4409bcf5feea5acc09d294c2))
- **guards:** Add 4-language test integrity, assertion erosion, sleep, and flake guards ([198d335](https://github.com/judexlabs/remand/commit/198d33583e4a1c3efa6c868bfdafe0e1157ba5c6))
- **guards:** Add 4-language tree-sitter waiver, error honesty, and contract comment guards ([c97879c](https://github.com/judexlabs/remand/commit/c97879c81a91cca90e60237502039cdb396fcf3b))
- **core:** Add scoped BLAKE3 test receipt attestation engine ([8d99251](https://github.com/judexlabs/remand/commit/8d992516887b431cd2c6eeb83a47a35c38170b3e))
- **core:** Add agent config lock, entropy scanner, and polyglot ratchet ([a58bea8](https://github.com/judexlabs/remand/commit/a58bea802e3d2601ae7d90925bbc698eedcf0dc7))
- **core:** Add git plumbing diff engine and BLAKE3 tree hashing ([021ea9f](https://github.com/judexlabs/remand/commit/021ea9f559b76d19d0256ba1c6a2db2c31402567))
- **core:** Add remand.toml config, mode matrix, and diagnostic protocol ([f995bbb](https://github.com/judexlabs/remand/commit/f995bbbeb8f735fc63c5480bb2d77f644cc06553))
