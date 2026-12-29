//! # Toxi Macros
//!
//! `#[derive(Model)]` for toxi-db: turn a struct into a database model with
//! create, update, delete, validation and relations. Use it through
//! toxi-db, which re-exports the derive, or through the `toxi` facade.
//!
//! ```rust
//! extern crate toxi_db as toxi;
//!
//! use sqlx::FromRow;
//! use toxi_db::Model;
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
//! without the facade. `sqlx` must be a direct dependency with `FromRow`
//! derived alongside, and each model needs its own module because the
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

mod attrs;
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

// The README and docs pages are compiled as doctests.
#[cfg(doctest)]
mod prose {
    #[doc = include_str!("../README.md")]
    pub struct Readme;

    #[doc = include_str!("../docs/reference.md")]
    pub struct Reference;
}
