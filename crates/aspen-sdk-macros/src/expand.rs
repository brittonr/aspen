//! Token expansion for `#[actor]` and `#[service]`.
// r[impl molten.wasm_component.official_aspen_sdk]

pub(crate) fn generate(
    role: crate::parse::MacroRole,
    args: &crate::parse::ComponentArgs,
    impl_block: &syn::ItemImpl,
) -> syn::Result<proc_macro2::TokenStream> {
    let sig = crate::parse::extract_handle_signature(impl_block)?;
    let self_ty = &impl_block.self_ty;
    let component_name = match &args.name {
        Some(explicit) => explicit.clone(),
        None => crate::parse::derive_default_name(self_ty)?,
    };
    let sdk = resolve_runtime_path(&args.sdk_path);
    let inherent = build_inherent_impl(role, &component_name, &args.interfaces, &sdk, impl_block);
    let handler = build_handler_impl(&sdk, &sig, impl_block);
    let service = build_service_impl(role, &sdk, impl_block);

    Ok(quote::quote! {
        #impl_block
        #inherent
        #handler
        #service
    })
}

fn resolve_runtime_path(sdk_path: &Option<syn::Path>) -> proc_macro2::TokenStream {
    match sdk_path {
        Some(path) => quote::quote! { #path },
        None => quote::quote! { ::aspen_sdk },
    }
}

fn build_inherent_impl(
    role: crate::parse::MacroRole,
    component_name: &str,
    interfaces: &[crate::parse::InterfaceSpec],
    sdk: &proc_macro2::TokenStream,
    impl_block: &syn::ItemImpl,
) -> proc_macro2::TokenStream {
    debug_assert!(!component_name.trim().is_empty());
    debug_assert!(!sdk.is_empty());
    let self_ty = &impl_block.self_ty;
    let (impl_generics, _ty_generics, where_clause) = impl_block.generics.split_for_impl();
    let kind_variant = match role {
        crate::parse::MacroRole::Actor => quote::quote! { #sdk::contract::ComponentKind::Actor },
        crate::parse::MacroRole::Service => quote::quote! { #sdk::contract::ComponentKind::Service },
    };
    let interface_tokens: Vec<proc_macro2::TokenStream> = interfaces
        .iter()
        .map(|spec| {
            let ident = syn::Ident::new(spec.variant_name(), proc_macro2::Span::call_site());
            quote::quote! { #sdk::contract::FabricInterface::#ident }
        })
        .collect();
    debug_assert_eq!(interface_tokens.len(), interfaces.len());

    quote::quote! {
        impl #impl_generics #self_ty #where_clause {
            /// Canonical component descriptor generated for `aspen:fabric@1.0.0`.
            pub const DESCRIPTOR: #sdk::contract::ComponentDescriptor = #sdk::contract::ComponentDescriptor {
                name: #component_name,
                kind: #kind_variant,
                wit_package: #sdk::WIT_PACKAGE,
                wit_world: #sdk::WIT_WORLD,
                required_interfaces: &[ #( #interface_tokens ),* ],
            };

            /// Canonical Preserves byte-level invocation entrypoint matching `aspen:fabric@1.0.0#invoke`.
            pub fn invoke_canonical(
                &mut self,
                ctx: &mut #sdk::turn::ActorContext<'_>,
                raw_input: &[u8],
            ) -> ::core::result::Result<::alloc::vec::Vec<u8>, ::alloc::string::String> {
                #sdk::contract::dispatch_invoke(self, ctx, raw_input)
            }
        }
    }
}

fn build_handler_impl(
    sdk: &proc_macro2::TokenStream,
    sig: &crate::parse::HandleSignature,
    impl_block: &syn::ItemImpl,
) -> proc_macro2::TokenStream {
    debug_assert!(!sdk.is_empty());
    let self_ty = &impl_block.self_ty;
    let (impl_generics, _ty_generics, where_clause) = impl_block.generics.split_for_impl();
    let input_ty = &sig.input_ty;
    let output_ty = &sig.output_ty;
    let error_ty = &sig.error_ty;

    let tokens = quote::quote! {
        impl #impl_generics #sdk::contract::ActorHandler for #self_ty #where_clause {
            type Input = #input_ty;
            type Output = #output_ty;
            type Error = #error_ty;

            fn descriptor(&self) -> #sdk::contract::ComponentDescriptor {
                Self::DESCRIPTOR
            }

            fn handle(
                &mut self,
                ctx: &mut #sdk::turn::ActorContext<'_>,
                input: Self::Input,
            ) -> ::core::result::Result<Self::Output, Self::Error> {
                Self::handle(self, ctx, input)
            }
        }
    };
    debug_assert!(!tokens.is_empty());
    tokens
}

fn build_service_impl(
    role: crate::parse::MacroRole,
    sdk: &proc_macro2::TokenStream,
    impl_block: &syn::ItemImpl,
) -> proc_macro2::TokenStream {
    match role {
        crate::parse::MacroRole::Actor => proc_macro2::TokenStream::new(),
        crate::parse::MacroRole::Service => {
            let self_ty = &impl_block.self_ty;
            let (impl_generics, _ty_generics, where_clause) = impl_block.generics.split_for_impl();
            quote::quote! {
                impl #impl_generics #sdk::contract::ServiceHandler for #self_ty #where_clause {
                    fn service_descriptor(&self) -> #sdk::contract::ComponentDescriptor {
                        Self::DESCRIPTOR
                    }
                }
            }
        }
    }
}
