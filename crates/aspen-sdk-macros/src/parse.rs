//! Attribute argument parsing and `impl` block validation for `#[actor]` and `#[service]`.
// r[impl molten.wasm_component.official_aspen_sdk]

use syn::parse::Parse;
use syn::spanned::Spanned;

/// Maximum number of interfaces allowed in `interfaces(...)` (the closed 6-interface WIT world).
const MAX_INTERFACES: usize = 6;

/// Whether the attribute macro expands as a Fabric actor or a Fabric service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub(crate) enum MacroRole {
    Actor,
    Service,
}

/// One of the six closed `aspen:fabric@1.0.0` capability interfaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub(crate) enum InterfaceSpec {
    Dataspace,
    Actor,
    State,
    Blob,
    Time,
    Telemetry,
}

impl InterfaceSpec {
    fn from_ident(ident: &syn::Ident) -> syn::Result<Self> {
        match ident.to_string().as_str() {
            "dataspace" => Ok(Self::Dataspace),
            "actor" => Ok(Self::Actor),
            "state" => Ok(Self::State),
            "blob" => Ok(Self::Blob),
            "time" => Ok(Self::Time),
            "telemetry" => Ok(Self::Telemetry),
            other => Err(syn::Error::new(
                ident.span(),
                format!(
                    "unknown aspen:fabric@1.0.0 interface `{other}`; allowed: dataspace, actor, state, blob, time, telemetry"
                ),
            )),
        }
    }

    pub(crate) const fn variant_name(self) -> &'static str {
        match self {
            Self::Dataspace => "Dataspace",
            Self::Actor => "Actor",
            Self::State => "State",
            Self::Blob => "Blob",
            Self::Time => "Time",
            Self::Telemetry => "Telemetry",
        }
    }
}

/// Parsed macro arguments for `#[actor(...)]` and `#[service(...)]`.
pub(crate) struct ComponentArgs {
    pub(crate) name: Option<String>,
    pub(crate) interfaces: Vec<InterfaceSpec>,
    pub(crate) sdk_path: Option<syn::Path>,
}

impl Parse for ComponentArgs {
    fn parse(input: syn::parse::ParseStream<'_>) -> syn::Result<Self> {
        let mut name: Option<String> = None;
        let mut interfaces: Vec<InterfaceSpec> = Vec::new();
        let mut sdk_path: Option<syn::Path> = None;

        while !input.is_empty() {
            let key: syn::Ident = input.parse()?;
            if key == "name" {
                let _eq: syn::Token![=] = input.parse()?;
                let value: syn::LitStr = input.parse()?;
                if value.value().trim().is_empty() {
                    return Err(syn::Error::new(value.span(), "component name must be non-empty"));
                }
                name = Some(value.value());
            } else if key == "interfaces" {
                let content;
                let _parens = syn::parenthesized!(content in input);
                let idents = content.parse_terminated(syn::Ident::parse, syn::Token![,])?;
                for ident in idents {
                    let spec = InterfaceSpec::from_ident(&ident)?;
                    if interfaces.contains(&spec) {
                        return Err(syn::Error::new(ident.span(), "duplicate interface in interfaces(...)"));
                    }
                    if interfaces.len() >= MAX_INTERFACES {
                        return Err(syn::Error::new(ident.span(), "too many interfaces declared"));
                    }
                    interfaces.push(spec);
                }
            } else if key == "sdk" {
                let _eq: syn::Token![=] = input.parse()?;
                sdk_path = Some(input.parse()?);
            } else {
                return Err(syn::Error::new(
                    key.span(),
                    format!("unknown attribute option `{key}`; expected `name`, `interfaces(...)`, or `sdk`"),
                ));
            }
            if input.peek(syn::Token![,]) {
                let _comma: syn::Token![,] = input.parse()?;
            } else if !input.is_empty() {
                return Err(input.error("expected `,` between attribute arguments"));
            }
        }

        debug_assert!(input.is_empty());
        debug_assert!(interfaces.len() <= MAX_INTERFACES);
        Ok(Self {
            name,
            interfaces,
            sdk_path,
        })
    }
}

/// Extracted `handle` method types from the annotated `impl` block.
pub(crate) struct HandleSignature {
    pub(crate) input_ty: syn::Type,
    pub(crate) output_ty: syn::Type,
    pub(crate) error_ty: syn::Type,
}

