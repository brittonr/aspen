//! Commit, object, ref, Jujutsu op-log, and COB transition handlers for
//! [`crate::engine::RepositoryStateMachine`].

pub(in crate::engine) mod collab;
pub(in crate::engine) mod refs;
