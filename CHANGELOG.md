# Changelog: `toxi-macros`

Per-crate history extracted from the monolith changelog
([toxi-rs/toxi-macros](https://github.com/toxi-rs/toxi-macros/blob/main/CHANGELOG.md)),
which remains the full documentation hub.

## 4.0.0 - 2026-12-18

### Fixed

- `#[has_many]` and `#[has_one]` generated code that did not compile. The signatures named `toxi::db::Result`, which carries `sqlx::Error`, while the bodies called `ModelQuery::fetch_all` and `fetch_one`, which answer `OrmResult`, so any model declaring either relation failed to build. Every generated relation method now answers `OrmResult`, the eager halves included, so a caller using a relation lazily in one place and eagerly in another has one error type rather than two. `tests/ui/pass_relations.rs` compiles all six.

- `#[model(primary_key = ...)]` could not be used at all. The composite form the derive's own error message prescribes, `primary_key = "a", "b"`, stopped at `unexpected literal in nested attribute, expected ident`, because `parse_nested_meta` refuses a bare literal. The single form generated `is_persisted` as `self.field != Default::default()`, which fails `E0283` the moment `serde_json` is in the graph, and it is in every toxi-db graph, because `serde_json` supplies `impl PartialEq<Value> for i64`. And `update`, `delete`, `force_delete` and `restore` keyed on `self.id` whatever the attribute said, so a struct with no `id` field reached `E0609: no field 'id'`. The attribute is now read by a hand-rolled parser that takes both spellings, `is_persisted` asks each key field by that field's own type, and every generated statement keys on the declared columns, so a join table with no `id` compiles and writes `WHERE user_id = ? AND team_id = ?`. `schema()` marks the declared fields as the primary key rather than whatever is called `id`. `tests/ui/pass_composite_pk.rs` compiles four such models, including one with soft deletes; `fail_unknown_primary_key.rs` pins the error for a name that is not a field.

- Relations on a struct with no `id` field reached `E0609` from inside generated code. `has_many`, `has_one` and `belongs_to` join on `self.id` and key their eager-load map by it, so the derive now says that instead.

- The `Model` derive emitted `$1` placeholders and called the untranslated `execute_query`, so it only ever worked on PostgreSQL. It emits `?` through `toxi_db::query` and the `_sql` methods, so MySQL and SQLite work now.

### Changed

- Generated code needs toxi-db 4.

### Documentation

- The README now covers every attribute the derive accepts, every item it generates, what the generated code assumes, and the compile errors a user actually hits with what each one means. Three of those errors name nothing the derive emitted and so said nothing about the cause: `cannot find 'toxi' in the list of imported crates` for a missing facade alias, `the trait bound 'for<'r> User: FromRow<'r, AnyRow>' is not satisfied` for a missing sqlx derive, and `the name 'columns' is defined multiple times` for two models in one module, since a `columns` module is emitted beside each struct.
- `#[validate(...)]` has seven forms, of which the README previously named three. All seven are now documented with the field types they accept, and `tests/ui/pass_validators.rs` compiles a model using every one of them. A `#[validate(...)]` key that is not one of the seven is accepted and ignored, which is now stated rather than discovered.
- `#[model(primary_key = "...")]` takes one name, or several for a composite key, written as `primary_key = "a", "b"` or as `primary_key = "a", primary_key = "b"`. The README now spells out what the named fields change: the INSERT and UPDATE column lists, `is_persisted`, the `primary_key` flag in `schema()`, and the WHERE clause of `update`, `delete`, `force_delete` and `restore`. Relations are the one thing that still wants an `id`.
- `tests/ui/fail_relation_missing_name.rs` and `fail_relation_bad_property.rs` pin the two relation-attribute errors the README quotes.
