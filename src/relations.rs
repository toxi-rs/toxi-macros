//! `#[has_many]`, `#[has_one]` and `#[belongs_to]` on the struct.

use quote::quote;
use syn::spanned::Spanned;
use syn::DeriveInput;

pub(crate) fn relation_methods(input: &DeriveInput) -> syn::Result<Vec<proc_macro2::TokenStream>> {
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
    Ok(relation_methods)
}
