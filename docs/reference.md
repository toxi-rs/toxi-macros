# Model derive reference

Everything `#[derive(Model)]` accepts and generates. See the
[README](../README.md) for a quick start.

## What it needs in scope

```rust
extern crate toxi_db as toxi;

use toxi_db::{FromRow, Model};

#[derive(Model, FromRow)]
#[model(table = "users")]
struct User {
    id: i64,
    name: String,
    #[validate(email)]
    email: String,
}
```

Three things have to be in place. Each one, when missing, gives a compile
error that does not name the cause, so here they are with their errors.

**The name `toxi` has to resolve.** Everything the derive emits is written
as `::toxi::db::something`, an absolute path. Through the `toxi` facade it
resolves already. With toxi-db on its own, add `extern crate toxi_db as
toxi;` once, at the crate root.

```text
error[E0433]: cannot find `toxi` in the list of imported crates
```

**`FromRow` has to be derived next to it.** `Model` requires it as a
supertrait. `toxi_db::FromRow` reaches sqlx through toxi-db, so your
crate does not need sqlx. It reads each column by field name and takes
`#[sqlx(rename = "col")]`, `#[sqlx(default)]` and `#[sqlx(skip)]`. For
other sqlx options, depend on sqlx and derive `sqlx::FromRow`. Leaving
`FromRow` off gives:

```text
error[E0277]: the trait bound `for<'r> User: FromRow<'r, AnyRow>` is not satisfied
```

**One model per module.** The derive emits a module called `columns` beside
the struct. Two models in one module means two modules called `columns`.

```text
error[E0428]: the name `columns` is defined multiple times
```

Put each model in its own file or its own `mod` block.

## What it generates

Three items, for a struct called `User`.

### 1. `impl Model for User`

| Item | Body |
|---|---|
| `table_name()` | the table name, as a `&'static str` |
| `schema()` | a `TableSchema`, one `ColumnSchema` per field |
| `fields()` | every field name, in declaration order |
| `has_soft_delete()` | `true` when there is a `deleted_at` field |
| `create()` | the INSERT, wrapped in the save and create hooks |
| `update()` | the UPDATE, wrapped in the save and update hooks |
| `delete()` | soft or hard, wrapped in the delete hooks |
| `force_delete()` | always a hard DELETE, no hooks |
| `restore()` | clears `deleted_at`, only when there is one |
| `validate()` | the `#[validate(...)]` checks, in field order |
| `is_persisted()` | whether the key looks set |

The rest of `Model` (`find`, `all`, `find_many`, `find_or_fail`,
`all_paginated`, `query`, `save`, `save_checked`, `insert_many`,
`update_many` and the eight lifecycle hooks) comes from the trait's default
methods.

The statements, for a model with `id`, the timestamps and a `deleted_at`:

```text
create        INSERT INTO users (name, email, created_at, updated_at) VALUES (?, ?, ?, ?)
update        UPDATE users SET name = ?, email = ?, updated_at = ? WHERE id = ?
delete        UPDATE users SET deleted_at = ? WHERE id = ?
force_delete  DELETE FROM users WHERE id = ?
restore       UPDATE users SET deleted_at = NULL WHERE id = ?
```

The `?` placeholders are rewritten for whichever backend the pool is
connected to, so the same model works on SQLite, PostgreSQL and MySQL.
A model with no columns beyond its key gets `INSERT INTO users DEFAULT
VALUES`, which SQLite and PostgreSQL accept and MySQL does not.

`create` does not read the generated key back. A model inserted with
`id: 0` still holds `id: 0`.

### 2. `pub mod columns`

A `&'static str` constant per field, named in upper case:

```rust
extern crate toxi_db as toxi;
use toxi_db::{FromRow, DbPool, Model};

#[derive(Model, FromRow)]
#[model(table = "users")]
struct User {
    id: i64,
    email: String,
}

async fn by_email(db: &DbPool) -> toxi_db::OrmResult<Vec<User>> {
    User::query().filter_eq(columns::EMAIL, "ada@example.com").fetch_all(db).await
}
```

It is a sibling of the struct, not an associated item, so write
`columns::EMAIL`, not `User::columns::EMAIL`.

### 3. `impl User` with the relation methods

Only when there is a relation attribute. See below.

## Attributes

### `#[model(...)]`, on the struct

