# Changelog: `toxi-macros`

Per-crate history extracted from the monolith changelog
([toxi-rs/toxi-macros](https://github.com/toxi-rs/toxi-macros/blob/main/CHANGELOG.md)),
which remains the full documentation hub.

## 4.0.0 - 2026-12-18

### Fixed

- The `Model` derive emitted `$1` placeholders and called the untranslated `execute_query`, so it only ever worked on PostgreSQL. It emits `?` through `toxi_db::query` and the `_sql` methods, so MySQL and SQLite work now.

### Changed

- Generated code needs toxi-db 4.
