//! Schema ids of typed storage, artifacts, schemas, caches, transcripts, rewrites, catalog, job
//! DAGs, upgrades and chunk stores.

schema_ids! {
    table STORAGE_ENTRIES;
    mod typed_store {
        TYPED_STORAGE_REF_SCHEMA = "molten.storage.typed-ref.v1";
        TYPED_STORAGE_RECEIPT_SCHEMA = "molten.storage.receipt.v1";
        TYPED_STORAGE_EFFECT_MANIFEST_SCHEMA = "molten.storage.effect-manifest.v1";
        TYPED_STORAGE_SCHEMA_ARTIFACT_SCHEMA = "molten.storage.schema-artifact.v1";
        TYPED_STORAGE_MIGRATION_RECIPE_SCHEMA = "molten.storage.migration-recipe.v1";
    }
    mod artifacts {
        ARTIFACT_SCHEMA = "molten.artifacts.artifact.v1";
        ARTIFACT_NAME_POINTER_SCHEMA = "molten.artifacts.name-pointer.v1";
        ARTIFACT_NAME_VIEW_SCHEMA = "molten.artifacts.name-view.v1";
        ARTIFACT_RECEIPT_SCHEMA = "molten.artifacts.receipt.v1";
        ARTIFACT_IDENTITY_RECEIPT_SCHEMA = "molten.artifacts.identity-receipt.v1";
        ARTIFACT_DEPENDENCY_EDGE_SCHEMA = "molten.artifacts.dependency-edge.v1";
        ARTIFACT_CLOSURE_SCHEMA = "molten.artifacts.closure.v1";
        ARTIFACT_RELEASE_SNAPSHOT_SCHEMA = "molten.artifacts.release-snapshot.v1";
    }
    mod contracts_cache {
        SCHEMA_IDENTITY_SCHEMA = "molten.schema.identity.v1";
        SCHEMA_ALIAS_SCHEMA = "molten.schema.alias.v1";
        SCHEMA_COMPATIBILITY_SCHEMA = "molten.schema.compatibility.v1";
        SCHEMA_COMPATIBILITY_RECEIPT_SCHEMA = "molten.schema.compatibility-receipt.v1";
        SCHEMA_STRUCTURAL_FINGERPRINT_SCHEMA = "molten.schema.structural-fingerprint.v1";
        EVAL_CACHE_KEY_SCHEMA = "molten.eval-cache.key.v1";
        EVAL_CACHE_VALUE_SCHEMA = "molten.eval-cache.value.v1";
        EVAL_CACHE_RECEIPT_SCHEMA = "molten.eval-cache.receipt.v1";
    }
    mod transcripts_rewrites {
        TRANSCRIPT_ARTIFACT_SCHEMA = "molten.transcript.artifact.v1";
        TRANSCRIPT_STANZA_SCHEMA = "molten.transcript.stanza.v1";
        TRANSCRIPT_STANZA_OUTCOME_SCHEMA = "molten.transcript.stanza-outcome.v1";
        TRANSCRIPT_RUN_RECEIPT_SCHEMA = "molten.transcript.run-receipt.v1";
        REWRITE_QUERY_SCHEMA = "molten.rewrite.query.v1";
        REWRITE_MATCH_SCHEMA = "molten.rewrite.match.v1";
        REWRITE_DIFF_SCHEMA = "molten.rewrite.diff.v1";
        REWRITE_PLAN_SCHEMA = "molten.rewrite.plan.v1";
        REWRITE_RECEIPT_SCHEMA = "molten.rewrite.receipt.v1";
    }
    mod catalog {
        CATALOG_SUMMARY_SCHEMA = "molten.catalog.summary.v1";
        CATALOG_VIEW_SCHEMA = "molten.catalog.view.v1";
        CATALOG_QUERY_SCHEMA = "molten.catalog.query.v1";
        CATALOG_RESULT_SCHEMA = "molten.catalog.result.v1";
        CATALOG_RECEIPT_SCHEMA = "molten.catalog.receipt.v1";
        CATALOG_SHORT_ID_SCHEMA = "molten.catalog.short-id-resolution.v1";
        CATALOG_MCP_REQUEST_SCHEMA = "molten.catalog.mcp-request.v1";
        CATALOG_MCP_RESPONSE_SCHEMA = "molten.catalog.mcp-response.v1";
        CATALOG_MCP_RECEIPT_SCHEMA = "molten.catalog.mcp-receipt.v1";
    }
    mod job_plans {
        JOB_DAG_SCHEMA = "molten.job-dag.dag.v1";
        JOB_DAG_NODE_SCHEMA = "molten.job-dag.node.v1";
        JOB_DAG_EDGE_SCHEMA = "molten.job-dag.edge.v1";
        JOB_DAG_OUTPUT_REQUEST_SCHEMA = "molten.job-dag.output-request.v1";
        JOB_DAG_RECEIPT_SCHEMA = "molten.job-dag.receipt.v1";
        JOB_STAGE_OPERATION_SCHEMA = "molten.job-dag.stage-operation.v1";
        JOB_PLAN_SCHEMA = "molten.job-dag.plan.v1";
        JOB_PROFILE_SCHEMA = "molten.job-dag.profile.v1";
        JOB_FUSION_PLAN_SCHEMA = "molten.job-dag.fusion-plan.v1";
        JOB_PLAN_RECEIPT_SCHEMA = "molten.job-dag.plan-receipt.v1";
        JOB_PROFILE_RECEIPT_SCHEMA = "molten.job-dag.profile-receipt.v1";
        JOB_FUSION_RECEIPT_SCHEMA = "molten.job-dag.fusion-receipt.v1";
    }
    mod job_execution {
        JOB_SYNC_REQUEST_SCHEMA = "molten.job-dag.sync-request.v1";
        JOB_SYNC_PLAN_SCHEMA = "molten.job-dag.sync-plan.v1";
        JOB_SYNC_RECEIPT_SCHEMA = "molten.job-dag.sync-receipt.v1";
        JOB_ADMISSION_REQUEST_SCHEMA = "molten.job-dag.admission-request.v1";
        JOB_ADMISSION_PLAN_SCHEMA = "molten.job-dag.admission-plan.v1";
        JOB_ADMISSION_RECEIPT_SCHEMA = "molten.job-dag.admission-receipt.v1";
        JOB_EXECUTION_REQUEST_SCHEMA = "molten.job-dag.execution-request.v1";
        JOB_EXECUTION_RECEIPT_SCHEMA = "molten.job-dag.execution-receipt.v1";
        JOB_REF_SUBMISSION_SCHEMA = "molten.job-dag.blob-ref-submission.v1";
        JOB_REF_STATUS_SCHEMA = "molten.job-dag.blob-ref-status.v1";
        JOB_REF_RECEIPT_SCHEMA = "molten.job-dag.blob-ref-receipt.v1";
    }
    mod job_workers {
        JOB_WORKER_REQUEST_SCHEMA = "molten.job-dag.worker-request.v1";
        JOB_WORKER_ASSIGNMENT_SCHEMA = "molten.job-dag.worker-assignment.v1";
        JOB_WORKER_STATUS_SCHEMA = "molten.job-dag.worker-status.v1";
        JOB_WORKER_RESULT_SCHEMA = "molten.job-dag.worker-result.v1";
        JOB_WORKER_RECEIPT_SCHEMA = "molten.job-dag.worker-receipt.v1";
        JOB_WORKER_SCHEDULE_RECEIPT_SCHEMA = "molten.job-dag.worker-schedule-receipt.v1";
    }
    mod upgrades_chunks {
        UPGRADE_PLAN_SCHEMA = "molten.upgrade.plan.v1";
        UPGRADE_RECEIPT_SCHEMA = "molten.upgrade.receipt.v1";
        UPGRADE_NAME_POINTER_SCHEMA = "molten.upgrade.name-pointer.v1";
        CHUNK_MANIFEST_SCHEMA = "molten.chunk-store.manifest.v1";
        CHUNK_REF_SCHEMA = "molten.chunk-store.chunk-ref.v1";
        CHUNK_ROOT_SCHEMA = "molten.chunk-store.chunk-root.v1";
        CHUNK_STORE_RECEIPT_SCHEMA = "molten.chunk-store.receipt.v1";
        CHUNK_LINEAGE_SCHEMA = "molten.chunk-store.lineage.v1";
    }
}
