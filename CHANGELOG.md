# Changelog

All notable changes to this package will be documented in this file.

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
