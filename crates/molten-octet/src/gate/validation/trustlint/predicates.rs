use super::*;

pub(super) fn is_pinned_root_expression(
    tokens: &[super::super::scanner::Token],
    state: &super::flow::TaintState,
) -> bool {
    // 1. Safe allowlist lookup on an already-pinned variable: `<pinned_var>.lookup(...)` or
    //    `<pinned_var>.find_matching_root(...)`. The argument is the untrusted key hint being checked
    //    against the pinned set, and the return value is the pinned root itself.
    for (idx, tok) in tokens.iter().enumerate() {
        if !tok.is_punct('.') || idx == 0 {
            continue;
        }
        let is_safe_lookup = tokens
            .get(idx.saturating_add(1))
            .and_then(super::super::scanner::Token::as_ident)
            .is_some_and(|method| SAFE_PINNED_LOOKUP_METHODS.contains(&method));
        let is_pinned_receiver =
            tokens[idx.saturating_sub(1)].as_ident().is_some_and(|recv| state.pinned_root_vars.contains(recv));
        if is_safe_lookup && is_pinned_receiver {
            debug_assert!(idx > 0);
            debug_assert!(idx < tokens.len());
            return true;
        }
    }

    // 2. If the expression carries ANY tainted pubkey (e.g., wrapping `&doc.ed25519_public_key` inside
    //    `PinnedTrustRoot::from_compiled_anchor(...)`), it is NEVER a safe pinned root!
    if expression_carries_tainted_pubkey(tokens, state) {
        return false;
    }

    // 3. Untainted pinned root variable or untainted anchor constructor call.
    if tokens.iter().any(|tok| tok.as_ident().is_some_and(|id| state.pinned_root_vars.contains(id))) {
        return true;
    }
    tokens_mention_any(tokens, PINNED_ROOT_TYPES)
        && tokens.iter().any(|tok| tok.as_ident().is_some_and(|id| PINNED_ANCHOR_CONSTRUCTORS.contains(&id)))
}

pub(super) fn is_deserialization_expression(tokens: &[super::super::scanner::Token]) -> bool {
    tokens.iter().any(|tok| tok.as_ident().is_some_and(|id| DESERIALIZE_CALLEES.contains(&id)))
}

pub(super) fn rhs_mentions_untrusted_var(
    tokens: &[super::super::scanner::Token],
    state: &super::flow::TaintState,
) -> bool {
    tokens.iter().any(|tok| tok.as_ident().is_some_and(|id| state.untrusted_payload_vars.contains(id)))
}

pub(super) fn expression_carries_tainted_pubkey(
    tokens: &[super::super::scanner::Token],
    state: &super::flow::TaintState,
) -> bool {
    for (idx, tok) in tokens.iter().enumerate() {
        if let Some(ident) = tok.as_ident() {
            if TAINT_SOURCE_CALLEES.contains(&ident) && is_call_invocation_at(tokens, idx) {
                return true;
            }
            if state.tainted_pubkey_vars.contains(ident)
                && !tokens.get(idx.saturating_sub(1)).is_some_and(|prev| prev.is_punct('.'))
            {
                return true;
            }
        }
        let is_dot = idx > 0 && tok.is_punct('.');
        if is_dot
            && let Some(field) = tokens.get(idx.saturating_add(1)).and_then(super::super::scanner::Token::as_ident)
            && PUBKEY_FIELD_NAMES.contains(&field)
        {
            debug_assert!(idx > 0);
            debug_assert!(idx < tokens.len());
            if tokens[idx.saturating_sub(1)].as_ident().is_some_and(|id| state.untrusted_payload_vars.contains(id)) {
                return true;
            }
            if idx >= 3
                && tokens[idx.saturating_sub(2)].is_punct('.')
                && tokens[idx.saturating_sub(3)].as_ident().is_some_and(|id| state.untrusted_payload_vars.contains(id))
            {
                return true;
            }
        }
    }
    false
}

fn is_call_invocation_at(tokens: &[super::super::scanner::Token], ident_idx: usize) -> bool {
    let mut next = ident_idx.saturating_add(1);
    if tokens.get(next).is_some_and(|tok| tok.is_punct('(')) {
        return true;
    }
    if tokens.get(next).is_some_and(|tok| matches!(tok.kind, super::super::scanner::TokenKind::ColonColon))
        && tokens.get(next.saturating_add(1)).is_some_and(|tok| tok.is_punct('<'))
    {
        next = next.saturating_add(2);
        let mut depth = 1_usize;
        while next < tokens.len() && depth > 0 {
            if tokens[next].is_punct('<') {
                depth = depth.saturating_add(1);
            } else if tokens[next].is_punct('>') {
                depth = depth.saturating_sub(1);
            }
            next = next.saturating_add(1);
        }
        debug_assert!(next > ident_idx);
        debug_assert!(next <= tokens.len());
        return depth == 0 && tokens.get(next).is_some_and(|tok| tok.is_punct('('));
    }
    false
}

pub(super) fn tokens_mention_any(tokens: &[super::super::scanner::Token], needles: &[&str]) -> bool {
    tokens.iter().any(|tok| tok.as_ident().is_some_and(|id| needles.contains(&id)))
}