| Form | Effect |
|---|---|
| `table = "users"` | the table name |
| `table_name = "users"` | the same thing, other spelling |
| `primary_key = "user_id"` | names the key field |

`table` and `table_name` are interchangeable; giving both is an error:

```text
error: use either `table_name` or `table` in #[model(...)], not both
```

With neither, the table name is the struct name lowercased with an `s`
appended: `User` becomes `users`, and `Status` becomes `statuss`, so name
irregular tables explicitly.

Any other key is refused:

```text
error: unsupported model attribute; expected `table_name = "..."`, `table = "..."`, or `primary_key = "..."`
```

### The primary key

With no `#[model(primary_key = ...)]` the derive wants a field called
`id`, typed `i64`, `Uuid` or `String`.

```text
error: Model derive requires an `id` field or #[model(primary_key = "field1", "field2")] for composite keys
error: Model derive requires `id` to be of type i64, Uuid, or String
```

`primary_key` names the key instead. One name, or several for a composite
key, written either way:

```rust
extern crate toxi_db as toxi;
use toxi_db::{FromRow, Model};

#[derive(Model, FromRow)]
#[model(table_name = "memberships", primary_key = "user_id", "team_id")]
struct Membership {
    user_id: i64,
    team_id: i64,
    role: String,
}
```

```text
#[model(primary_key = "user_id", "team_id")]
#[model(primary_key = "user_id", primary_key = "team_id")]
```

A name that is not a field is caught at compile time:

```text
error: Primary key field `tean_id` not found in struct
```

The named fields are the ones left out of the INSERT and UPDATE column
lists, the ones `is_persisted` looks at, the ones `schema()` marks
`primary_key`, and the WHERE clause of the generated `update`, `delete`,
`force_delete` and `restore`. So a join table with no `id` at all works:

```text
UPDATE memberships SET role = ? WHERE user_id = ? AND team_id = ?
DELETE FROM memberships WHERE user_id = ? AND team_id = ?
```

`is_persisted` asks each key field whether it is still at its zero value,
by that field's own type: `> 0` for an `i64`, `!is_nil()` for a `Uuid`,
`!is_empty()` for a `String`, and `!= Default::default()` for anything
else.

Relations need an `id` field, because they join on it and key the
eager-load map by it. Without one you get:

```text
error: relations need an `id` field: they join on it and key the eager-load map by it
```

### Timestamps and soft deletes, by field name

Three field names are recognised by name, with no attribute needed.

| Field | Allowed types | What the derive does |
|---|---|---|
| `created_at` | `i64`, `DateTime` | set on `create` |
| `updated_at` | `i64`, `DateTime` | set on `create` and `update` |
| `deleted_at` | `Option<i64>`, `Option<DateTime>` | turns on soft deletes |

An `i64` holds a Unix timestamp in seconds, taken from `chrono::Utc::now()`.
Both the column and the field in memory are written. The wrong type is a
compile error:

```text
error: `created_at` must be i64 or DateTime for automatic timestamp support
error: `deleted_at` must be Option<i64> or Option<DateTime> for soft-delete support
```

All four of `id`, `created_at`, `updated_at` and `deleted_at` are left out
of the INSERT and UPDATE column lists, along with any `primary_key` field.
Everything else is a column, named after the field.

### `#[validate(...)]`, on a field

The checks become the body of `validate()`, which `save` and `save_checked`
run before writing. They run in field order and the first failure returns.

| Attribute | Checks | Field type |
|---|---|---|
| `email` | matches `^[^@\s]+@[^@\s]+\.[^@\s]+$` | `String` |
| `url` | matches `^https?://[^\s/$.?#].[^\s]*$` | `String` |
| `length(min = 1, max = 100)` | `String::len`, in bytes | `String` |
| `range(min = 0, max = 150)` | the value cast to `i64` | any numeric |
| `regex = "^[a-z]+$"` | your pattern | anything `Regex` can match |
| `custom = "my_check"` | calls `self.my_check(db).await` | any |
| `unique(table = "...", column = "...")` | a `SELECT COUNT(*)` against the database | any |

```rust
extern crate toxi_db as toxi;
use toxi_db::{FromRow, Model};

#[derive(Model, FromRow)]
#[model(table = "users")]
struct User {
    id: i64,
    #[validate(email)]
    email: String,
    #[validate(length(min = 1, max = 100))]
    name: String,
    #[validate(range(min = 0, max = 150))]
    age: i64,
    #[validate(regex = "^[a-z0-9_]+$")]
    handle: String,
}
```

