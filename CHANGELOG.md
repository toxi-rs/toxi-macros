# Changelog: `toxi-macros`

Per-crate history extracted from the monolith changelog
([toxi-rs/toxi-macros](https://github.com/toxi-rs/toxi-macros/blob/main/CHANGELOG.md)),
which remains the full documentation hub.

## Unreleased

### Added

- `#[derive(FromRow)]`, re-exported as `toxi_db::FromRow`. It writes the row reading through toxi-db's sqlx, so a model no longer needs sqlx in your `Cargo.toml`. Takes `#[sqlx(rename)]`, `#[sqlx(default)]` and `#[sqlx(skip)]`. sqlx's own derive still works.

## 4.0.0 - 2026-12-18

`#[api]` writes the OpenAPI description of a handler from its signature and doc comment.

### Added

- `#[api]` for toxi-openapi: describes a handler from its doc comment and signature, with tags, operation ids, extra responses, security, `public`, `deprecated`, `hidden` and `strict`. The function itself is left as written.

### Fixed

- Models with `#[has_many]` or `#[has_one]` compile. Every generated relation method, lazy and eager, returns `OrmResult`.
- `#[model(primary_key = ...)]` works for single and composite keys, written as `primary_key = "a", "b"` or `primary_key = "a", primary_key = "b"`. Generated statements, `is_persisted` and `schema()` all use the declared key, so a join table with no `id` field works.
- A relation on a struct with no `id` field gives a clear compile error.
- Generated SQL uses `?` placeholders translated per backend, so models work on SQLite and MySQL as well as PostgreSQL.

### Changed

- Generated code needs toxi-db 4.
- A model that has an `id` field and also declares `#[model(primary_key = "other")]` keys its writes on `other`.
- The minimum supported Rust version is now 1.89.

### Documentation

- The README is now a quick start, with a full reference in `docs/reference.md` covering every attribute, all seven validators, what is generated and the compile errors you may see. Both are compiled as doctests.
