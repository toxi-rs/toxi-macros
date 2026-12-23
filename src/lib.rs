//! # Toxi Macros
//!
//! One derive, `#[derive(Model)]`, which writes the `toxi_db::Model` impl
//! for a struct. You do not normally depend on this crate directly: toxi-db
//! re-exports the derive, and the code it emits only compiles against
//! toxi-db anyway.
//!
//! ```ignore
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
//! ```
//!
//! Three things have to be in scope, and each has a compile error that
//! does not immediately say so:
//!
//! - The name `toxi`. Everything emitted is an absolute `::toxi::db::`
//!   path, so `extern crate toxi_db as toxi;` at the crate root when
//!   toxi-db is used without the facade. Otherwise:
//!   `cannot find 'toxi' in the list of imported crates`.
//! - `sqlx`, as a direct dependency. `FromRow` is its derive and
//!   `Model` requires it. Otherwise:
//!   `the trait bound 'for<'r> User: FromRow<'r, AnyRow>' is not satisfied`.
//! - One model per module. A `columns` module is emitted beside each
//!   struct. Otherwise: `the name 'columns' is defined multiple times`.
//!
//! ## What is generated
//!
//! `impl Model for User`, with `table_name`, `schema`, `fields`,
//! `has_soft_delete`, `create`, `update`, `delete`, `force_delete`,
//! `restore`, `validate` and `is_persisted`. A `pub mod columns` of
//! `&'static str` constants, one per field, upper-cased. An `impl User`
//! block holding the relation accessors, when there are any.
//!
//! The statements use `?` placeholders and go out through
//! `toxi_db::query` and `Database::execute_sql`, so they are translated
//! for whichever backend the pool is connected to.
//!
//! ## Attributes
//!
//! On the struct: `#[model(table = "...")]` or
//! `#[model(table_name = "...")]` for the table,
//! `#[model(primary_key = "...")]` for the key field, repeated or with
//! bare names after it for a composite key, and
//! `#[has_many(...)]`, `#[has_one(...)]`, `#[belongs_to(...)]` for
//! relations, each taking `model`, `foreign_key` and `name`.
//!
//! On a field: `#[validate(email)]`, `url`, `length(min, max)`,
//! `range(min, max)`, `regex = "..."`, `custom = "method"` and
//! `unique(table, column)`.
//!
//! The field names `created_at`, `updated_at` and `deleted_at` are
//! recognised by name: the first two are filled in on write, and the third
//! turns on soft deletes.
//!
//! The README has the full table of what each attribute generates, what
//! the generated code assumes, and the compile errors with what they mean.

use proc_macro::TokenStream;
use quote::quote;
use syn::{
    parse_macro_input, spanned::Spanned, Data, DeriveInput, Fields, LitStr, Type,
};

