# toxi-macros

`#[derive(Model)]` for toxi-db: turn a struct into a database model with
create, update, delete, validation and relations, without writing the SQL.

## Install

You normally use the derive through toxi-db, which re-exports it:

```toml
[dependencies]
toxi-db = "4"
sqlx = { version = "0.8", default-features = false, features = ["derive"] }
```

Through the facade, enable the `database` feature of `toxi` instead. This
crate has no feature flags.

## Quick start

```rust
extern crate toxi_db as toxi;

use sqlx::FromRow;
use toxi_db::{DbPool, Model, OrmResult};

#[derive(Model, FromRow)]
#[model(table = "users")]
struct User {
    id: i64,
    name: String,
    #[validate(email)]
    email: String,
    created_at: i64,
    updated_at: i64,
}

async fn signup(db: &DbPool) -> OrmResult<()> {
    let mut user = User {
        id: 0,
        name: "Ada".into(),
        email: "ada@example.com".into(),
        created_at: 0,
        updated_at: 0,
    };
    user.save(db).await?;

    let found = User::find(db, 1_i64).await?;
    let _ = found;
    Ok(())
}
# fn main() {}
```

Three things need to be in place:

- **The name `toxi`.** The generated code refers to `::toxi::db`. Through
  the facade this works already. With toxi-db on its own, add
  `extern crate toxi_db as toxi;` once at the crate root.
- **`sqlx` as a direct dependency**, and `FromRow` derived next to `Model`.
- **One model per module.** The derive adds a `columns` module beside the
  struct, so two models in one module clash. Put each in its own file or
  `mod` block, at module scope (not inside a function).

## Common tasks

### Name the table

```rust
# extern crate toxi_db as toxi;
# use sqlx::FromRow;
# use toxi_db::Model;
#[derive(Model, FromRow)]
#[model(table = "people")]
struct Person {
    id: i64,
    name: String,
}
# fn main() {}
```

`table_name = "..."` works too. Without either, the name is the struct name
lowercased plus `s` (`User` becomes `users`), so name it explicitly for
anything irregular.

### Query by column

Each field gets a constant in the generated `columns` module:

```rust
# extern crate toxi_db as toxi;
use sqlx::FromRow;
use toxi_db::{DbPool, Model};

#[derive(Model, FromRow)]
#[model(table = "users")]
struct User {
    id: i64,
    email: String,
}

async fn by_email(db: &DbPool) -> toxi_db::OrmResult<Vec<User>> {
    User::query().filter_eq(columns::EMAIL, "ada@example.com").fetch_all(db).await
}
# fn main() {}
```

Write `columns::EMAIL`, not `User::columns::EMAIL`.

### Validate fields

```rust
# extern crate toxi_db as toxi;
# use sqlx::FromRow;
# use toxi_db::Model;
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
# fn main() {}
```

`save` runs the checks before writing. Also available: `url`,
`custom = "method"` and `unique(table = "...", column = "...")`.

### Timestamps and soft deletes

Fields named `created_at` and `updated_at` (`i64` or `DateTime`) are set
for you. A `deleted_at: Option<i64>` or `Option<DateTime>` field turns on
soft deletes: `delete` sets it, `force_delete` removes the row and
`restore` clears it.

### Composite primary keys

```rust
# extern crate toxi_db as toxi;
# use sqlx::FromRow;
# use toxi_db::Model;
#[derive(Model, FromRow)]
#[model(table_name = "memberships", primary_key = "user_id", "team_id")]
struct Membership {
    user_id: i64,
    team_id: i64,
    role: String,
}
# fn main() {}
```

Without `primary_key`, the model needs an `id` field of type `i64`, `Uuid`
or `String`.

### Relations

```rust
extern crate toxi_db as toxi;

mod author {
    use crate::book::Book;
    use sqlx::FromRow;
    use toxi_db::Model;

    #[derive(Model, FromRow, Clone)]
    #[model(table_name = "authors")]
    #[has_many(model = "Book", foreign_key = "author_id", name = "books")]
    pub struct Author {
        pub id: i64,
    }
}

mod book {
    use crate::author::Author;
    use sqlx::FromRow;
    use toxi_db::Model;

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
    let by_author = Author::eager_load_books(db, &[a.clone()]).await?;
    let writer = b.author(db).await?;
    let _ = (books, by_author, writer);
    Ok(())
}

fn main() {}
```

`has_many`, `has_one` and `belongs_to` each generate a lazy method named
after `name` and an `eager_load_<name>` that loads many parents in one
query. Relations need an `i64` `id` field.

## `#[api]` for OpenAPI

The other macro here describes a handler for the OpenAPI document
toxi-openapi writes. Use it as `toxi::openapi::api` (facade, `openapi`
feature) or `toxi_openapi::api`; the docs and options are in the
[toxi-openapi README](https://github.com/toxi-rs/toxi-openapi#api).

```rust,ignore
/// Fetch a user
#[api(tag = "users", response(404, "no such user"))]
async fn show(Path(id): Path<u64>) -> Result<Json<User>> { /* ... */ }
```

It is compiled and tested in toxi-openapi, which this crate cannot depend
on.

## Docs

- [Reference](https://github.com/toxi-rs/toxi-macros/blob/main/docs/reference.md): every attribute, the generated items and
  SQL, and the compile errors you may see

[Docs](https://rust-toxi.dev/docs/toxi-macros) ·
[Repo](https://github.com/toxi-rs/toxi-macros) ·
[Changelog](https://github.com/toxi-rs/toxi-macros/blob/main/CHANGELOG.md)
