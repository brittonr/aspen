# Typed metadata for the grouped inherited Tracey debt classification.
let ResolvedLink = {
  requirement_id | String,
  implementation_path | String,
  verification_path | String,
}
in
let IdentityRepair = {
  old_requirement_id | String,
  new_requirement_id | String,
  accepted_specification | String,
  preserved_archives | Array String,
}
in
let ClassificationMetadata = {
  schema | String,
  observed_date | String,
  classification_base_revision | String,
  baseline | {
    path | String,
    blake3 | String,
    entries | Number,
  },
  inventory | {
    path | String,
    blake3 | String,
    summary_path | String,
    summary_blake3 | String,
    entries | Number,
    specification_groups | Number,
    source_area_groups | Number,
  },
  classes | {
    accepted_implementation_unestablished | Number,
    implemented_missing_marker | Number,
    renamed_or_replaced | Number,
    obsolete_or_invalid | Number,
  },
  resolved_links | Array ResolvedLink,
  direct_repair_manifests | Array String,
  identity_repairs | Array IdentityRepair,
  non_claims | Array String,
}
in
let metadata | ClassificationMetadata = {
  schema = "molten.inherited-tracey-debt-classification.v1",
  observed_date = "2026-11-26",
  classification_base_revision = "bfb7a7f4a1d19bc81a11624d019e7c183d5fdadc",
  baseline = {
    path = "evidence/tracey/inherited-debt-baseline.txt",
    blake3 = "b86b1dfca24b2f185a0311e2d2e3f64e10267992443609e6b0922e572e596741",
    entries = 2468,
  },
  inventory = {
    path = "evidence/tracey/inherited-debt-classification.tsv",
    blake3 = "9ae9c85e344c2c3eab487e3b74bfc9ceca8e168c8dde09ed315bc0a05489d693",
    summary_path = "evidence/tracey/inherited-debt-classification.md",
    summary_blake3 = "fcbfba3d061a1efcf4c6556c7a5a04fb6e2620bbbbe6d04092ff61166bc94079",
    entries = 2468,
    specification_groups = 81,
    source_area_groups = 202,
  },
  classes = {
    accepted_implementation_unestablished = 2468,
    implemented_missing_marker = 0,
    renamed_or_replaced = 0,
    obsolete_or_invalid = 0,
  },
  resolved_links = [
    {
      requirement_id = "molten.choreography.chorus_design_reference",
      implementation_path = "src/protocol/parts/session/p012/body.rs",
      verification_path = "src/protocol/parts/session/tests/m000/p002/body.rs",
    },
    {
      requirement_id = "molten.evidence.valence_stack_adapter.docs",
      implementation_path = "crates/molten-core/src/stack/mod.rs",
      verification_path = "crates/molten-core/src/stack/tests.rs",
    },
    {
      requirement_id = "molten.testing.receipt_driven_traceability.coverage_derivation",
      implementation_path = "src/testing/traceability/parts/p002/body.rs",
      verification_path = "src/testing/traceability/parts/tests/p001/body.rs",
    },
    {
      requirement_id = "molten.testing.capability_context.request_binding",
      implementation_path = "src/capability_qualification/mod.rs",
      verification_path = "src/capability_qualification/tests.rs",
    },
    {
      requirement_id = "molten.coordination.rate_limit_semaphore",
      implementation_path = "src/coordination/parts/mod/p005/body.rs",
      verification_path = "src/coordination/parts/mod/tests/m000/p002/body.rs",
    },
    {
      requirement_id = "molten.testing.receipt_driven_traceability.stale_receipt_denial",
      implementation_path = "src/testing/traceability/parts/p008/body.rs",
      verification_path = "src/testing/traceability/parts/tests/p001/body.rs",
    },
    {
      requirement_id = "molten.consensus.linearizable_reads",
      implementation_path = "src/fabric_consistency/raft/transition/client.rs",
      verification_path = "src/fabric_consistency/raft/parts/tests/p002/body.rs",
    },
    {
      requirement_id = "molten.testing.nixos_vm_fault_injection.storage_state_faults",
      implementation_path = "crates/molten-node-host/src/node/state/publication/records.rs",
      verification_path = "src/node/daemon/tests/lifecycle/powercuts.rs",
    },
  ],
  direct_repair_manifests = [
    "evidence/tracey/runtime-spine-direct-repairs.ncl",
    "evidence/tracey/runtime-spine-job-dag-direct-repairs.ncl",
    "evidence/tracey/runtime-spine-sam-direct-repairs.ncl",
    "evidence/tracey/runtime-spine-content-refs-direct-repairs.ncl",
    "evidence/tracey/runtime-spine-preserves-boundary-direct-repairs.ncl",
  ],
  identity_repairs = [
    {
      old_requirement_id = "molten.effects.property_tests",
      new_requirement_id = "molten.effects.handle_scope_property_tests",
      accepted_specification = ".cairn/specs/explicit-effect-handle-scoping/spec.md",
      preserved_archives = [
        "cairn/archive/2026-06-12-explicit-effect-handle-scoping",
        "cairn/archive/2026-06-13-unison-effect-handlers",
      ],
    },
  ],
  non_claims = [
    "implementation-established-for-unmapped-entries",
    "replacement-established-for-unmapped-entries",
    "obsolescence-established-for-unmapped-entries",
    "invalidity-established-for-unmapped-entries",
    "behavioral-correctness",
    "release-readiness",
  ],
}
in
metadata
