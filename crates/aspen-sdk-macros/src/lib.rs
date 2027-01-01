#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

//! Procedural attribute macros for the Aspen Fabric Wasm SDK (`aspen:fabric@1.0.0`).
//!
//! - `#[actor]` generates canonical [`aspen_sdk::contract::ComponentDescriptor`] metadata,
//!   [`aspen_sdk::contract::ActorHandler`] implementation, and canonical Preserves
//!   `invoke_canonical` dispatch boilerplate for a stateful Fabric actor `impl` block.
//! - `#[service]` generates the same canonical dispatch boilerplate tagged as a Fabric service
//!   along with [`aspen_sdk::contract::ServiceHandler`].
// r[impl molten.wasm_component.official_aspen_sdk]

mod expand;
mod parse;

/// Annotates an actor `impl` block containing `fn handle(&mut self, ctx: &mut ActorContext<'_>,
/// input: I) -> Result<O, E>`.
///
/// Optional arguments:
/// - `name = "my-actor"` (defaults to the kebab-cased `Self` type name)
/// - `interfaces(dataspace, actor, state, blob, time, telemetry)` (closed `aspen:fabric@1.0.0` set)
/// - `sdk = path::to::aspen_sdk` (defaults to `::aspen_sdk`)
#[proc_macro_attribute]
pub fn actor(attr: proc_macro::TokenStream, item: proc_macro::TokenStream) -> proc_macro::TokenStream {
    expand_component(parse::MacroRole::Actor, attr, item)
}

/// Annotates a service `impl` block containing `fn handle(&mut self, ctx: &mut ActorContext<'_>,
/// input: I) -> Result<O, E>`.
///
/// Accepts the same optional arguments as [`actor`], tags the component as
/// `ComponentKind::Service`, and implements both `ActorHandler` and `ServiceHandler`.
#[proc_macro_attribute]
pub fn service(attr: proc_macro::TokenStream, item: proc_macro::TokenStream) -> proc_macro::TokenStream {
    expand_component(parse::MacroRole::Service, attr, item)
}

fn expand_component(
    role: parse::MacroRole,
    attr: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    let args = match syn::parse::<parse::ComponentArgs>(attr) {
        Ok(parsed) => parsed,
        Err(error) => return error.to_compile_error().into(),
    };
    let impl_block = match syn::parse::<syn::ItemImpl>(item) {
        Ok(parsed) => parsed,
        Err(error) => return error.to_compile_error().into(),
    };
    match expand::generate(role, &args, &impl_block) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}