Good to know:

- `email`, `url` and `length` are refused on a non-`String` field at
  compile time: `error: #[validate(email)] can only be used on String
  fields`. `range` and `regex` on the wrong type fail with an ordinary
  type error in the generated code.
- `length` counts bytes, not characters.
- `regex` compiles the pattern on first use, and an invalid pattern panics
  there rather than failing to compile.
- `custom = "my_check"` expects an inherent async method on the model
  taking `&impl Database` and returning `Result<(), String>`.
- `unique` runs `SELECT COUNT(*) FROM <table> WHERE <column> = ? AND id !=
  ?`, so it needs an `id` field and costs one query per field. Keep the
  table and column names as literals in your source. It does not replace a
  unique index in the database.
- An unknown `#[validate(...)]` key is ignored without a warning, so check
  the spelling against the table above.

### Relations, on the struct

```rust
extern crate toxi_db as toxi;

mod author {
    use crate::book::Book;
    use toxi_db::{FromRow, Model};

    #[derive(Model, FromRow, Clone)]
    #[model(table_name = "authors")]
    #[has_many(model = "Book", foreign_key = "author_id", name = "books")]
    pub struct Author {
        pub id: i64,
    }
}

mod book {
    use crate::author::Author;
    use toxi_db::{FromRow, Model};

    #[derive(Model, FromRow, Clone)]
    #[model(table_name = "books")]
    #[belongs_to(model = "Author", foreign_key = "author_id", name = "author")]
    pub struct Book {
        pub id: i64,
        pub author_id: i64,
    }
}

use author::Author;
use book::Book;

async fn walk(db: &toxi_db::DbPool, a: &Author, b: &Book) -> toxi_db::OrmResult<()> {
    let books = a.books(db).await?;
    let grouped = Author::eager_load_books(db, &[a.clone()]).await?;
    let writer = b.author(db).await?;
    let writers = Book::eager_load_author(db, &[b.clone()]).await?;
    let _ = (books, grouped, writer, writers);
    Ok(())
}

fn main() {}
```

`has_many`, `has_one` and `belongs_to` each take all three of `model`,
`foreign_key` and `name`, and generate two methods named from `name`:

| Attribute | `name` | `eager_load_<name>` |
|---|---|---|
| `has_many` | `&self -> OrmResult<Vec<M>>` | `&[Self] -> OrmResult<HashMap<i64, Vec<M>>>` |
| `has_one` | `&self -> OrmResult<Option<M>>` | `&[Self] -> OrmResult<HashMap<i64, Option<M>>>` |
| `belongs_to` | `&self -> OrmResult<Option<M>>` | `&[Self] -> OrmResult<HashMap<i64, Option<M>>>` |

Both return `OrmResult`.

Missing or unknown keys:

```text
error: missing `name` in relation
error: unsupported relation property
```

What relations expect:

- `model` is the name of a type in scope at the struct's module, written as
  a string and turned into an identifier. It must be a `Model` too.
- Ids are `i64` throughout. A model keyed by `Uuid` or `String` cannot use
  relation attributes.
- For `belongs_to`, `foreign_key` names a field on this struct, and it is
  read as `self.<foreign_key>`. For `has_many` and `has_one` it names a
  column on the other table and is only ever a string.
- The eager halves take `&[Self]`, so the parents must already be loaded,
  and `Self` needs `Clone` if you are building that slice from owned values.
- Every parent passed to `eager_load_<name>` has an entry in the map,
  holding `None` (or an empty `Vec`) when it has no related row.

## Where a model may live

The derive emits a `columns` module and, for relations, an `impl` block, so
the struct has to be at module scope. A struct declared inside a function
body is not supported.

## What it does not do

- No `FromRow` from `Model` itself. Derive `toxi_db::FromRow` (or
  `sqlx::FromRow`) beside it.
- No `CREATE TABLE`. Migrations are SQL files you write;
  `toxi make-migrations` can draft one from `schema()`.
- No key read-back after an INSERT.
- No change tracking. `update` writes every column.
- No custom lifecycle hooks. The derive writes the whole `Model` impl, so
  the hooks keep their default bodies. Do extra work around the call
  instead.
