# toxi-macros

One derive: `#[derive(Model)]`, which writes the `Model` impl toxi-db's ORM
needs. You do not normally depend on this crate directly, because toxi-db
re-exports the derive.

```toml
[dependencies]
toxi-db = "4"
sqlx = { version = "0.8", default-features = false, features = ["derive"] }
```

The generated code refers to `::toxi::db::*`, so the `toxi` facade has to
resolve. With toxi-db on its own, alias it. `FromRow` is sqlx's derive and
needs sqlx as a direct dependency either way.

```rust
extern crate toxi_db as toxi;

use sqlx::FromRow;
use toxi_db::Model;

#[derive(Model, FromRow)]
#[model(table = "users")]
struct User {
    id: i64,
    name: String,
    #[validate(email)]
    email: String,
}
```

Attributes: `#[model(table = "...")]` or `#[model(table_name = "...")]` for
the table, `#[model(primary_key = "a", "b")]` for a composite key,
`#[validate(email)]`, `#[validate(url)]` and
`#[validate(length(min = 1, max = 100))]` on fields, and `has_many`,
`has_one` and `belongs_to` for relations. A `deleted_at` field turns on soft
deletes, so `delete` sets the timestamp and `restore` clears it.

The struct needs an `id` field of type `i64`, `Uuid` or `String`, unless you
give a `primary_key`. Everything else is a column. `created_at` and
`updated_at` are filled in for you when they are `i64` or `DateTime`.

Since 4.0.0 the derive emits `?` placeholders through `toxi_db::query` and
the `_sql` methods. Before that it emitted `$1` and called the untranslated
`execute_query`, so it only ever worked on PostgreSQL.

[Docs](https://rust-toxi.dev/docs/toxi-macros) ·
[Repo](https://github.com/toxi-rs/toxi-macros) ·
[Changelog](https://github.com/toxi-rs/toxi-macros/blob/main/CHANGELOG.md)
