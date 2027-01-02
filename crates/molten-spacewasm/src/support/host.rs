pub struct Reply {
    pub bytes: Vec<u8>,
    pub pause: bool,
}

pub trait HostPort {
    /// Must re-resolve current Basalt/UCAN, policy and resource admission before dispatch.
    fn dispatch(
        &self,
        binding: &super::continuation::Binding,
        name: &str,
        bytes: &[u8],
    ) -> Result<Reply, super::continuation::Failure>;
}

pub(crate) struct Shared {
    pub binding: super::continuation::Binding,
    pub current: std::rc::Rc<dyn super::continuation::CurrentAdmission>,
    pub port: std::rc::Rc<dyn HostPort>,
    pub max_hostcall_bytes: usize,
    pub calls: std::cell::RefCell<Vec<super::receipt::Hostcall>>,
    pub failure: std::cell::RefCell<Option<super::continuation::Failure>>,
    pub pending: std::cell::Cell<Option<u64>>,
}

// r[impl molten.spacewasm_core.execution]
pub(crate) fn module(names: &[String], shared: std::rc::Rc<Shared>) -> Result<::spacewasm::HostModule, String> {
    let count = u32::try_from(names.len()).map_err(|_| "hostcall count exceeds u32".to_owned())?;
    let mut functions = ::spacewasm::Vec::new(count).map_err(|e| format!("{e:?}"))?;
    for name in names {
        let name = match name.as_str() {
            "assert" => "assert",
            "send" => "send",
            _ => return Err("undeclared hostcall".into()),
        };
        let shared = shared.clone();
        let callback = move |state: &::spacewasm::InterpreterState<'_>, args: &[::spacewasm::Value]| match invoke(
            state, args, name, &shared,
        ) {
            Ok(reply) => {
                if reply.pause {
                    shared.pending.set(Some(reply.descriptor));
                }
                std::ops::ControlFlow::Continue(Some(::spacewasm::Value::I64(reply.descriptor as i64)))
            }
            Err(error) => {
                *shared.failure.borrow_mut() = Some(error);
                std::ops::ControlFlow::Break(::spacewasm::HostFunctionBreak::Trap)
            }
        };
        super::allocation::reserve(&callback).map_err(|e| format!("{e:?}"))?;
        functions.push(::spacewasm::HostFunction::new(
            name,
            ::spacewasm::HostValList::new("ii"),
            ::spacewasm::HostValList::new("I"),
            callback,
        ));
    }
    debug_assert_eq!(functions.len(), names.len());
    debug_assert_eq!(usize::try_from(count).ok(), Some(names.len()));
    Ok(::spacewasm::HostModule {
        name: "molten:hostcall",
        functions,
        globals: ::spacewasm::Vec::new(0).map_err(|e| format!("{e:?}"))?,
        memory: ::spacewasm::Vec::new(0).map_err(|e| format!("{e:?}"))?,
        table: ::spacewasm::Vec::new(0).map_err(|e| format!("{e:?}"))?,
    })
}

struct Completed {
    descriptor: u64,
    pause: bool,
}

fn invoke(
    state: &::spacewasm::InterpreterState<'_>,
    args: &[::spacewasm::Value],
    name: &str,
    shared: &Shared,
) -> Result<Completed, super::continuation::Failure> {
    let [::spacewasm::Value::I32(ptr), ::spacewasm::Value::I32(len)] = args else {
        return Err(super::continuation::Failure::Trap("hostcall-signature".into()));
    };
    let ptr = usize::try_from(*ptr).map_err(|_| super::continuation::Failure::Memory)?;
    let len = usize::try_from(*len).map_err(|_| super::continuation::Failure::Memory)?;
    if len > shared.max_hostcall_bytes {
        return Err(super::continuation::Failure::Memory);
    }
    let bytes = state.memory.load(ptr, len).map_err(|_| super::continuation::Failure::Memory)?;
    let request = molten_preserves_shell::parse_canonical_bytes(bytes)
        .map_err(|_| super::continuation::Failure::Trap("noncanonical-hostcall-request".into()))?;
    if shared.current.current().map_err(super::continuation::Failure::Denied)? != shared.binding {
        return Err(super::continuation::Failure::Denied("stale hostcall authority".into()));
    }
    let request_ref = molten_preserves_shell::canonical_hash(&request)
        .map_err(|e| super::continuation::Failure::Harness(e.to_string()))?;
    shared
        .calls
        .borrow_mut()
        .try_reserve(1)
        .map_err(|_| super::continuation::Failure::Allocation("hostcall-log".into()))?;
    let result = shared.port.dispatch(&shared.binding, name, bytes);
    let response = match &result {
        Ok(reply) => super::receipt::Response::Returned(molten_preserves_shell::content_ref_from_bytes(&reply.bytes)),
        Err(error) => super::receipt::Response::Failed(error.clone()),
    };
    shared.calls.borrow_mut().push(super::receipt::Hostcall {
        name: name.into(),
        request: request_ref,
        response,
        authority: shared.binding.authority.clone(),
    });
    let reply = result?;
    if reply.bytes.len() > shared.max_hostcall_bytes {
        return Err(super::continuation::Failure::Uncertain("post-effect-response-budget".into()));
    }
    molten_preserves_shell::parse_canonical_bytes(&reply.bytes)
        .map_err(|_| super::continuation::Failure::Uncertain("post-effect-noncanonical-response".into()))?;
    state
        .memory
        .store(4096, &reply.bytes)
        .map_err(|_| super::continuation::Failure::Uncertain("post-effect-response-memory".into()))?;
    debug_assert!(reply.bytes.len() <= shared.max_hostcall_bytes);
    debug_assert!(!shared.calls.borrow().is_empty());
    Ok(Completed {
        descriptor: (4096u64 << 32) | reply.bytes.len() as u64,
        pause: reply.pause,
    })
}
