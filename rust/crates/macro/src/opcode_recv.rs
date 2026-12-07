use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, Ident, ItemFn};

pub(crate) fn expand_recv(attr: TokenStream, item: TokenStream) -> TokenStream {
    let variant = parse_macro_input!(attr as Ident);
    let func = parse_macro_input!(item as ItemFn);
    let fn_ident = &func.sig.ident;

    quote! {
        #func

        ::inventory::submit! {
            crate::server::RouteEntry {
                opcode: Opcode::#variant,
                handler: #fn_ident,
            }
        }
    }
        .into()
}