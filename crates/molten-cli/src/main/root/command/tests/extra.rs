#[test]
fn world_promotion_plan_requires_explicit_request_and_output() {
    let cli = <super::super::RootParser as clap::Parser>::try_parse_from([
        "molten",
        "world-promotion",
        "plan",
        "--request",
        "promotion.json",
        "--out",
        "promotion.preserves",
    ])
    .expect("world promotion plan command");

    assert!(matches!(cli.command, Some(super::super::Top::WorldPromotion { .. })));
}

#[test]
fn world_promotion_mutation_rejects_missing_capability_root() {
    let result = <super::super::RootParser as clap::Parser>::try_parse_from([
        "molten",
        "world-promotion",
        "promote",
        "--request",
        "promotion.json",
    ]);

    assert!(result.is_err());
}

#[test]
fn world_merge_plan_parses_explicit_base_sources_and_policy() {
    let cli = <super::super::RootParser as clap::Parser>::try_parse_from([
        "molten",
        "world-merge",
        "merge-plan",
        "--state-root",
        "state",
        "--base",
        super::COMMIT_REF,
        "--left",
        super::COMMIT_REF,
        "--right",
        super::COMMIT_REF,
        "--profile-ref",
        super::COMMIT_REF,
        "--policy-ref",
        super::COMMIT_REF,
        "--out",
        "merge.preserves",
    ])
    .expect("world-merge plan command");

    assert!(matches!(cli.command, Some(super::super::Top::WorldMerge { .. })));
}

#[test]
fn world_merge_publish_rejects_missing_capability_root() {
    let result = <super::super::RootParser as clap::Parser>::try_parse_from([
        "molten",
        "world-merge",
        "merge-publish",
        "--plan",
        "merge.preserves",
    ]);

    assert!(result.is_err());
}

#[test]
fn progressive_operator_commands_parse_dev_up_cluster_join_top_and_continuous_serve() {
    let dev_up = <super::super::RootParser as clap::Parser>::try_parse_from([
        "molten",
        "dev",
        "up",
        "--state-root",
        "/tmp/aspen-dev",
        "--json",
    ])
    .expect("dev up");
    assert!(matches!(dev_up.command, Some(super::super::Top::Dev { .. })));

    let cluster_join = <super::super::RootParser as clap::Parser>::try_parse_from([
        "molten",
        "cluster",
        "join",
        "--state-root",
        "/tmp/aspen-cluster",
        "--token-file",
        "/tmp/join-token.json",
        "--node-id",
        "aspen-2",
        "--cluster-id",
        "aspen-prod",
        "--cluster-secret-ref",
        super::COMMIT_REF,
    ])
    .expect("cluster join");
    assert!(matches!(cluster_join.command, Some(super::super::Top::Cluster { .. })));

    let top = <super::super::RootParser as clap::Parser>::try_parse_from([
        "molten",
        "top",
        "--state-root",
        "/tmp/aspen-cluster",
        "--json",
    ])
    .expect("top");
    assert!(matches!(top.command, Some(super::super::Top::Dashboard(_))));

    let continuous_serve = <super::super::RootParser as clap::Parser>::try_parse_from([
        "molten",
        "node",
        "serve",
        "--state-root",
        "/tmp/aspen-node",
        "--continuous",
    ])
    .expect("node serve --continuous");
    assert!(matches!(continuous_serve.command, Some(super::super::Top::Node { .. })));
}
