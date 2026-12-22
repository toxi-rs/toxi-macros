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

### Documentation

- The README now covers every attribute the derive accepts, every item it generates, what the generated code assumes, and the compile errors a user actually hits with what each one means. Three of those errors name nothing the derive emitted and so said nothing about the cause: `cannot find 'toxi' in the list of imported crates` for a missing facade alias, `the trait bound 'for<'r> User: FromRow<'r, AnyRow>' is not satisfied` for a missing sqlx derive, and `the name 'columns' is defined multiple times` for two models in one module, since a `columns` module is emitted beside each struct.
- `#[validate(...)]` has seven forms, of which the README previously named three. All seven are now documented with the field types they accept, and `tests/ui/pass_validators.rs` compiles a model using every one of them. A `#[validate(...)]` key that is not one of the seven is accepted and ignored, which is now stated rather than discovered.
- `#[model(primary_key = "...")]` takes one name per occurrence. The composite form the README gave, `primary_key = "a", "b"`, is not attribute syntax and stops at `unexpected literal in nested attribute, expected ident`. The attribute changes which columns the INSERT skips and what `is_persisted` reads; `update`, `delete`, `force_delete` and `restore` key on `self.id` in every case. Documented, with the two errors a model without an `id` field reaches.
- `tests/ui/fail_relation_missing_name.rs` and `fail_relation_bad_property.rs` pin the two relation-attribute errors the README quotes.
