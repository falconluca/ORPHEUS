mod opcode_recv;

use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_macro_input, Attribute, Data, DeriveInput, Expr, Lit, LitStr, Type};


#[proc_macro_attribute]
pub fn recv(attr: TokenStream, item: TokenStream) -> TokenStream {
    opcode_recv::expand_recv(attr, item)
}
#[proc_macro_derive(OpcodeEnum, attributes(Opcode))]
pub fn derive_opcode_enum(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let enum_name = &input.ident;
    let vis = &input.vis;

    let repr_ty = parse_repr_type(&input.attrs).unwrap_or_else(|| quote!(u32));

    let Data::Enum(data_enum) = &input.data else {
        return syn::Error::new_spanned(&input, "OpcodeEnum only used for enum")
            .to_compile_error()
            .into();
    };

    struct Entry {
        ident: syn::Ident,
        const_ident: syn::Ident,
        name_str: String,
        value_expr: Expr,
    }

    let mut entries = Vec::new();

    for (idx, variant) in data_enum.variants.iter().enumerate() {
        if !matches!(variant.fields, syn::Fields::Unit) {
            return syn::Error::new_spanned(variant, "OpcodeEnum 仅支持无字段的枚举变体")
                .to_compile_error()
                .into();
        }

        let Some((_, expr)) = &variant.discriminant else {
            return syn::Error::new_spanned(
                variant,
                "OpcodeEnum 要求每个变体都必须有显式的常量值（如 = 0x1234）",
            )
                .to_compile_error()
                .into();
        };

        // 如果是字面量，仅允许整数字面量；常量表达式（如 make_opcode(...)）放行交由编译器做常量求值
        if let Expr::Lit(expr_lit) = expr {
            if !matches!(expr_lit.lit, Lit::Int(_)) {
                return syn::Error::new_spanned(expr, "判别值必须是整数字面量")
                    .to_compile_error()
                    .into();
            }
        }

        let const_ident = format_ident!("__OPCODE_VAL_{}_{}", variant.ident.to_string().to_uppercase(), idx);

        entries.push(Entry {
            ident: variant.ident.clone(),
            const_ident,
            name_str: variant.ident.to_string(),
            value_expr: expr.clone(),
        });
    }

    let const_defs = entries.iter().map(|e| {
        let c_ident = &e.const_ident;
        let val = &e.value_expr;
        quote! {
            const #c_ident: #repr_ty = (#val) as #repr_ty;
        }
    });

    let variants_iter = entries.iter().map(|e| &e.ident);

    let match_value_to_name = entries.iter().map(|e| {
        let c_ident = &e.const_ident;
        let name = &e.name_str;
        quote! { Self::#c_ident => ::core::option::Option::Some(#name), }
    });

    let match_value_to_variant = entries.iter().map(|e| {
        let c_ident = &e.const_ident;
        let ident = &e.ident;
        quote! { Self::#c_ident => ::core::option::Option::Some(Self::#ident), }
    });

    let match_variant_to_name = entries.iter().map(|e| {
        let ident = &e.ident;
        let name = &e.name_str;
        quote! { Self::#ident => #name, }
    });

    let match_variant_to_value = entries.iter().map(|e| {
        let ident = &e.ident;
        let c_ident = &e.const_ident;
        quote! { Self::#ident => Self::#c_ident, }
    });

    let expanded = quote! {
        impl #enum_name {
            #( #const_defs )*

            /// 所有变体的有序切片，便于遍历生成路由类/路由表
            #vis const ALL: &'static [Self] = &[
                #( Self::#variants_iter, )*
            ];

            /// 遍历所有变体
            #[inline]
            #vis fn iter() -> ::core::slice::Iter<'static, Self> {
                Self::ALL.iter()
            }

            /// 根据值查询枚举变体名称
            #[inline]
            #vis const fn get_name(value: #repr_ty) -> ::core::option::Option<&'static str> {
                match value {
                    #( #match_value_to_name )*
                    _ => ::core::option::Option::None,
                }
            }

            /// 根据值查询对应的枚举变体
            #[inline]
            #vis const fn from_value(value: #repr_ty) -> ::core::option::Option<Self> {
                match value {
                    #( #match_value_to_variant )*
                    _ => ::core::option::Option::None,
                }
            }

            /// 获取当前变体对应的字符串名称
            #[inline]
            #vis const fn name(self) -> &'static str {
                match self {
                    #( #match_variant_to_name )*
                }
            }

            /// 获取当前变体对应的值
            #[inline]
            #vis const fn value(self) -> #repr_ty {
                match self {
                    #( #match_variant_to_value )*
                }
            }
        }
    };

    expanded.into()
}

fn parse_repr_type(attrs: &[Attribute]) -> Option<proc_macro2::TokenStream> {
    // 优先读取标准 #[repr(T)]
    for attr in attrs {
        if attr.path().is_ident("repr") {
            let mut found: Option<Type> = None;
            let _ = attr.parse_nested_meta(|meta| {
                if let Some(ident) = meta.path.get_ident() {
                    let s = ident.to_string();
                    if matches!(
                        s.as_str(),
                        "u8" | "u16" | "u32" | "u64" | "u128" | "usize"
                            | "i8" | "i16" | "i32" | "i64" | "i128" | "isize"
                    ) {
                        found = Some(syn::parse_str::<Type>(&s).expect("valid integer repr"));
                    }
                }
                Ok(())
            });
            if let Some(ty) = found {
                return Some(quote!(#ty));
            }
        }
    }

    // 兼容 #[Opcode(repr = u64)] 或 #[Opcode(repr = "u64")]
    for attr in attrs {
        if attr.path().is_ident("Opcode") {
            let mut found: Option<proc_macro2::TokenStream> = None;
            let _ = attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("repr") {
                    let value = meta.value()?;
                    if let Ok(lit_str) = value.parse::<LitStr>() {
                        if let Ok(ty) = lit_str.parse::<Type>() {
                            found = Some(quote!(#ty));
                        }
                    } else if let Ok(ty) = value.parse::<Type>() {
                        found = Some(quote!(#ty));
                    }
                }
                Ok(())
            });
            if found.is_some() {
                return found;
            }
        }
    }

    None
}