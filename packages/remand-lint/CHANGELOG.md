# Changelog

All notable changes to this package will be documented in this file.

## [0.1.2](https://github.com/judexlabs/remand/compare/@judexlabs/remand-lint@0.1.1...@judexlabs/remand-lint@0.1.2) - 2026-12-24

### Bug Fixes

- **remand-lint:** Ignore cancellable clearTimeout guards and DI default sleep params ([f1e2510](https://github.com/judexlabs/remand/commit/f1e25100e382ebc7e7aa0d10c9bcdd43c5cf40bd))

## [0.1.1](https://github.com/judexlabs/remand/compare/@judexlabs/remand-lint@0.1.0...@judexlabs/remand-lint@0.1.1) - 2026-12-24

### Bug Fixes

- **remand-lint:** Split node:timers callback handling from timers/promises ([41e966b](https://github.com/judexlabs/remand/commit/41e966b95c790c623341caa0e56b939c8fe875dd))
- **remand-lint:** Eliminate false positives in sleep, silent-catch, and vitest pragmas ([de1d07e](https://github.com/judexlabs/remand/commit/de1d07ed81776a1881f12546e42142ff8d5abb5f))

## [0.1.0] - 2026-12-22

### Bug Fixes

- **lint:** Make package-exports stateless and recognize default/assignment/decorated TSDoc exports ([9bce57d](https://github.com/judexlabs/remand/commit/9bce57d6a23f172230c28f740e4f8d0627069a44))
- **lint:** Address review findings across recommended rules and helpers ([46339f9](https://github.com/judexlabs/remand/commit/46339f9fbb170aa7fa073369d432344ea322925f))
- **lint:** Import bundled rules in ESLint harness and harden resolver tracing ([c907d49](https://github.com/judexlabs/remand/commit/c907d494e4b89a2ba09a75a15267680412190303))

### Features

- **release:** Add dual-target OIDC release pipeline, crates packaging, and installer ([bc3f457](https://github.com/judexlabs/remand/commit/bc3f4577a7282ba4046643966da657d50458cbac))
- Add multi-harness agent plugin, docs, CI, and self-dogfooding config ([24a0336](https://github.com/judexlabs/remand/commit/24a0336852ee931da35cc7cd0be32b2c4d1b01ef))
- **lint:** Add strict and layout rules, dual Oxlint/ESLint presets, and catalog parity tests ([06d0f45](https://github.com/judexlabs/remand/commit/06d0f4528d8d75c09b8c01da51649ead931d3f9d))
- **lint:** Implement 10 recommended honesty and test-integrity rules ([90455fe](https://github.com/judexlabs/remand/commit/90455fef71182b9e6233a783826d4219e973bed1))
- **lint:** Scaffold @judexlabs/remand-lint with dual-engine harness and tsconfig alias resolver ([f5e5010](https://github.com/judexlabs/remand/commit/f5e5010f5d21f376d5e1115930151ac6f1759b6f))

### Notes

- Synced with remand@0.1.0
