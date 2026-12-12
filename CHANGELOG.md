# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

- A relative `layout` in frontmatter is now searched for in the page's directory and then each directory above it, like `_layout.html`.

## [0.3.1](https://github.com/metta-systems/sagys/compare/v0.3.0...v0.3.1) - 2026-12-07

Chores:

- 🐛 Fix Windows CI
- 💚 Update CI actions versions
- 🧹 Add justfile
- 🩹 Fix rustfmt

## [0.3.0](https://github.com/metta-systems/sagys/compare/v0.2.0...v0.3.0) - 2026-12-07

- Add support for MathML/TeX formulas, enable with "math #true" in frontmatter (per-article).
- Fix Windows Ci

## [0.2.0](https://github.com/metta-systems/sagys/compare/v0.1.0...v0.2.0) - 2026-12-06

- Better path handling
- Add bibliography support
- Add shortcodes support
- Remove maudit dependency
- Warn in dev if pages refer to draft pages and would fail build

## [0.1.0](https://github.com/user/repo/releases/tag/v0.1.0) - 2026-12-06

🎉 Initial release.

See doc/manual for user manual.
