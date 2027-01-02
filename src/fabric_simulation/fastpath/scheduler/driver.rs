//! Driving a world: one recorded scheduler choice per step, selected by seed, by a recorded
//! schedule, or by a script, with every oracle judged after every choice.

/// How each step's choice is selected.
#[derive(Debug, Clone, Copy)]
#[octet::sealed_enum]
pub enum Selection<'a> {
    /// `seeded_selection_index` over the sorted eligible choices.
    Seeded,
    /// Exactly these choice ids, in order; an absent one is a divergence.
    Replay(&'a [String]),
    /// These choice ids in order, skipping any that is not eligible when its turn comes.
    Lenient(&'a [String]),
    /// A script of directives.
    Script(&'a [Directive]),
}

/// One scripted step.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Directive {
    /// The first eligible choice whose id contains the pattern; none is a script error.
    Choose(String),
    /// Every eligible choice whose id contains the pattern, first eligible first, until none is
    /// left; `lapse:` lapses the leader contact of every follower that still holds it.
    ChooseEvery(String),
    /// Deliver frames and complete storage writes, first eligible first, until none is left
    /// that no held pattern matches; a pattern `a&b` matches an id containing both parts.
    Settle(Vec<String>),
}

/// One finished run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastPathRun {
    pub records: Vec<molten_core::fabric_simulation::SchedulerChoiceRecord>,
    pub violations: Vec<super::super::scheduler::invariant::OracleViolation>,
    pub fast_decisions: Vec<super::super::model::cluster::FastDecision>,
    /// Every replica's committed workload operations by command position.
    pub committed: Vec<Vec<usize>>,
    pub counters: std::collections::BTreeMap<String, u64>,
    pub final_state_ref: String,
}

impl FastPathRun {
    /// The oracles that failed, in order.
    pub fn fingerprint(&self) -> Vec<super::super::scheduler::invariant::FastPathOracle> {
        self.violations.iter().map(|violation| violation.oracle).collect()
    }

    pub fn is_safe(&self) -> bool {
        self.violations.is_empty()
    }

    /// The selected choice ids, the schedule a replay repeats.
    pub fn schedule(&self) -> Vec<String> {
        self.records.iter().map(|record| record.selected.choice_id.clone()).collect()
    }

    pub fn counter(&self, name: &str) -> u64 {
        self.counters.get(name).copied().unwrap_or(0)
    }
}

/// Run one world to its choice bound or until nothing is eligible.
pub fn run_world(
    input: super::super::model::config::FastPathWorldInput,
    selection: Selection<'_>,
) -> crate::failures::Result<FastPathRun> {
    let mut world = super::super::model::cluster::FastPathWorld::new(input)?;
    let mut cursor = Cursor::default();
    let record_bound = usize::try_from(world.input.max_choices).map_err(|_| {
        crate::failures::Failure::invalid_harness("the choice bound exceeds the platform's address space")
    })?;
    let mut records = Vec::with_capacity(record_bound);
    // At most one violation per oracle.
    let mut violations: Vec<super::super::scheduler::invariant::OracleViolation> =
        Vec::with_capacity(super::super::scheduler::invariant::FastPathOracle::ALL.len());
    let max_choices = u64::from(world.input.max_choices);
    for position in 0..max_choices {
        let candidates = world.candidates(position);
        let Some(selected) = cursor.select(&world, &candidates, selection, position)? else {
            break;
        };
        super::actions::apply(&mut world, selected.action)?;
        for (oracle, detail) in super::invariant::judge(&world) {
            if violations.iter().all(|violation| violation.oracle != oracle) {
                violations.push(super::super::scheduler::invariant::OracleViolation {
                    oracle,
                    position,
                    detail,
                });
            }
        }
        records.push(molten_core::fabric_simulation::SchedulerChoiceRecord {
            position,
            virtual_tick: position,
            eligible: candidates.iter().map(|candidate| candidate.choice.clone()).collect(),
            selected: selected.choice,
            semantic_output_ref: world.state_ref(),
        });
    }
    violations.sort_by_key(|violation| violation.oracle);
    world.tally_open_attempts();
    debug_assert!(records.len() <= record_bound);
    debug_assert!(violations.len() <= super::super::scheduler::invariant::FastPathOracle::ALL.len());
    Ok(FastPathRun {
        records,
        violations,
        fast_decisions: world.evidence.fast_decisions.clone(),
        committed: world.committed_projections(),
        counters: world.evidence.counters.clone(),
        final_state_ref: world.state_ref(),
    })
}

