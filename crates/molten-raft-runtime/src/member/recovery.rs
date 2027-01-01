//! Startup profile/membership admission, Redb state recovery, committed log replay, and snapshot
//! term-fence restoration for [`super::ConsensusNode`].

pub(super) mod apply;
pub(super) mod boot;
