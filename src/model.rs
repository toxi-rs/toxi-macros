//! The body of the derive: checks the struct, then writes the impl.

use quote::quote;
use syn::{spanned::Spanned, Data, DeriveInput, Fields};

use crate::attrs::parse_model_attributes;
use crate::relations::relation_methods;
use crate::types::*;
use crate::validate::validation_checks;

pub(crate) fn derive_model_impl(input: &DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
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
        stamp("created_at", &find_field("created_at").unwrap().ty)
    } else {
        quote! {}
    };

    let updated_at_create_logic = if has_updated_at {
        stamp("updated_at", &find_field("updated_at").unwrap().ty)
    } else {
        quote! {}
    };

    let updated_at_update_logic = if has_updated_at {
        stamp("updated_at", &find_field("updated_at").unwrap().ty)
    } else {
        quote! {}
    };

    let validation_checks = validation_checks(&named_fields, &table_name)?;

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

    let relation_methods = relation_methods(input)?;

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

/// Sets a timestamp field to now and binds it, as a DateTime or as seconds.
fn stamp(field: &str, ty: &syn::Type) -> proc_macro2::TokenStream {
    let ident = syn::Ident::new(field, proc_macro2::Span::call_site());
    if is_datetime_type(ty) {
        quote! {
            let now = ::toxi::db::chrono::Utc::now();
            self.#ident = now;
            let query = query.bind(now);
        }
    } else {
        quote! {
            let now = ::toxi::db::chrono::Utc::now().timestamp();
            self.#ident = now;
            let query = query.bind(now);
        }
    }
}
