// r[impl molten.world_branch_authority.derivation]
// r[impl molten.world_branch_authority.evidence]

pub const MAXIMUM_SCOPE_ABILITIES: usize = 32;
pub const MAXIMUM_SCOPE_TEXT_BYTES: usize = 512;
pub const MAXIMUM_REALIZATION_EVIDENCE: usize = 16;
pub const MAXIMUM_DIAGNOSTICS: usize = 16;
pub const WORLD_BRANCH_AUTHORITY_PLAN_SCHEMA: &str = "molten.world-branch-authority-plan.v1";
pub const WORLD_BRANCH_AUTHORITY_ACTIVATION_SCHEMA: &str = "molten.world-branch-authority-activation.v1";
pub const BASALT_BRANCH_AUTHORITY_REVISION: &str = "187c1626e04d537e93447d7c4f3ac4b394af7d7e";

pub const WORLD_BRANCH_AUTHORITY_NON_CLAIMS: &[&str] = &[
    "policy decisions do not mint or move capabilities",
    "policy and realization receipts are not current authority",
    "world commits and receipts exclude bearer material",
    "linear plans do not prove source deactivation or destination activation",
    "simulation plans do not prove parity or prevent host escape",
    "promotion plans do not authorize effect dispatch",
    "release reservation admission does not authorize effect dispatch",
    "reservation binding does not prove handler success or effect meaning",
    "activation observations do not prove future enforcement",
    "branch-authority evidence does not prove release eligibility",
];

pub fn valid_content_ref(value: &str) -> bool {
    const PREFIX: &str = "blake3:";
    const HEX_LENGTH: usize = 64;
    value.strip_prefix(PREFIX).is_some_and(|hex| {
        hex.len() == HEX_LENGTH && hex.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}
