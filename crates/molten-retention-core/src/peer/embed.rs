//! Readers for `<label "blake3:..." artifact>` records that embed a request, clearance, or
//! import, and the scope binding of a clearance to the request it answers.

use molten_preserves_core::model::*;

use super::ask::*;
use super::intake::*;
use super::slip::*;
use crate::codec::reader::*;
use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The claimed reference and the embedded value of `<label "blake3:..." value>`.
fn embedded_fields<'a>(
    value: &'a PackedValue,
    label: molten_preserves_core::view::FieldLabel<'_>,
    noun: &str,
) -> crate::failure::Result<(String, &'a PackedValue)> {
    let message = format!("expected embedded {noun}");
    let [reference, embedded] = expect_fields(value, label, 2, &message)? else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    let ref_label = format!("{noun} ref");
    let reference = required_string(reference, &ref_label)?;
    require_ref(&reference, molten_preserves_core::view::FieldLabel(&ref_label))?;
    Ok((reference, embedded))
}

fn mismatch(noun: &str) -> crate::failure::KernelError {
    crate::failure::KernelError::invalid_harness(format!("embedded {noun} ref mismatch"))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// `<request "blake3:..." request>` whose reference is the identity of the parsed request.
pub fn parse_embedded_remote_clearance_request(
    value: &PackedValue,
) -> crate::failure::Result<RemoteGcClearanceRequest> {
    let noun = "remote clearance request";
    let (request_ref, request_value) =
        embedded_fields(value, molten_preserves_core::view::FieldLabel("request"), noun)?;
    let request = parse_remote_gc_clearance_request(request_value)?;
    if request.request_ref != request_ref {
        return Err(mismatch(noun));
    }
    Ok(request)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// `<clearance "blake3:..." clearance>` whose reference is the identity of the parsed clearance.
pub fn parse_embedded_remote_clearance(value: &PackedValue) -> crate::failure::Result<RemoteGcClearance> {
    let noun = "remote clearance";
    let (clearance_ref, clearance_value) =
        embedded_fields(value, molten_preserves_core::view::FieldLabel("clearance"), noun)?;
    let clearance = parse_remote_gc_clearance(clearance_value)?;
    if clearance.clearance_ref != clearance_ref {
        return Err(mismatch(noun));
    }
    Ok(clearance)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// `<import "blake3:..." import>` whose reference is the identity of the parsed import.
pub fn parse_embedded_remote_clearance_import(value: &PackedValue) -> crate::failure::Result<RemoteGcClearanceImport> {
    let noun = "remote clearance import";
    let (import_ref, import_value) = embedded_fields(value, molten_preserves_core::view::FieldLabel("import"), noun)?;
    let import = parse_remote_gc_clearance_import(import_value)?;
    if import.import_ref != import_ref {
        return Err(mismatch(noun));
    }
    Ok(import)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// The clearance names the requester, peer, object, class, action, remote, policy, and authority
/// of the request it answers.
pub fn validate_remote_gc_clearance_workflow_scope(
    request: &RemoteGcClearanceRequest,
    clearance: &RemoteGcClearance,
) -> crate::failure::Result<()> {
    let requested = [
        &request.requester_ref,
        &request.peer_ref,
        &request.object_ref,
        &request.object_kind,
        &request.retention_class,
        &request.action,
        &request.remote_ref,
        &request.policy_ref,
        &request.authority_ref,
    ];
    let cleared = [
        &clearance.requester_ref,
        &clearance.peer_ref,
        &clearance.object_ref,
        &clearance.object_kind,
        &clearance.retention_class,
        &clearance.action,
        &clearance.remote_ref,
        &clearance.policy_ref,
        &clearance.authority_ref,
    ];
    if requested != cleared {
        return Err(crate::failure::KernelError::invalid_harness("remote clearance workflow scope mismatch"));
    }
    debug_assert_eq!(request.object_ref, clearance.object_ref);
    debug_assert_eq!(request.peer_ref, clearance.peer_ref);
    Ok(())
}