/// Extracts and validates the `fn handle(&mut self, ctx: ..., input: Input) -> Result<Output,
/// Error>` method.
pub(crate) fn extract_handle_signature(impl_block: &syn::ItemImpl) -> syn::Result<HandleSignature> {
    if impl_block.trait_.is_some() {
        return Err(syn::Error::new(
            impl_block.span(),
            "#[actor]/#[service] must be placed on an inherent `impl MyType { ... }` block",
        ));
    }
    let handle_method = impl_block
        .items
        .iter()
        .find_map(|item| match item {
            syn::ImplItem::Fn(func) if func.sig.ident == "handle" => Some(func),
            syn::ImplItem::Const(_)
            | syn::ImplItem::Fn(_)
            | syn::ImplItem::Type(_)
            | syn::ImplItem::Macro(_)
            | syn::ImplItem::Verbatim(_)
            | _ => None,
        })
        .ok_or_else(|| {
            syn::Error::new(
                impl_block.span(),
                "#[actor]/#[service] impl block must define `fn handle(&mut self, ctx: &mut ActorContext<'_>, input: Input) -> Result<Output, Error>`",
            )
        })?;

    if handle_method.sig.inputs.len() != 3 {
        return Err(syn::Error::new(
            handle_method.sig.inputs.span(),
            "`handle` must take exactly 3 parameters: `(&mut self, ctx: &mut ActorContext<'_>, input: Input)`",
        ));
    }

    let input_arg = handle_method
        .sig
        .inputs
        .iter()
        .nth(2)
        .ok_or_else(|| syn::Error::new(handle_method.sig.span(), "missing `input` parameter"))?;
    let input_ty = match input_arg {
        syn::FnArg::Typed(pat_type) => (*pat_type.ty).clone(),
        syn::FnArg::Receiver(recv) => {
            return Err(syn::Error::new(recv.span(), "third parameter of `handle` cannot be `self`"));
        }
    };

    let (output_ty, error_ty) = extract_result_types(&handle_method.sig.output)?;
    debug_assert!(impl_block.trait_.is_none());
    debug_assert_eq!(handle_method.sig.inputs.len(), 3);
    Ok(HandleSignature {
        input_ty,
        output_ty,
        error_ty,
    })
}

fn extract_result_types(output: &syn::ReturnType) -> syn::Result<(syn::Type, syn::Type)> {
    let return_ty = match output {
        syn::ReturnType::Type(_, ty) => ty.as_ref(),
        syn::ReturnType::Default => {
            return Err(syn::Error::new(output.span(), "`handle` must return `Result<Output, Error>`"));
        }
    };
    let syn::Type::Path(type_path) = return_ty else {
        return Err(syn::Error::new(return_ty.span(), "`handle` return type must be `Result<Output, Error>`"));
    };
    let Some(last_segment) = type_path.path.segments.last() else {
        return Err(syn::Error::new(return_ty.span(), "`handle` return type path is empty"));
    };
    let syn::PathArguments::AngleBracketed(ref angle) = last_segment.arguments else {
        return Err(syn::Error::new(
            last_segment.span(),
            "`handle` return type must specify two type arguments `Result<Output, Error>`",
        ));
    };
    let mut type_args = angle.args.iter().filter_map(|arg| match arg {
        syn::GenericArgument::Type(ty) => Some(ty.clone()),
        syn::GenericArgument::Lifetime(_)
        | syn::GenericArgument::Const(_)
        | syn::GenericArgument::AssocType(_)
        | syn::GenericArgument::AssocConst(_)
        | syn::GenericArgument::Constraint(_)
        | _ => None,
    });
    let Some(ok_ty) = type_args.next() else {
        return Err(syn::Error::new(angle.span(), "missing `Output` type argument in `Result<Output, Error>`"));
    };
    let Some(err_ty) = type_args.next() else {
        return Err(syn::Error::new(angle.span(), "missing `Error` type argument in `Result<Output, Error>`"));
    };
    if type_args.next().is_some() {
        return Err(syn::Error::new(angle.span(), "`Result<Output, Error>` must have exactly two type arguments"));
    }
    debug_assert!(!type_path.path.segments.is_empty());
    debug_assert_eq!(angle.args.iter().filter(|arg| matches!(arg, syn::GenericArgument::Type(_))).count(), 2);
    Ok((ok_ty, err_ty))
}

/// Derives a default kebab-case component name from the `impl` self type when `name = ...` is
/// omitted.
pub(crate) fn derive_default_name(self_ty: &syn::Type) -> syn::Result<String> {
    let syn::Type::Path(type_path) = self_ty else {
        return Err(syn::Error::new(
            self_ty.span(),
            "cannot derive default component name from non-path type; pass `name = \"...\"`",
        ));
    };
    let Some(segment) = type_path.path.segments.last() else {
        return Err(syn::Error::new(self_ty.span(), "empty self type path"));
    };
    Ok(to_kebab_case(&segment.ident.to_string()))
}

fn to_kebab_case(ident: &str) -> String {
    let mut out = String::with_capacity(ident.len().saturating_add(4));
    for (idx, ch) in ident.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else if ch == '_' {
            out.push('-');
        } else {
            out.push(ch);
        }
    }
    out
}
