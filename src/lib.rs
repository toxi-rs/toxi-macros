//! # Toxi Macros
//!
//! `#[derive(Model)]` for toxi-db: turn a struct into a database model with
//! create, update, delete, validation and relations. Use it through
//! toxi-db, which re-exports the derive, or through the `toxi` facade.
//!
//! ```rust
//! extern crate toxi_db as toxi;
//!
//! use toxi_db::{FromRow, Model};
//!
//! #[derive(Model, FromRow)]
//! #[model(table = "users")]
//! struct User {
//!     id: i64,
//!     name: String,
//!     #[validate(email)]
//!     email: String,
//! }
//! # fn main() {}
//! ```
//!
//! The generated code refers to `::toxi::db`, so add
//! `extern crate toxi_db as toxi;` at the crate root when you use toxi-db
//! without the facade. Derive `FromRow` alongside: `toxi_db::FromRow` works
//! without sqlx in your `Cargo.toml`, and `sqlx::FromRow` works too if you
//! depend on sqlx yourself. Each model needs its own module because the
//! derive adds a `columns` module beside it.
//!
//! On the struct: `#[model(table = "...")]` (or `table_name`),
//! `#[model(primary_key = "...")]` for a custom or composite key, and
//! `#[has_many(...)]`, `#[has_one(...)]`, `#[belongs_to(...)]` for
//! relations, each taking `model`, `foreign_key` and `name`.
//!
//! On a field: `#[validate(email)]`, `url`, `length(min, max)`,
//! `range(min, max)`, `regex = "..."`, `custom = "method"` and
//! `unique(table, column)`. Fields named `created_at` and `updated_at`
//! are filled in on write, and `deleted_at` turns on soft deletes.
//!
//! The full reference is in `docs/reference.md` in the repository.

use proc_macro::TokenStream;
use syn::{parse_macro_input, DeriveInput};

mod api;
mod attrs;
mod from_row;
mod model;
mod relations;
mod types;
mod validate;

use model::derive_model_impl;

/// Write the `toxi_db::Model` impl for a struct.
///
/// Requires named fields, an `id` field of type `i64`, `Uuid` or `String`
/// (or `#[model(primary_key = ...)]`), a resolvable `toxi` crate name, and
/// a `FromRow` impl alongside. See the crate docs for the attributes.
#[proc_macro_derive(Model, attributes(validate, model, has_many, has_one, belongs_to))]
pub fn derive_model(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    match derive_model_impl(&input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Write a `sqlx::FromRow` impl that reaches sqlx through `toxi::db`, so
/// your crate does not need sqlx as a dependency.
///
/// Use it next to `Model` as `toxi_db::FromRow` (or `toxi::db::FromRow`).
/// Columns are read by field name. Field options: `#[sqlx(rename = "col")]`,
/// `#[sqlx(default)]` for a column that may be missing from the row, and
/// `#[sqlx(skip)]` to fill the field with `Default`. For anything else,
/// derive `sqlx::FromRow` instead.
#[proc_macro_derive(FromRow, attributes(sqlx))]
pub fn derive_from_row(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    match from_row::derive_from_row_impl(&input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Describe a handler for the OpenAPI document `toxi-openapi` writes.
///
/// The doc comment becomes the summary (first paragraph) and description
/// (the rest). Parameter, body and response types come from the
/// signature. Options, all optional:
///
/// - `tag = "users"`, or `tags("a", "b")`
/// - `operation_id = "getUser"`, default the function name
/// - `summary = "..."`, `description = "..."`, over the doc comment
/// - `response(404)`, `response(404, "no such user")`,
///   `response(409, "taken", body = Conflict)`, repeatable
/// - `security = "bearer"`, or `security("bearer", "api_key")`
/// - `public`: no security, whatever the document requires
/// - `deprecated`, `hidden`
/// - `strict`: fail to compile if a type has no schema
/// - `crate = path`: where toxi-openapi is, default `::toxi::openapi`
///
/// Use it as `toxi::openapi::api`, or `toxi_openapi::api` without the
/// facade. The function itself is not changed.
#[proc_macro_attribute]
pub fn api(attr: TokenStream, item: TokenStream) -> TokenStream {
    api::expand(attr.into(), item.into(), quote::quote!(::toxi::openapi)).into()
}

/// [`api`] for code that depends on `toxi-openapi` directly.
#[doc(hidden)]
#[proc_macro_attribute]
pub fn api_direct(attr: TokenStream, item: TokenStream) -> TokenStream {
    api::expand(attr.into(), item.into(), quote::quote!(::toxi_openapi)).into()
}

// The README and docs pages are compiled as doctests.
#[cfg(doctest)]
mod prose {
    #[doc = include_str!("../README.md")]
    pub struct Readme;

    #[doc = include_str!("../docs/reference.md")]
    pub struct Reference;
}