/// Write the `toxi_db::Model` impl for a struct.
///
/// Requires named fields, an `id` field of type `i64`, `Uuid` or `String`,
/// a resolvable `toxi` crate name, and a `FromRow` impl alongside.
///
/// See the crate-level documentation and the README for the attributes,
/// what is generated, and the compile errors.
#[proc_macro_derive(Model, attributes(validate, model, has_many, has_one, belongs_to))]
pub fn derive_model(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    match derive_model_impl(&input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

fn derive_model_impl(input: &DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    let name = &input.ident;

    let _default_table_name = format!("{}s", name.to_string().to_lowercase());
    let (table_name, primary_keys) = parse_model_attributes(input)?;

    let named_fields = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => fields.named.iter().collect::<Vec<_>>(),
            Fields::Unnamed(_) => {
                return Err(syn::Error::new(
                    data.fields.span(),
                    "Model derive requires a struct with named fields",
                ));
            }
            Fields::Unit => {
                return Err(syn::Error::new(
                    data.fields.span(),
                    "Model derive requires a struct with named fields",
                ));
            }
        },
        _ => {
            return Err(syn::Error::new(
                input.span(),
                "Model derive can only be used on structs",
            ));
        }
    };

    let field_names: Vec<_> = named_fields
        .iter()
        .filter_map(|f| f.ident.as_ref())
        .collect();
    let field_names_str: Vec<_> = field_names.iter().map(|f| f.to_string()).collect();

    let find_field = |name: &str| {
        named_fields
            .iter()
            .find(|field| field.ident.as_ref().map(|id| id == name).unwrap_or(false))
    };

    // Check for primary key: either `id` field or #[model(primary_key = "...")]
    let has_id_field = field_names_str.iter().any(|f| f == "id");
    let is_composite_pk = !primary_keys.is_empty();

    if !has_id_field && !is_composite_pk {
        return Err(syn::Error::new(
            input.span(),
            "Model derive requires an `id` field or #[model(primary_key = \"field1\", \"field2\")] for composite keys",
        ));
    }

    // Determine primary key fields for queries
    let pk_fields = if is_composite_pk {
        primary_keys
    } else if has_id_field {
        vec!["id".to_string()]
    } else {
        vec![]
    };

    // For composite PK, validate that all pk fields exist
    if is_composite_pk {
        for pk in &pk_fields {
            if !field_names_str.iter().any(|f| f == pk) {
                return Err(syn::Error::new(
                    input.span(),
                    format!("Primary key field `{}` not found in struct", pk),
                ));
            }
        }
    }

    // Relations join on `self.id` and key their eager-load maps by i64, so
    // they have nothing to work with on a struct without one.
    if !has_id_field {
        if let Some(attr) = input.attrs.iter().find(|a| {
            a.path().is_ident("has_many") || a.path().is_ident("has_one") || a.path().is_ident("belongs_to")
        }) {
            return Err(syn::Error::new(
                attr.span(),
                "relations need an `id` field: they join on it and key the eager-load map by it",
            ));
        }
    }

    if !is_composite_pk {
        if let Some(id_field) = find_field("id") {
            if !is_i64_type(&id_field.ty)
                && !is_type(&id_field.ty, "Uuid")
                && !is_string_type(&id_field.ty)
            {
                return Err(syn::Error::new(
                    id_field.ty.span(),
                    "Model derive requires `id` to be of type i64, Uuid, or String",
                ));
            }
        }
    }

    let has_created_at = field_names_str.iter().any(|f| f == "created_at");
    let has_updated_at = field_names_str.iter().any(|f| f == "updated_at");
    let has_deleted_at = field_names_str.iter().any(|f| f == "deleted_at");

    if has_created_at {
        let field = find_field("created_at")
            .ok_or_else(|| syn::Error::new(input.span(), "missing `created_at` field"))?;
        if !is_i64_type(&field.ty) && !is_datetime_type(&field.ty) {
            return Err(syn::Error::new(
                field.ty.span(),
                "`created_at` must be i64 or DateTime for automatic timestamp support",
            ));
        }
    }

    if has_updated_at {
        let field = find_field("updated_at")
            .ok_or_else(|| syn::Error::new(input.span(), "missing `updated_at` field"))?;
        if !is_i64_type(&field.ty) && !is_datetime_type(&field.ty) {
            return Err(syn::Error::new(
                field.ty.span(),
                "`updated_at` must be i64 or DateTime for automatic timestamp support",
            ));
        }
    }

    if has_deleted_at {
        let field = find_field("deleted_at")
            .ok_or_else(|| syn::Error::new(input.span(), "missing `deleted_at` field"))?;
        if !is_option_i64_type(&field.ty) && !is_option_datetime_type(&field.ty) {
            return Err(syn::Error::new(
                field.ty.span(),
                "`deleted_at` must be Option<i64> or Option<DateTime> for soft-delete support",
            ));
        }
    }

    let non_id_fields: Vec<_> = named_fields
        .iter()
        .filter(|f| {
            let field_name = f.ident.as_ref().map(|i| i.to_string()).unwrap_or_default();
            !matches!(
                field_name.as_str(),
                "id" | "created_at" | "updated_at" | "deleted_at"
            ) && !pk_fields.contains(&field_name)
        })
        .collect();

    let non_id_names: Vec<_> = non_id_fields
        .iter()
        .filter_map(|f| f.ident.as_ref())
        .collect();
    let non_id_names_str: Vec<_> = non_id_names.iter().map(|f| f.to_string()).collect();

    let mut create_cols_list = non_id_names_str.clone();
    if has_created_at {
        create_cols_list.push("created_at".to_string());
    }
    if has_updated_at {
        create_cols_list.push("updated_at".to_string());
    }

    let create_query = if create_cols_list.is_empty() {
        format!("INSERT INTO {} DEFAULT VALUES", table_name)
    } else {
        let create_cols = create_cols_list.join(", ");
        let create_placeholders: Vec<_> = (0..create_cols_list.len()).map(|_| "?").collect();
        let create_placeholders_str = create_placeholders.join(", ");
        format!(
            "INSERT INTO {} ({}) VALUES ({})",
            table_name, create_cols, create_placeholders_str
        )
    };

    let mut update_sets_list = Vec::new();
    for (i, field_name) in non_id_names_str.iter().enumerate() {
        let _ = i;
        update_sets_list.push(format!("{} = ?", field_name));
    }

    let mut param_count = non_id_names_str.len();
    if has_updated_at {
        param_count += 1;
        update_sets_list.push("updated_at = ?".to_string());
    }

    let update_sets_str = update_sets_list.join(", ");
    let _ = param_count;

    // Every write is keyed on the declared primary key, which is `id`
    // unless #[model(primary_key = ...)] said otherwise.
    let pk_idents: Vec<syn::Ident> = pk_fields
        .iter()
        .map(|pk| syn::Ident::new(pk, proc_macro2::Span::call_site()))
        .collect();
    let pk_where = pk_fields
        .iter()
        .map(|pk| format!("{} = ?", pk))
        .collect::<Vec<_>>()
        .join(" AND ");

    let update_where = format!("WHERE {}", pk_where);
    let update_query = format!("UPDATE {} SET {} {}", table_name, update_sets_str, update_where);

    let hard_delete_query = format!("DELETE FROM {} WHERE {}", table_name, pk_where);

    let delete_impl = if has_deleted_at {
        let soft_delete_query =
            format!("UPDATE {} SET deleted_at = ? WHERE {}", table_name, pk_where);
        let field = find_field("deleted_at").unwrap();
        let now_logic = if is_option_datetime_type(&field.ty) {
            quote! { ::toxi::db::chrono::Utc::now() }
        } else {
            quote! { ::toxi::db::chrono::Utc::now().timestamp() }
        };
        quote! {
            async fn delete(&self, db: &impl ::toxi::db::Database) -> ::toxi::db::Result<()> {
                // Lifecycle hooks: before_delete
                self.before_delete(db).await?;

                let now = #now_logic;
                let query = ::toxi::db::query(#soft_delete_query)
                    .bind(now);
                #(
                    let query = query.bind(&self.#pk_idents);
                )*
                db.execute_sql(query).await?;

                // Lifecycle hooks: after_delete
                self.after_delete(db).await?;
                Ok(())
            }
        }
    } else {
        quote! {
            async fn delete(&self, db: &impl ::toxi::db::Database) -> ::toxi::db::Result<()> {
                // Lifecycle hooks: before_delete
                self.before_delete(db).await?;

                let query = ::toxi::db::query(#hard_delete_query);
                #(
                    let query = query.bind(&self.#pk_idents);
                )*
                db.execute_sql(query).await?;

                // Lifecycle hooks: after_delete
                self.after_delete(db).await?;
                Ok(())
            }
        }
    };

    let restore_impl = if has_deleted_at {
        let restore_query =
            format!("UPDATE {} SET deleted_at = NULL WHERE {}", table_name, pk_where);
        quote! {
            async fn restore(&mut self, db: &impl ::toxi::db::Database) -> ::toxi::db::Result<()> {
                let query = ::toxi::db::query(#restore_query);
                #(
                    let query = query.bind(&self.#pk_idents);
                )*
                db.execute_sql(query).await?;
                self.deleted_at = None;
                Ok(())
            }
        }
    } else {
        quote! {}
    };

    let created_at_logic = if has_created_at {
        let field = find_field("created_at").unwrap();
        if is_datetime_type(&field.ty) {
            quote! {
                let now = ::toxi::db::chrono::Utc::now();
                self.created_at = now;
                let query = query.bind(now);
            }
        } else {
            quote! {
                let now = ::toxi::db::chrono::Utc::now().timestamp();
                self.created_at = now;
                let query = query.bind(now);
            }
        }
    } else {
        quote! {}
    };

    let updated_at_create_logic = if has_updated_at {
        let field = find_field("updated_at").unwrap();
        if is_datetime_type(&field.ty) {
            quote! {
                let now = ::toxi::db::chrono::Utc::now();
                self.updated_at = now;
                let query = query.bind(now);
            }
        } else {
            quote! {
                let now = ::toxi::db::chrono::Utc::now().timestamp();
                self.updated_at = now;
                let query = query.bind(now);
            }
        }
    } else {
        quote! {}
    };

    let updated_at_update_logic = if has_updated_at {
        let field = find_field("updated_at").unwrap();
        if is_datetime_type(&field.ty) {
            quote! {
                let now = ::toxi::db::chrono::Utc::now();
                self.updated_at = now;
                let query = query.bind(now);
            }
        } else {
            quote! {
                let now = ::toxi::db::chrono::Utc::now().timestamp();
                self.updated_at = now;
                let query = query.bind(now);
            }
        }
    } else {
        quote! {}
    };

    let mut validation_checks = Vec::new();
    for field in &named_fields {
        let field_name = field
            .ident
            .as_ref()
            .ok_or_else(|| syn::Error::new(field.span(), "Expected named field"))?;

        for attr in &field.attrs {
            if attr.path().is_ident("validate") {
                let res = attr.parse_nested_meta(|meta| {
                    if meta.path.is_ident("email") {
                        if !is_string_type(&field.ty) {
                            return Err(meta.error("#[validate(email)] can only be used on String fields"));
                        }
                        validation_checks.push(quote! {
                            {
                                static EMAIL_REGEX: ::toxi::db::once_cell::sync::Lazy<::toxi::db::regex::Regex> =
                                    ::toxi::db::once_cell::sync::Lazy::new(|| ::toxi::db::regex::Regex::new(r"^[^@\s]+@[^@\s]+\.[^@\s]+$").unwrap());
                                if !EMAIL_REGEX.is_match(&self.#field_name) {
                                    return Err(format!("Invalid email format for field {}", stringify!(#field_name)));
                                }
                            }
                        });
                        Ok(())
                    } else if meta.path.is_ident("url") {
                        if !is_string_type(&field.ty) {
                            return Err(meta.error("#[validate(url)] can only be used on String fields"));
                        }
                        validation_checks.push(quote! {
                            {
                                static URL_REGEX: ::toxi::db::once_cell::sync::Lazy<::toxi::db::regex::Regex> =
                                    ::toxi::db::once_cell::sync::Lazy::new(|| ::toxi::db::regex::Regex::new(r"^https?://[^\s/$.?#].[^\s]*$").unwrap());
                                if !URL_REGEX.is_match(&self.#field_name) {
                                    return Err(format!("Invalid URL format for field {}", stringify!(#field_name)));
                                }
                            }
                        });
                        Ok(())
                    } else if meta.path.is_ident("length") {
                        if !is_string_type(&field.ty) {
                            return Err(meta.error("#[validate(length)] can only be used on String fields"));
                        }
                        
                        let mut min = None;
                        let mut max = None;
                        
                        meta.parse_nested_meta(|inner| {
                            if inner.path.is_ident("min") {
                                let v: syn::LitInt = inner.value()?.parse()?;
                                min = Some(v.base10_parse::<usize>()?);
                                Ok(())
                            } else if inner.path.is_ident("max") {
                                let v: syn::LitInt = inner.value()?.parse()?;
                                max = Some(v.base10_parse::<usize>()?);
                                Ok(())
                            } else {
                                Err(inner.error("unsupported length property"))
                            }
                        })?;
                        
                        if let Some(min_val) = min {
                            validation_checks.push(quote! {
                                if self.#field_name.len() < #min_val {
                                    return Err(format!("Field {} must be at least {} characters long", stringify!(#field_name), #min_val));
                                }
                            });
                        }
                        if let Some(max_val) = max {
                            validation_checks.push(quote! {
                                if self.#field_name.len() > #max_val {
                                    return Err(format!("Field {} must be at most {} characters long", stringify!(#field_name), #max_val));
                                }
                            });
                        }
                        Ok(())
                    } else if meta.path.is_ident("range") {
                        let mut min = None;
                        let mut max = None;
                        
                        meta.parse_nested_meta(|inner| {
                            if inner.path.is_ident("min") {
                                let v: syn::LitInt = inner.value()?.parse()?;
                                min = Some(v.base10_parse::<i64>()?);
                                Ok(())
                            } else if inner.path.is_ident("max") {
                                let v: syn::LitInt = inner.value()?.parse()?;
                                max = Some(v.base10_parse::<i64>()?);
                                Ok(())
                            } else {
                                Err(inner.error("unsupported range property"))
                            }
                        })?;
                        
                        if let Some(min_val) = min {
                            validation_checks.push(quote! {
                                if (self.#field_name as i64) < #min_val {
                                    return Err(format!("Field {} must be >= {}", stringify!(#field_name), #min_val));
                                }
                            });
                        }
                        if let Some(max_val) = max {
                            validation_checks.push(quote! {
                                if (self.#field_name as i64) > #max_val {
                                    return Err(format!("Field {} must be <= {}", stringify!(#field_name), #max_val));
                                }
                            });
                        }
                        Ok(())
                    } else if meta.path.is_ident("regex") {
                        let value = meta.value()?;
                        let pattern: syn::LitStr = value.parse()?;
                        let pat_str = pattern.value();
                        
                        validation_checks.push(quote! {
                            {
                                static REGEX: ::toxi::db::once_cell::sync::Lazy<::toxi::db::regex::Regex> =
                                    ::toxi::db::once_cell::sync::Lazy::new(|| ::toxi::db::regex::Regex::new(#pat_str).unwrap());
                                if !REGEX.is_match(&self.#field_name) {
                                    return Err(format!("Field {} does not match required pattern", stringify!(#field_name)));
                                }
                            }
                        });
                        Ok(())
                    } else if meta.path.is_ident("custom") {
                        let value = meta.value()?;
                        let func_str: syn::LitStr = value.parse()?;
                        let func_ident = syn::Ident::new(&func_str.value(), func_str.span());
                        
                        validation_checks.push(quote! {
                            if let Err(e) = self.#func_ident(db).await {
                                return Err(e);
                            }
                        });
                        Ok(())
                    } else if meta.path.is_ident("unique") {
                        let mut table = None;
                        let mut column = None;
                        
                        meta.parse_nested_meta(|inner| {
                            if inner.path.is_ident("table") {
                                let v: syn::LitStr = inner.value()?.parse()?;
                                table = Some(v.value());
                                Ok(())
                            } else if inner.path.is_ident("column") {
                                let v: syn::LitStr = inner.value()?.parse()?;
                                column = Some(v.value());
                                Ok(())
                            } else {
                                Err(inner.error("unsupported unique property"))
                            }
                        })?;
                        
                        let t_name = table.unwrap_or_else(|| table_name.clone());
                        let c_name = column.unwrap_or_else(|| field_name.to_string());
                        
                        validation_checks.push(quote! {
                            {
                                let query = format!("SELECT COUNT(*) FROM {} WHERE {} = ? AND id != ?", #t_name, #c_name);
                                let row = db.fetch_one_sql(::toxi::db::query(query).bind(&self.#field_name).bind(self.id)).await
                                    .map_err(|e| format!("Database error during unique validation: {}", e))?;
                                    
                                if let Some(r) = row {
                                    use ::toxi::db::sqlx::Row;
                                    let count: i64 = r.try_get(0).unwrap_or(0);
                                    if count > 0 {
                                        return Err(format!("Field {} must be unique", stringify!(#field_name)));
                                    }
                                }
                            }
                        });
                        Ok(())
                    } else {
                        // ignore unknown validations instead of erroring, so we don't break backward compatibility
                        Ok(())
                    }
                });
                
                res?;
            }
        }
    }

    let column_schemas = named_fields.iter().map(|f| {
        let field_ident = f.ident.as_ref().unwrap();
        let field_name = field_ident.to_string();
        let (ty, nullable) = map_rust_type_to_column_type(&f.ty);
        let primary_key = pk_fields.contains(&field_name);
        
        quote! {
            ::toxi::db::ColumnSchema {
                name: #field_name.to_string(),
                ty: ::toxi::db::ColumnType::#ty,
                nullable: #nullable,
                primary_key: #primary_key,
                default: None,
            }
        }
    });

    // A bare `!= Default::default()` does not infer: serde_json is in every
    // toxi-db graph and supplies `impl PartialEq<Value> for i64`. Ask the
    // field's own type instead.
    let persisted_check = |pk: &str| -> syn::Result<proc_macro2::TokenStream> {
        let field = find_field(pk)
            .ok_or_else(|| syn::Error::new(input.span(), format!("Primary key field `{}` not found in struct", pk)))?;
        let ident = field.ident.as_ref().unwrap();
        let ty = &field.ty;
        Ok(if is_i64_type(ty) {
            quote! { self.#ident > 0 }
        } else if is_type(ty, "Uuid") {
            quote! { !self.#ident.is_nil() }
        } else if is_string_type(ty) {
            quote! { !self.#ident.is_empty() }
        } else {
            quote! { self.#ident != <#ty as ::core::default::Default>::default() }
        })
    };

    let is_persisted_logic = {
        let checks = pk_fields
            .iter()
            .map(|pk| persisted_check(pk))
            .collect::<syn::Result<Vec<_>>>()?;
        if checks.is_empty() {
            quote! { false }
        } else {
            quote! { #(#checks)&&* }
        }
    };

    let expanded = quote! {
        #[::toxi::db::async_trait]
        impl ::toxi::db::Model for #name {
            fn table_name() -> &'static str {
                #table_name
            }

            fn schema() -> ::toxi::db::TableSchema {
                ::toxi::db::TableSchema {
                    name: #table_name.to_string(),
                    columns: vec![
                        #(#column_schemas),*
                    ],
                }
            }

            fn fields() -> &'static [&'static str] {
                &[#(#field_names_str),*]
            }

            fn has_soft_delete() -> bool {
                #has_deleted_at
            }

            async fn create(&mut self, db: &impl ::toxi::db::Database) -> ::toxi::db::Result<()> {
                // Lifecycle hooks: before_save, before_create
                self.before_save(db).await?;
                self.before_create(db).await?;

                let query = ::toxi::db::query(#create_query);
                #(
                    let query = query.bind(&self.#non_id_names);
                )*
                #created_at_logic
                #updated_at_create_logic

                db.execute_sql(query).await?;

                // Lifecycle hooks: after_create, after_save
                self.after_create(db).await?;
                self.after_save(db).await?;
                Ok(())
            }

            async fn update(&mut self, db: &impl ::toxi::db::Database) -> ::toxi::db::Result<()> {
                // Lifecycle hooks: before_save, before_update
                self.before_save(db).await?;
                self.before_update(db).await?;

                let query = ::toxi::db::query(#update_query);
                #(
                    let query = query.bind(&self.#non_id_names);
                )*
                #updated_at_update_logic

                #(
                    let query = query.bind(&self.#pk_idents);
                )*
                db.execute_sql(query).await?;

                // Lifecycle hooks: after_update, after_save
                self.after_update(db).await?;
                self.after_save(db).await?;
                Ok(())
            }

            #delete_impl

            async fn force_delete(&self, db: &impl ::toxi::db::Database) -> ::toxi::db::Result<()> {
                let query = ::toxi::db::query(#hard_delete_query);
                #(
                    let query = query.bind(&self.#pk_idents);
                )*
                db.execute_sql(query).await?;
                Ok(())
            }

            #restore_impl

            async fn validate(&self, db: &impl ::toxi::db::Database) -> std::result::Result<(), String> {
                let _ = db; // silence unused warning if there are no db validations
                #(#validation_checks)*
                Ok(())
            }

            fn is_persisted(&self) -> bool {
                #is_persisted_logic
            }
        }
    };

    let mut relation_methods = Vec::new();
    
    for attr in &input.attrs {
        if attr.path().is_ident("has_many") || attr.path().is_ident("has_one") || attr.path().is_ident("belongs_to") {
            let mut model_name = None;
            let mut foreign_key = None;
            let mut name = None;
            
            let is_has_many = attr.path().is_ident("has_many");
            let is_has_one = attr.path().is_ident("has_one");
            let is_belongs_to = attr.path().is_ident("belongs_to");
            
            let res = attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("model") {
                    let v: syn::LitStr = meta.value()?.parse()?;
                    model_name = Some(v.value());
                    Ok(())
                } else if meta.path.is_ident("foreign_key") {
                    let v: syn::LitStr = meta.value()?.parse()?;
                    foreign_key = Some(v.value());
                    Ok(())
                } else if meta.path.is_ident("name") {
                    let v: syn::LitStr = meta.value()?.parse()?;
                    name = Some(v.value());
                    Ok(())
                } else {
                    Err(meta.error("unsupported relation property"))
                }
            });
            
            res?;
            
            let m_name = model_name.ok_or_else(|| syn::Error::new(attr.span(), "missing `model` in relation"))?;
            let fk_name = foreign_key.ok_or_else(|| syn::Error::new(attr.span(), "missing `foreign_key` in relation"))?;
            let rel_name = name.ok_or_else(|| syn::Error::new(attr.span(), "missing `name` in relation"))?;
            
            let model_ident = syn::Ident::new(&m_name, proc_macro2::Span::call_site());
            let rel_ident = syn::Ident::new(&rel_name, proc_macro2::Span::call_site());
            
            // Every relation method answers with OrmResult. The query
            // builder behind the lazy ones does, and a user loading a
            // relation lazily here and eagerly there should not be handed
            // two error types to reconcile. OrmError carries sqlx::Error.
            if is_has_many {
                let eager_ident = syn::Ident::new(&format!("eager_load_{}", rel_name), proc_macro2::Span::call_site());
                relation_methods.push(quote! {
                    /// Lazy-load: fetches related rows one-by-one (N+1).
                    pub async fn #rel_ident(&self, db: &impl ::toxi::db::Database) -> ::toxi::db::OrmResult<Vec<#model_ident>> {
                        #model_ident::query().filter_eq(#fk_name, self.id).fetch_all(db).await
                    }

                    /// Eager-load: fetches related rows for many parents in a single IN query.
                    /// Returns a HashMap keyed by parent id.
                    pub async fn #eager_ident(
                        db: &impl ::toxi::db::Database,
                        parents: &[Self],
                    ) -> ::toxi::db::OrmResult<std::collections::HashMap<i64, Vec<#model_ident>>> {
                        let ids: Vec<i64> = parents.iter().map(|p| p.id).collect();
                        Ok(::toxi::db::HasMany::<Self, #model_ident>::eager_load(db, &ids, #fk_name).await?)
                    }
                });
            } else if is_has_one {
                let eager_ident = syn::Ident::new(&format!("eager_load_{}", rel_name), proc_macro2::Span::call_site());
                relation_methods.push(quote! {
                    /// Lazy-load: fetches related row one-by-one (N+1).
                    pub async fn #rel_ident(&self, db: &impl ::toxi::db::Database) -> ::toxi::db::OrmResult<Option<#model_ident>> {
                        #model_ident::query().filter_eq(#fk_name, self.id).fetch_one(db).await
                    }

                    /// Eager-load: fetches related rows for many parents in a single IN query.
                    /// Returns a HashMap keyed by parent id.
                    pub async fn #eager_ident(
                        db: &impl ::toxi::db::Database,
                        parents: &[Self],
                    ) -> ::toxi::db::OrmResult<std::collections::HashMap<i64, Option<#model_ident>>> {
                        let ids: Vec<i64> = parents.iter().map(|p| p.id).collect();
                        Ok(::toxi::db::HasOne::<Self, #model_ident>::eager_load(db, &ids, #fk_name).await?)
                    }
                });
            } else if is_belongs_to {
                let fk_ident = syn::Ident::new(&fk_name, proc_macro2::Span::call_site());
                let eager_ident = syn::Ident::new(&format!("eager_load_{}", rel_name), proc_macro2::Span::call_site());
                relation_methods.push(quote! {
                    /// Lazy-load: fetches parent one-by-one (N+1).
                    pub async fn #rel_ident(&self, db: &impl ::toxi::db::Database) -> ::toxi::db::OrmResult<Option<#model_ident>> {
                        Ok(#model_ident::find(db, self.#fk_ident).await?)
                    }

                    /// Eager-load: fetches parents for many children in a single IN query.
                    /// Returns a HashMap keyed by the foreign key value (parent id).
                    pub async fn #eager_ident(
                        db: &impl ::toxi::db::Database,
                        children: &[Self],
                    ) -> ::toxi::db::OrmResult<std::collections::HashMap<i64, Option<#model_ident>>> {
                        let ids: Vec<i64> = children.iter().map(|c| c.#fk_ident).collect();
                        Ok(::toxi::db::BelongsTo::<Self, #model_ident>::eager_load(db, &ids).await?)
                    }
                });
            }
        }
    }

    // Generate column constants module
    let columns_mod_name = syn::Ident::new("columns", proc_macro2::Span::call_site());
    let column_consts: Vec<_> = field_names_str
        .iter()
        .map(|f| syn::Ident::new(&f.to_ascii_uppercase(), proc_macro2::Span::call_site()))
        .collect();
    let column_names: Vec<_> = field_names_str.clone();

    let final_expanded = quote! {
        #expanded

        /// Typed column references for type-safe query building.
        /// Use these instead of string literals for IDE autocomplete and compile-time checking.
        ///
        /// Example:
        /// ```ignore
        /// User::query()
        ///     .filter_eq(User::columns::EMAIL, "test@example.com")
        ///     .fetch_all(&db)
        ///     .await?;
        /// ```
        pub mod #columns_mod_name {
            #(
                pub const #column_consts: &'static str = #column_names;
            )*
        }

        impl #name {
            #(#relation_methods)*
        }
    };

    Ok(final_expanded)
}

fn parse_model_attributes(input: &DeriveInput) -> syn::Result<(String, Vec<String>)> {
    let mut table_name = None;
    let mut table_alias = None;
    let mut primary_keys = Vec::new();

    for attr in &input.attrs {
        if !attr.path().is_ident("model") {
            continue;
        }
        // A bare `#[model]` carries nothing to read.
        if matches!(attr.meta, syn::Meta::Path(_)) {
            continue;
        }

        // Hand-rolled rather than `parse_nested_meta`, which refuses a bare
        // literal and so cannot see the second half of
        // `primary_key = "a", "b"`.
        let parse = |stream: syn::parse::ParseStream| -> syn::Result<()> {
            let mut after_primary_key = false;

            while !stream.is_empty() {
                if stream.peek(LitStr) {
                    let lit: LitStr = stream.parse()?;
                    if !after_primary_key {
                        return Err(syn::Error::new(
                            lit.span(),
                            "a bare string in #[model(...)] only follows `primary_key = \"...\"`",
                        ));
                    }
                    primary_keys.push(lit.value());
                } else {
                    let key: syn::Ident = stream.parse()?;
                    after_primary_key = false;

                    if key == "table_name" {
                        if table_name.is_some() {
                            return Err(syn::Error::new(key.span(), "duplicate `table_name` in #[model(...)]"));
                        }
                        stream.parse::<syn::Token![=]>()?;
                        table_name = Some(stream.parse::<LitStr>()?.value());
                    } else if key == "table" {
                        if table_alias.is_some() {
                            return Err(syn::Error::new(key.span(), "duplicate `table` in #[model(...)]"));
                        }
                        stream.parse::<syn::Token![=]>()?;
                        table_alias = Some(stream.parse::<LitStr>()?.value());
                    } else if key == "primary_key" {
                        stream.parse::<syn::Token![=]>()?;
                        primary_keys.push(stream.parse::<LitStr>()?.value());
                        after_primary_key = true;
                    } else {
                        return Err(syn::Error::new(
                            key.span(),
                            "unsupported model attribute; expected `table_name = \"...\"`, `table = \"...\"`, or `primary_key = \"...\"`",
                        ));
                    }
                }

                if stream.is_empty() {
                    break;
                }
                stream.parse::<syn::Token![,]>()?;
            }

            Ok(())
        };

        attr.parse_args_with(parse)?;
    }

    if table_name.is_some() && table_alias.is_some() {
        return Err(syn::Error::new(
            input.span(),
            "use either `table_name` or `table` in #[model(...)], not both",
        ));
    }

    let final_table_name = table_name.or(table_alias).unwrap_or_else(|| {
        let name = &input.ident;
        format!("{}s", name.to_string().to_lowercase())
    });

    Ok((final_table_name, primary_keys))
}

#[allow(dead_code)]
fn parse_table_name(input: &DeriveInput) -> syn::Result<Option<String>> {
    let mut table_name = None;
    let mut table_alias = None;

    for attr in &input.attrs {
        if !attr.path().is_ident("model") {
            continue;
        }

        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("table_name") {
                if table_name.is_some() {
                    return Err(meta.error("duplicate `table_name` in #[model(...)]"));
                }
                let lit: LitStr = meta.value()?.parse()?;
                table_name = Some(lit.value());
                return Ok(());
            }

            if meta.path.is_ident("table") {
                if table_alias.is_some() {
                    return Err(meta.error("duplicate `table` in #[model(...)]"));
                }
                let lit: LitStr = meta.value()?.parse()?;
                table_alias = Some(lit.value());
                return Ok(());
            }

            Err(meta.error(
                "unsupported model attribute; expected `table_name = \"...\"` or `table = \"...\"`",
            ))
        })?;
    }

    if table_name.is_some() && table_alias.is_some() {
        return Err(syn::Error::new(
            input.span(),
            "use either `table_name` or `table` in #[model(...)], not both",
        ));
    }

    if table_name.is_none() {
        table_name = table_alias;
    }

    Ok(table_name)
}

fn is_string_type(ty: &Type) -> bool {
    match ty {
        Type::Path(tp) => tp
            .path
            .segments
            .last()
            .map(|s| s.ident == "String")
            .unwrap_or(false),
        _ => false,
    }
}

fn is_datetime_type(ty: &Type) -> bool {
    match ty {
        Type::Path(tp) => tp
            .path
            .segments
            .last()
            .map(|s| s.ident == "DateTime")
            .unwrap_or(false),
        _ => false,
    }
}

fn is_i64_type(ty: &Type) -> bool {
    match ty {
        Type::Path(tp) => tp
            .path
            .segments
            .last()
            .map(|s| s.ident == "i64")
            .unwrap_or(false),
        _ => false,
    }
}

fn is_option_datetime_type(ty: &Type) -> bool {
    let Type::Path(tp) = ty else {
        return false;
    };

    let Some(last) = tp.path.segments.last() else {
        return false;
    };

    if last.ident != "Option" {
        return false;
    }

    let syn::PathArguments::AngleBracketed(args) = &last.arguments else {
        return false;
    };

    if args.args.len() != 1 {
        return false;
    }

    let Some(syn::GenericArgument::Type(inner)) = args.args.first() else {
        return false;
    };

    is_datetime_type(inner)
}

fn is_option_i64_type(ty: &Type) -> bool {
    let Type::Path(tp) = ty else {
        return false;
    };

    let Some(last) = tp.path.segments.last() else {
        return false;
    };

    if last.ident != "Option" {
        return false;
    }

    let syn::PathArguments::AngleBracketed(args) = &last.arguments else {
        return false;
    };

    if args.args.len() != 1 {
        return false;
    }

    let Some(syn::GenericArgument::Type(inner)) = args.args.first() else {
        return false;
    };

    is_i64_type(inner)
}

fn map_rust_type_to_column_type(ty: &Type) -> (proc_macro2::TokenStream, bool) {
    if let Some(inner) = get_option_inner(ty) {
        let (tokens, _) = map_rust_type_to_column_type(inner);
        return (tokens, true);
    }

    if is_i64_type(ty) {
        (quote!(BigInt), false)
    } else if is_type(ty, "i32") {
        (quote!(Int), false)
    } else if is_string_type(ty) {
        (quote!(Text), false)
    } else if is_type(ty, "bool") {
        (quote!(Boolean), false)
    } else if is_type(ty, "f64") {
        (quote!(Float), false)
    } else if is_type(ty, "DateTime") {
        (quote!(DateTime), false)
    } else if is_type(ty, "Value") {
        (quote!(Json), false)
    } else if is_type(ty, "Uuid") {
        (quote!(Uuid), false)
    } else {
        (quote!(Text), false)
    }
}

fn get_option_inner(ty: &Type) -> Option<&Type> {
    let Type::Path(tp) = ty else {
        return None;
    };

    let last = tp.path.segments.last()?;
    if last.ident != "Option" {
        return None;
    }

    let syn::PathArguments::AngleBracketed(args) = &last.arguments else {
        return None;
    };

    if let Some(syn::GenericArgument::Type(inner)) = args.args.first() {
        Some(inner)
    } else {
        None
    }
}

fn is_type(ty: &Type, name: &str) -> bool {
    match ty {
        Type::Path(tp) => tp
            .path
            .segments
            .last()
            .map(|s| s.ident == name)
            .unwrap_or(false),
        _ => false,
    }
}
