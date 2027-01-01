#![forbid(unsafe_code)]

//! Integration tests verifying `#[actor]` and `#[service]` macro expansion and canonical dispatch.
// r[verify molten.wasm_component.official_aspen_sdk]

extern crate alloc;

mod mock_types {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ComponentKind {
        Actor,
        Service,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum FabricInterface {
        Dataspace,
        Actor,
        State,
        Blob,
        Time,
        Telemetry,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct ComponentDescriptor {
        pub name: &'static str,
        pub kind: ComponentKind,
        pub wit_package: &'static str,
        pub wit_world: &'static str,
        pub required_interfaces: &'static [FabricInterface],
    }
}

mod mock_sdk {
    pub const WIT_PACKAGE: &str = "aspen:fabric@1.0.0";
    pub const WIT_WORLD: &str = "fabric-component";

    pub mod turn {
        pub struct ActorContext<'a> {
            pub trace: &'a mut Vec<String>,
        }
    }

    pub mod contract {
        pub use super::super::mock_types::ComponentDescriptor;
        pub use super::super::mock_types::ComponentKind;
        pub use super::super::mock_types::FabricInterface;

        pub trait ActorHandler {
            type Input;
            type Output;
            type Error: core::fmt::Display;

            fn descriptor(&self) -> ComponentDescriptor;

            fn handle(
                &mut self,
                ctx: &mut super::turn::ActorContext<'_>,
                input: Self::Input,
            ) -> Result<Self::Output, Self::Error>;
        }

        pub trait ServiceHandler: ActorHandler {
            fn service_descriptor(&self) -> ComponentDescriptor;
        }

        pub fn dispatch_invoke<H>(
            handler: &mut H,
            ctx: &mut super::turn::ActorContext<'_>,
            raw_input: &[u8],
        ) -> Result<Vec<u8>, String>
        where
            H: ActorHandler<Input = Vec<u8>, Output = Vec<u8>>,
        {
            handler.handle(ctx, raw_input.to_vec()).map_err(|err| err.to_string())
        }
    }
}

struct CounterActor {
    count: u64,
}

#[aspen_sdk_macros::actor(
    name = "counter-actor",
    interfaces(state, dataspace, time, telemetry),
    sdk = crate::mock_sdk
)]
impl CounterActor {
    fn handle(&mut self, ctx: &mut mock_sdk::turn::ActorContext<'_>, input: Vec<u8>) -> Result<Vec<u8>, String> {
        self.count = self.count.saturating_add(1);
        ctx.trace.push(format!("actor:{}:{}", self.count, input.len()));
        Ok(input)
    }
}

struct EchoService;

#[aspen_sdk_macros::service(interfaces(actor, blob), sdk = crate::mock_sdk)]
impl EchoService {
    fn handle(&mut self, ctx: &mut mock_sdk::turn::ActorContext<'_>, input: Vec<u8>) -> Result<Vec<u8>, String> {
        ctx.trace.push(String::from("service:echo"));
        Ok(input)
    }
}

#[test]
fn actor_macro_generates_descriptor_handler_and_canonical_invoke() {
    use mock_sdk::contract::ActorHandler;

    assert_eq!(CounterActor::DESCRIPTOR.name, "counter-actor");
    assert_eq!(CounterActor::DESCRIPTOR.kind, mock_sdk::contract::ComponentKind::Actor);
    assert_eq!(CounterActor::DESCRIPTOR.wit_package, "aspen:fabric@1.0.0");
    assert_eq!(CounterActor::DESCRIPTOR.wit_world, "fabric-component");
    assert_eq!(CounterActor::DESCRIPTOR.required_interfaces, &[
        mock_sdk::contract::FabricInterface::State,
        mock_sdk::contract::FabricInterface::Dataspace,
        mock_sdk::contract::FabricInterface::Time,
        mock_sdk::contract::FabricInterface::Telemetry,
    ]);

    let mut actor = CounterActor { count: 0 };
    assert_eq!(actor.descriptor(), CounterActor::DESCRIPTOR);

    let mut trace = Vec::new();
    let mut ctx = mock_sdk::turn::ActorContext { trace: &mut trace };
    let reply = actor.invoke_canonical(&mut ctx, b"ping");
    assert_eq!(reply, Ok(b"ping".to_vec()));
    assert_eq!(trace, vec![String::from("actor:1:4")]);
}

#[test]
fn service_macro_derives_kebab_name_and_implements_service_handler() {
    use mock_sdk::contract::ServiceHandler;

    assert_eq!(EchoService::DESCRIPTOR.name, "echo-service");
    assert_eq!(EchoService::DESCRIPTOR.kind, mock_sdk::contract::ComponentKind::Service);
    assert_eq!(EchoService::DESCRIPTOR.required_interfaces, &[
        mock_sdk::contract::FabricInterface::Actor,
        mock_sdk::contract::FabricInterface::Blob,
    ]);

    let mut service = EchoService;
    assert_eq!(service.service_descriptor(), EchoService::DESCRIPTOR);

    let mut trace = Vec::new();
    let mut ctx = mock_sdk::turn::ActorContext { trace: &mut trace };
    let reply = service.invoke_canonical(&mut ctx, b"hello");
    assert_eq!(reply, Ok(b"hello".to_vec()));
    assert_eq!(trace, vec![String::from("service:echo")]);
}
