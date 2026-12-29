//! `#[validate(...)]` on fields, turned into checks inside `validate`.

use quote::quote;
use syn::spanned::Spanned;

use crate::types::is_string_type;

pub(crate) fn validation_checks(
    named_fields: &[&syn::Field],
    table_name: &str,
) -> syn::Result<Vec<proc_macro2::TokenStream>> {
    let mut validation_checks = Vec::new();
    for field in named_fields {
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
                        
                        let t_name = table.unwrap_or_else(|| table_name.to_string());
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
    Ok(validation_checks)
}
