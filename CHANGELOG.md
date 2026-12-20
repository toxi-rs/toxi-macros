# Changelog: `toxi-macros`

Per-crate history extracted from the monolith changelog
([toxi-rs/toxi-macros](https://github.com/toxi-rs/toxi-macros/blob/main/CHANGELOG.md)),
which remains the full documentation hub.

## 4.0.0 - 2026-12-18

### Fixed

- `#[has_many]` and `#[has_one]` generated code that did not compile. The signatures named `toxi::db::Result`, which carries `sqlx::Error`, while the bodies called `ModelQuery::fetch_all` and `fetch_one`, which answer `OrmResult`, so any model declaring either relation failed to build. Every generated relation method now answers `OrmResult`, the eager halves included, so a caller using a relation lazily in one place and eagerly in another has one error type rather than two. `tests/ui/pass_relations.rs` compiles all six.

- The `Model` derive emitted `$1` placeholders and called the untranslated `execute_query`, so it only ever worked on PostgreSQL. It emits `?` through `toxi_db::query` and the `_sql` methods, so MySQL and SQLite work now.

### Changed

- Generated code needs toxi-db 4.