/// Progress through a recorded schedule or a script.
#[derive(Debug, Default)]
struct Cursor {
    index: usize,
}

impl Cursor {
    fn select(
        &mut self,
        world: &super::super::model::cluster::FastPathWorld,
        candidates: &[super::super::scheduler::choices::Candidate],
        selection: Selection<'_>,
        position: u64,
    ) -> crate::failures::Result<Option<super::super::scheduler::choices::Candidate>> {
        if candidates.is_empty() {
            return Ok(None);
        }
        debug_assert!(!candidates.is_empty());
        debug_assert!(position <= u64::from(world.input.max_choices));
        match selection {
            Selection::Seeded => {
                let count = u64::try_from(candidates.len())
                    .map_err(|_| crate::failures::Failure::invalid_harness("eligible choice count exceeds u64"))?;
                let index = usize::try_from(molten_core::fabric_simulation::seeded_selection_index(
                    molten_core::fabric_simulation::SeededSelectionInput {
                        seed: world.input.seed,
                        position,
                        eligible_count: count,
                    },
                ))
                .map_err(|_| crate::failures::Failure::invalid_harness("seeded choice index exceeds usize"))?;
                Ok(candidates.get(index).cloned())
            }
            Selection::Replay(schedule) => {
                let Some(expected) = schedule.get(self.index) else {
                    return Ok(None);
                };
                self.index = self.index.saturating_add(1);
                find(candidates, expected).map(Some).ok_or_else(|| {
                    crate::failures::Failure::invalid_harness(format!("replay diverged at {position}: {expected}"))
                })
            }
            Selection::Lenient(schedule) => {
                while let Some(expected) = schedule.get(self.index) {
                    self.index = self.index.saturating_add(1);
                    if let Some(candidate) = find(candidates, expected) {
                        return Ok(Some(candidate));
                    }
                }
                Ok(None)
            }
            Selection::Script(script) => self.scripted(candidates, script),
        }
    }

    fn scripted(
        &mut self,
        candidates: &[super::super::scheduler::choices::Candidate],
        script: &[Directive],
    ) -> crate::failures::Result<Option<super::super::scheduler::choices::Candidate>> {
        while let Some(directive) = script.get(self.index) {
            match directive {
                Directive::Choose(pattern) => {
                    self.index = self.index.saturating_add(1);
                    let chosen =
                        candidates.iter().find(|candidate| candidate.choice.choice_id.contains(pattern.as_str()));
                    return chosen.cloned().map(Some).ok_or_else(|| {
                        crate::failures::Failure::invalid_harness(format!("script step {pattern} is not eligible"))
                    });
                }
                Directive::ChooseEvery(pattern) => {
                    let chosen =
                        candidates.iter().find(|candidate| candidate.choice.choice_id.contains(pattern.as_str()));
                    match chosen {
                        Some(candidate) => return Ok(Some(candidate.clone())),
                        None => self.index = self.index.saturating_add(1),
                    }
                }
                Directive::Settle(holds) => {
                    let settling = candidates.iter().find(|candidate| is_settling(&candidate.choice.choice_id, holds));
                    match settling {
                        Some(candidate) => return Ok(Some(candidate.clone())),
                        None => self.index = self.index.saturating_add(1),
                    }
                }
            }
        }
        debug_assert!(self.index >= script.len());
        debug_assert!(!candidates.is_empty());
        Ok(None)
    }
}

fn find(
    candidates: &[super::super::scheduler::choices::Candidate],
    choice_id: &str,
) -> Option<super::super::scheduler::choices::Candidate> {
    candidates.iter().find(|candidate| candidate.choice.choice_id == choice_id).cloned()
}

/// Settling delivers frames and completes storage writes; it never fires a timer or a fault.
fn is_settling(choice_id: &str, holds: &[String]) -> bool {
    let is_settle_kind = ["deliver:", "persist:", "ack:", "flush:"].iter().any(|prefix| choice_id.starts_with(prefix));
    let is_held = holds.iter().any(|hold| hold.split('&').all(|part| choice_id.contains(part)));
    is_settle_kind && !is_held
}
