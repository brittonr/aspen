---- MODULE AspenRaftDynamic ----
\* Bounded TLA+ design model of Aspen's dynamic single-server (Raft §4.1)
\* replicated consensus profile (`live-raft-dynamic-v1`,
\* `crates/molten-raft-core/src/{reconfig,transition/dynamic}*`).
\*
\* Models:
\* 1. Single-server §4.1 membership reconfiguration: `AddLearner`,
\*    `PromoteVoter`, and `RemoveVoter`, with removed-leader step-down on
\*    commit and distinct canonical `(config_epoch, config_ref)` per entry.
\* 2. Current-term commit barrier (`HasCommittedInCurrentTerm`) before any
\*    membership proposal, and at-most-one uncommitted configuration entry in
\*    flight (`AtMostOneUncommittedConfig`).
\* 3. Config-bound quorum rounds (`PreVote`, `RequestVote`, `AppendCommit`)
\*    that bind the active `config_ref` when opened and cancel/restart on
\*    config append, log-conflict truncation, or snapshot installation
\*    (`ConfigBoundQuorumSafety`).
\* 4. Deterministic snapshot-boundary + retained-log-suffix membership
\*    reconstruction (`ConfigAt`, `ActiveConfig`, `CommittedConfig`,
\*    `SnapshotSuffixConsistency`) — never discarding surviving suffix configs.
\* 5. Exact `recover-single-member-disk-loss` fence-term recovery across
\*    dynamic reconfiguration:
\*    - All-empty bootstrap branch (immediate voter admission in own term if
\*      floor = 0, else durable no-vote move to `max(own_term, floor) + 1`).
\*    - Nonempty history branch (durable no-vote move to strictly greater
\*      `fence_term = max(own_term, floor) + 1`, follow only leaders of term
\*      `>= fence_term`, admit to voting only once `commitIndex` covers an
\*      entry of term `>= fence_term`, floor-phase resume on restart before
\*      admission, and advancing `C_auth` past a removed voter ONLY upon
\*      quorum or verified snapshot-boundary proof of committed removal).
\*
\* Finite-model evidence only; not a proof of Aspen's Rust implementation.
\* r[impl molten.consensus.dynamic_membership_and_multiraft]
EXTENDS Naturals, FiniteSets, Sequences, TLC

CONSTANTS
    Server,              \* Universe of server identities
    InitialVoters,       \* Initial committed voter set (subset of Server)
    InitialLearners,     \* Initial learner set (disjoint from InitialVoters)
    MinSafeVoters,       \* Minimum voting members allowed on RemoveVoter
    Nil,                 \* Sentinel for no vote / no leader contact
    MaxTerm,             \* Maximum term bound
    MaxLogLen,           \* Maximum log length bound
    AllowClientRequests, \* BOOLEAN: enable explicit ClientRequest data proposals
    MaxConfigChanges,    \* Maximum configuration change proposals across a run
    MaxInFlight,         \* Maximum distinct messages in flight
    PreVote,             \* BOOLEAN: enable PreVote + leader stickiness
    Restarts,            \* BOOLEAN: enable durable process restarts
    Snapshots,           \* BOOLEAN: enable snapshot creation and installation
    MaxDiskLosses,       \* Maximum disk-loss events across a run
    LossCandidates,      \* Subset of Server eligible for disk loss
    FreshStart,          \* BOOLEAN: start InitialVoters empty in Floor phase
    DynamicMutation      \* "none" or one of the 4 mandatory counterexample mutants

\* Four mandatory counterexample mutants; each removes one core safety law.
DynamicMutations == {
    "none",
    \* Mutant 1: leader proposes membership change before committing an entry
    \* in its own current term (breaks Raft §4.1 quorum intersection).
    "premature-reconfig",
    \* Mutant 2: stale quorum credit survives across config append, truncation,
    \* or snapshot replacement without round cancellation / config_ref binding.
    "stale-quorum-credit",
    \* Mutant 3: rebuilding member completes floor from a subset of C_auth
    \* without proven committed removal of the missing voter(s).
    "subset-floor-without-proof",
    \* Mutant 4: rebuilding member fences at equal term (max, not max + 1) and
    \* resumes voting without committing an entry of term >= fence_term.
    "equal-term-no-fence-commit"
}

ASSUME /\ InitialVoters \subseteq Server
       /\ InitialLearners \subseteq Server
       /\ InitialVoters \cap InitialLearners = {}
       /\ Cardinality(InitialVoters) >= MinSafeVoters
       /\ MinSafeVoters >= 1
       /\ Nil \notin Server
       /\ MaxTerm \in Nat \ {0}
       /\ MaxLogLen \in Nat \ {0}
       /\ AllowClientRequests \in BOOLEAN
       /\ MaxConfigChanges \in Nat
       /\ MaxInFlight \in Nat \ {0}
       /\ PreVote \in BOOLEAN
       /\ Restarts \in BOOLEAN
       /\ Snapshots \in BOOLEAN
       /\ MaxDiskLosses \in Nat
       /\ LossCandidates \subseteq Server
       /\ FreshStart \in BOOLEAN
       /\ DynamicMutation \in DynamicMutations

VARIABLES
    \* Core durable + volatile Raft state
    currentTerm,     \* [Server -> 0..MaxTerm] durable hard state
    votedFor,        \* [Server -> Server \cup {Nil}] durable hard state
    role,            \* [Server -> {Follower, Candidate, Leader}] volatile
    log,             \* [Server -> Seq(Entry)] full log; 1..snapIdx compacted
    snapIdx,         \* [Server -> 0..MaxLogLen] durable snapshot boundary index
    snapConfig,      \* [Server -> Config] durable snapshot boundary MembershipConfig
    commitIndex,     \* [Server -> 0..MaxLogLen] durable commit index
    nextIndex,       \* [Server -> [Server -> 0..(MaxLogLen + 1)]] leader volatile
    matchIndex,      \* [Server -> [Server -> 0..MaxLogLen]] leader volatile
    contact,         \* [Server -> Server \cup {Nil}] follower leader stickiness
    \* Config-bound quorum rounds
    preVoteRound,    \* [Server -> Round] PreVote round bound to active config_ref
    voteRound,       \* [Server -> Round] RequestVote round bound to active config_ref
    appendRound,     \* [Server -> AppendRound] AppendCommit round bound to active config_ref
    \* Disk-loss rebuild state (recover-single-member-disk-loss + C_auth)
    phase,           \* [Server -> {Voter, Floor, Fenced}] durable rebuild marker + phase
    fence,           \* [Server -> 0..MaxTerm] fence term in Fenced phase, else 0
    reporters,       \* [Server -> SUBSET Server] fresh current-round Floor reporters
    floorTerm,       \* [Server -> 0..MaxTerm] max term reported in current Floor round
    floorEmpty,      \* [Server -> BOOLEAN] whether all Floor reports were empty
    cAuth,           \* [Server -> Config] authoritative committed config for Floor
    \* Network & bounds
    messages,        \* Set of in-flight message records (cardinality <= MaxInFlight)
    configChanges,   \* Count of proposed config changes (model bound)
    losses,          \* Count of disk-loss events (model bound)
    \* Ghost history (never read by protocol actions)
    committed,       \* Set of <<index, entry, commitTerm>> committed by any leader
    applied,         \* Set of <<index, entry>> ever applied by any replica
    committedConfigs \* Set of Config records ever committed (for C_auth / safety audit)

coreVars == <<currentTerm, votedFor, role, log, snapIdx, snapConfig, commitIndex,
              nextIndex, matchIndex, contact>>
roundVars == <<preVoteRound, voteRound, appendRound>>
rebuildVars == <<phase, fence, reporters, floorTerm, floorEmpty, cAuth>>
metaVars == <<messages, configChanges, losses>>
ghostVars == <<committed, applied, committedConfigs>>
vars == <<coreVars, roundVars, rebuildVars, metaVars, ghostVars>>

Follower == "Follower"
Candidate == "Candidate"
Leader == "Leader"

Voter == "voter"
Floor == "floor"
Fenced == "fenced"

Min(a, b) == IF a < b THEN a ELSE b
Max(a, b) == IF a > b THEN a ELSE b
Prefix(seq, n) == SubSeq(seq, 1, n)
Cleared == [p \in Server |-> 0]
Absent == MaxTerm + 1

\* Canonical config_ref: deterministic tuple binding (epoch, logIndex, term, voters, learners).
ConfigRef(epoch, idx, term, voters, learners) == <<epoch, idx, term, voters, learners>>
NoConfigRef == ConfigRef(0, 0, 0, {}, {})

InitialConfig ==
    [voters   |-> InitialVoters,
     learners |-> InitialLearners,
     epoch    |-> 1,
     ref      |-> ConfigRef(1, 0, 0, InitialVoters, InitialLearners)]

\* Uniform log entry constructors (data/no-op vs configuration change).
DataEntry(t) ==
    [term |-> t, isConfig |-> FALSE, voters |-> {}, learners |-> {}, epoch |-> 0, ref |-> NoConfigRef]

NoEntry == DataEntry(0)

ConfigEntry(t, idx, voters, learners, epoch) ==
    [term     |-> t,
     isConfig |-> TRUE,
     voters   |-> voters,
     learners |-> learners,
     epoch    |-> epoch,
     ref      |-> ConfigRef(epoch, idx, t, voters, learners)]

NoRound == [active |-> FALSE, term |-> 0, configRef |-> NoConfigRef, grants |-> {}]
NoAppendRound == [configRef |-> NoConfigRef, acked |-> Cleared]

----
\* Deterministic log & membership reconstruction helpers.

LastIndex(s) == Len(log[s])
LastTerm(s) == IF Len(log[s]) = 0 THEN 0 ELSE log[s][Len(log[s])].term

\* Term at index i: 0 at index 0, boundary or retained entry term, else Absent.
TermAt(s, i) ==
    IF i = 0 THEN 0
    ELSE IF i >= snapIdx[s] /\ i >= 1 /\ i <= Len(log[s]) THEN log[s][i].term
    ELSE Absent

\* Retained entry at index i (strictly above snapshot boundary).
RetainedEntry(s, i) ==
    IF i > snapIdx[s] /\ i <= Len(log[s]) THEN log[s][i] ELSE NoEntry

\* Reconstruct effective membership deterministically from a snapshot boundary
\* configuration PLUS every configuration entry in the retained log suffix
\* up to `upto` whose epoch advances beyond `baseCfg.epoch` (matching
\* `reconstruct_from_snapshot_and_suffix` bootstrap handling when a rebuilding
\* member advanced C_auth at snapIdx = 0 before replaying earlier log entries).
ConfigFromLog(baseCfg, baseIdx, lg, upto) ==
    LET lim == Min(upto, Len(lg))
        idxs == {i \in (baseIdx + 1)..lim : lg[i].isConfig /\ lg[i].epoch > baseCfg.epoch}
    IN IF idxs = {}
       THEN baseCfg
       ELSE LET last == CHOOSE i \in idxs : \A j \in idxs : j <= i
                e == lg[last]
            IN [voters |-> e.voters, learners |-> e.learners, epoch |-> e.epoch, ref |-> e.ref]

ConfigAt(s, idx) == ConfigFromLog(snapConfig[s], snapIdx[s], log[s], idx)
ActiveConfig(s) == ConfigAt(s, Len(log[s]))
ActiveVoters(s) == ActiveConfig(s).voters
ActiveLearners(s) == ActiveConfig(s).learners
ActiveRef(s) == ActiveConfig(s).ref

CommittedConfig(s) == ConfigAt(s, commitIndex[s])
CommittedVoters(s) == CommittedConfig(s).voters

\* Strict-majority quorum for any voter set V.
QuorumSize(V) == (Cardinality(V) \div 2) + 1
IsQuorum(G, V) == G \subseteq V /\ Cardinality(G) >= QuorumSize(V)

\* Current-term commit barrier (Raft §4.1): leader must have committed at least
\* one entry from its own current term (appending its no-op alone is insufficient).
HasCommittedInCurrentTerm(s) ==
    /\ currentTerm[s] > 0
    /\ commitIndex[s] > 0
    /\ TermAt(s, commitIndex[s]) = currentTerm[s]

\* Index of the latest configuration entry in the retained log suffix (0 if none).
LastConfigIndex(s) ==
    LET idxs == {i \in (snapIdx[s] + 1)..Len(log[s]) : log[s][i].isConfig}
    IN IF idxs = {} THEN 0 ELSE CHOOSE i \in idxs : \A j \in idxs : j <= i

\* Whether an uncommitted configuration entry currently exists in log[s].
HasUncommittedConfig(s) == LastConfigIndex(s) > commitIndex[s]

\* Single-server §4.1 step predicate between adjacent configurations.
IsSingleServerStep(oldCfg, newCfg) ==
    /\ newCfg.epoch = oldCfg.epoch + 1
    /\ newCfg.ref # oldCfg.ref
    /\ newCfg.voters \cap newCfg.learners = {}
    /\ \/ \* AddLearner
          /\ newCfg.voters = oldCfg.voters
          /\ oldCfg.learners \subseteq newCfg.learners
          /\ Cardinality(newCfg.learners \ oldCfg.learners) = 1
       \/ \* PromoteVoter
          /\ oldCfg.voters \subseteq newCfg.voters
          /\ Cardinality(newCfg.voters \ oldCfg.voters) = 1
          /\ (newCfg.voters \ oldCfg.voters) \subseteq oldCfg.learners
          /\ newCfg.learners = oldCfg.learners \ (newCfg.voters \ oldCfg.voters)
       \/ \* RemoveVoter
          /\ newCfg.voters \subseteq oldCfg.voters
          /\ Cardinality(oldCfg.voters \ newCfg.voters) = 1
          /\ newCfg.learners = oldCfg.learners
          /\ Cardinality(newCfg.voters) >= MinSafeVoters

----
\* Network helpers (lossy, reordering, duplicating bounded set of records).

Send(m) ==
    /\ m \notin messages
    /\ Cardinality(messages) < MaxInFlight
    /\ messages' = messages \cup {m}

\* Drop message m or keep it (if keeping would be duplicate), then optionally add r.
Base(m) == messages \ {m}
Put(base, r) ==
    IF r \in base \/ Cardinality(base) >= MaxInFlight
    THEN base
    ELSE base \cup {r}

\* Mark all in-flight recovery queries from s and recovery reports to s stale
\* (fresh process-start round ref for s).
Staled(msgs, s) ==
    {IF (m.mtype = "RQ" /\ m.msource = s) \/ (m.mtype = "RR" /\ m.mdest = s)
     THEN [m EXCEPT !.mstale = TRUE]
     ELSE m : m \in msgs}

----
\* Initial state.

Init ==
    /\ currentTerm = [s \in Server |-> 0]
    /\ votedFor = [s \in Server |-> Nil]
    /\ role = [s \in Server |-> Follower]
    /\ log = [s \in Server |-> <<>>]
    /\ snapIdx = [s \in Server |-> 0]
    /\ snapConfig = [s \in Server |-> InitialConfig]
    /\ commitIndex = [s \in Server |-> 0]
    /\ nextIndex = [s \in Server |-> Cleared]
    /\ matchIndex = [s \in Server |-> Cleared]
    /\ contact = [s \in Server |-> Nil]
    /\ preVoteRound = [s \in Server |-> NoRound]
    /\ voteRound = [s \in Server |-> NoRound]
    /\ appendRound = [s \in Server |-> NoAppendRound]
    /\ phase = [s \in Server |-> IF FreshStart /\ s \in InitialVoters THEN Floor ELSE Voter]
    /\ fence = [s \in Server |-> 0]
    /\ reporters = [s \in Server |-> {}]
    /\ floorTerm = [s \in Server |-> 0]
    /\ floorEmpty = [s \in Server |-> TRUE]
    /\ cAuth = [s \in Server |-> InitialConfig]
    /\ messages = {}
    /\ configChanges = 0
    /\ losses = 0
    /\ committed = {}
    /\ applied = {}
    /\ committedConfigs = {InitialConfig}

----
\* Election, PreVote, and Leader Stickiness.

BeginElection(s) ==
    /\ s \in ActiveVoters(s)
    /\ phase[s] = Voter
    /\ currentTerm[s] < MaxTerm
    /\ currentTerm' = [currentTerm EXCEPT ![s] = @ + 1]
    /\ votedFor' = [votedFor EXCEPT ![s] = s]
    /\ role' = [role EXCEPT ![s] = Candidate]
    /\ voteRound' = [voteRound EXCEPT ![s] =
           [active |-> TRUE, term |-> currentTerm[s] + 1,
            configRef |-> ActiveRef(s), grants |-> {s}]]
    /\ preVoteRound' = [preVoteRound EXCEPT ![s] = NoRound]
    /\ appendRound' = [appendRound EXCEPT ![s] = NoAppendRound]
    /\ nextIndex' = [nextIndex EXCEPT ![s] = Cleared]
    /\ matchIndex' = [matchIndex EXCEPT ![s] = Cleared]
    /\ contact' = [contact EXCEPT ![s] = Nil]

Timeout(s) ==
    /\ phase[s] = Voter
    /\ role[s] # Leader
    /\ s \in ActiveVoters(s)
    /\ currentTerm[s] < MaxTerm
    /\ IF ~PreVote
       THEN BeginElection(s)
       ELSE /\ role' = [role EXCEPT ![s] = Follower]
            /\ voteRound' = [voteRound EXCEPT ![s] = NoRound]
            /\ preVoteRound' = [preVoteRound EXCEPT ![s] =
                   [active |-> TRUE, term |-> currentTerm[s] + 1,
                    configRef |-> ActiveRef(s), grants |-> {s}]]
            /\ appendRound' = [appendRound EXCEPT ![s] = NoAppendRound]
            /\ contact' = [contact EXCEPT ![s] = Nil]
            /\ UNCHANGED <<currentTerm, votedFor, nextIndex, matchIndex>>
    /\ UNCHANGED <<log, snapIdx, snapConfig, commitIndex, rebuildVars, metaVars, ghostVars>>

LapseContact(s) ==
    /\ PreVote
    /\ contact[s] # Nil
    /\ contact' = [contact EXCEPT ![s] = Nil]
    /\ UNCHANGED <<currentTerm, votedFor, role, log, snapIdx, snapConfig, commitIndex,
                   nextIndex, matchIndex, roundVars, rebuildVars, metaVars, ghostVars>>

SendPreVote(s, p) ==
    /\ PreVote
    /\ preVoteRound[s].active
    /\ p \in ActiveVoters(s) \ preVoteRound[s].grants
    /\ Send([mtype      |-> "PV",
             mterm      |-> preVoteRound[s].term,
             msource    |-> s,
             mdest      |-> p,
             mlastIndex |-> LastIndex(s),
             mlastTerm  |-> LastTerm(s),
             mconfigRef |-> preVoteRound[s].configRef])
    /\ UNCHANGED <<coreVars, roundVars, rebuildVars, configChanges, losses, ghostVars>>

SendRequestVote(s, p) ==
    /\ role[s] = Candidate
    /\ voteRound[s].active
    /\ p \in ActiveVoters(s) \ voteRound[s].grants
    /\ Send([mtype      |-> "RV",
             mterm      |-> currentTerm[s],
             msource    |-> s,
             mdest      |-> p,
             mlastIndex |-> LastIndex(s),
             mlastTerm  |-> LastTerm(s),
             mconfigRef |-> voteRound[s].configRef])
    /\ UNCHANGED <<coreVars, roundVars, rebuildVars, configChanges, losses, ghostVars>>

----
\* Client proposals & Single-Server §4.1 Membership Reconfiguration.

ClientRequest(s) ==
    /\ AllowClientRequests
    /\ role[s] = Leader
    /\ phase[s] = Voter
    /\ Len(log[s]) < MaxLogLen
    /\ log' = [log EXCEPT ![s] = Append(@, DataEntry(currentTerm[s]))]
    /\ UNCHANGED <<currentTerm, votedFor, role, snapIdx, snapConfig, commitIndex,
                   nextIndex, matchIndex, contact, roundVars, rebuildVars, metaVars, ghostVars>>

\* Shared helper for appending a single-server §4.1 configuration entry.
ApplyConfigProposal(s, newVoters, newLearners, addedLearner) ==
    LET idx == Len(log[s]) + 1
        nextEpoch == ActiveConfig(s).epoch + 1
        entry == ConfigEntry(currentTerm[s], idx, newVoters, newLearners, nextEpoch)
        newRef == entry.ref
    IN /\ log' = [log EXCEPT ![s] = Append(@, entry)]
       /\ configChanges' = configChanges + 1
       /\ nextIndex' = IF addedLearner = Nil THEN nextIndex
                       ELSE [nextIndex EXCEPT ![s][addedLearner] = 1]
       /\ matchIndex' = IF addedLearner = Nil THEN matchIndex
                        ELSE [matchIndex EXCEPT ![s][addedLearner] = 0]
       \* Cancel/restart in-flight quorum rounds on config change (unless Mutant 2).
       /\ appendRound' =
              IF DynamicMutation = "stale-quorum-credit"
              THEN appendRound
              ELSE [appendRound EXCEPT ![s] = [configRef |-> newRef, acked |-> Cleared]]
       /\ preVoteRound' =
              IF DynamicMutation = "stale-quorum-credit"
              THEN preVoteRound
              ELSE [preVoteRound EXCEPT ![s] = NoRound]
       /\ voteRound' =
              IF DynamicMutation = "stale-quorum-credit"
              THEN voteRound
              ELSE [voteRound EXCEPT ![s] = NoRound]
       /\ UNCHANGED <<currentTerm, votedFor, role, snapIdx, snapConfig, commitIndex,
                      contact, rebuildVars, messages, losses, ghostVars>>

CanProposeConfig(s) ==
    /\ role[s] = Leader
    /\ phase[s] = Voter
    /\ configChanges < MaxConfigChanges
    /\ Len(log[s]) < MaxLogLen
    /\ ~HasUncommittedConfig(s)
    \* Current-term commit barrier (removed in Mutant 1).
    /\ DynamicMutation = "premature-reconfig" \/ HasCommittedInCurrentTerm(s)

ProposeAddLearner(s, target) ==
    /\ CanProposeConfig(s)
    /\ target \in Server \ (ActiveVoters(s) \cup ActiveLearners(s))
    /\ ApplyConfigProposal(s, ActiveVoters(s), ActiveLearners(s) \cup {target}, target)

ProposePromoteVoter(s, target) ==
    /\ CanProposeConfig(s)
    /\ target \in ActiveLearners(s)
    /\ ApplyConfigProposal(s, ActiveVoters(s) \cup {target}, ActiveLearners(s) \ {target}, Nil)

ProposeRemoveVoter(s, target) ==
    /\ CanProposeConfig(s)
    /\ target \in ActiveVoters(s)
    /\ Cardinality(ActiveVoters(s)) > MinSafeVoters
    /\ ApplyConfigProposal(s, ActiveVoters(s) \ {target}, ActiveLearners(s), Nil)

----
\* Replication, Snapshots, Restarts, and Disk Loss.

SendAppend(s, p) ==
    /\ role[s] = Leader
    /\ phase[s] = Voter
    /\ p \in (ActiveVoters(s) \cup ActiveLearners(s)) \ {s}
    /\ LET ni == Max(1, nextIndex[s][p]) IN
       IF Snapshots /\ snapIdx[s] > 0 /\ ni <= snapIdx[s]
       THEN Send([mtype       |-> "IS",
                  mterm       |-> currentTerm[s],
                  msource     |-> s,
                  mdest       |-> p,
                  msnapshot   |-> Prefix(log[s], snapIdx[s]),
                  msnapConfig |-> snapConfig[s],
                  mconfigRef  |-> appendRound[s].configRef])
       ELSE LET prevIdx == ni - 1
                prevTerm == TermAt(s, prevIdx)
            IN /\ (ni <= Len(log[s]) \/ commitIndex[s] > matchIndex[s][p] \/ PreVote)
               /\ Send([mtype      |-> "AE",
                        mterm      |-> currentTerm[s],
                        msource    |-> s,
                        mdest      |-> p,
                        mprevIndex |-> prevIdx,
                        mprevTerm  |-> IF prevTerm = Absent THEN 0 ELSE prevTerm,
                        mentries   |-> IF ni <= Len(log[s]) THEN <<log[s][ni]>> ELSE <<>>,
                        mcommit    |-> commitIndex[s],
                        mconfigRef |-> appendRound[s].configRef])
    /\ UNCHANGED <<coreVars, roundVars, rebuildVars, configChanges, losses, ghostVars>>

CreateSnapshot(s) ==
    /\ Snapshots
    /\ commitIndex[s] > snapIdx[s]
    /\ snapIdx' = [snapIdx EXCEPT ![s] = commitIndex[s]]
    /\ snapConfig' = [snapConfig EXCEPT ![s] = ConfigAt(s, commitIndex[s])]
    /\ UNCHANGED <<currentTerm, votedFor, role, log, commitIndex, nextIndex, matchIndex,
                   contact, roundVars, rebuildVars, metaVars, ghostVars>>

\* Durable restart: term, vote, log, snapshot, commit, cAuth and rebuild marker
\* survive; volatile state resets. An unfinished rebuild resumes from Floor
\* with a fresh round ref (staling prior RQ/RR messages).
Restart(s) ==
    /\ Restarts
    /\ role' = [role EXCEPT ![s] = Follower]
    /\ nextIndex' = [nextIndex EXCEPT ![s] = Cleared]
    /\ matchIndex' = [matchIndex EXCEPT ![s] = Cleared]
    /\ contact' = [contact EXCEPT ![s] = Nil]
    /\ preVoteRound' = [preVoteRound EXCEPT ![s] = NoRound]
    /\ voteRound' = [voteRound EXCEPT ![s] = NoRound]
    /\ appendRound' = [appendRound EXCEPT ![s] = NoAppendRound]
    /\ phase' = [phase EXCEPT ![s] = IF @ = Voter THEN Voter ELSE Floor]
    /\ fence' = [fence EXCEPT ![s] = 0]
    /\ reporters' = [reporters EXCEPT ![s] = {}]
    /\ floorTerm' = [floorTerm EXCEPT ![s] = 0]
    /\ floorEmpty' = [floorEmpty EXCEPT ![s] = TRUE]
    /\ messages' = IF phase[s] = Voter THEN messages ELSE Staled(messages, s)
    /\ UNCHANGED <<currentTerm, votedFor, log, snapIdx, snapConfig, commitIndex, cAuth,
                   configChanges, losses, ghostVars>>

\* Total durable disk loss of s: s restarts empty in Floor phase with its
\* authoritative committed configuration C_auth and a fresh round ref.
DiskLoss(s) ==
    /\ losses < MaxDiskLosses
    /\ s \in LossCandidates
    /\ s \in CommittedVoters(s)
    /\ LET bootCAuth == IF s \in InitialVoters THEN InitialConfig ELSE CommittedConfig(s) IN
       /\ losses' = losses + 1
       /\ currentTerm' = [currentTerm EXCEPT ![s] = 0]
       /\ votedFor' = [votedFor EXCEPT ![s] = Nil]
       /\ role' = [role EXCEPT ![s] = Follower]
       /\ log' = [log EXCEPT ![s] = <<>>]
       /\ snapIdx' = [snapIdx EXCEPT ![s] = 0]
       /\ snapConfig' = [snapConfig EXCEPT ![s] = bootCAuth]
       /\ commitIndex' = [commitIndex EXCEPT ![s] = 0]
       /\ nextIndex' = [nextIndex EXCEPT ![s] = Cleared]
       /\ matchIndex' = [matchIndex EXCEPT ![s] = Cleared]
       /\ contact' = [contact EXCEPT ![s] = Nil]
       /\ preVoteRound' = [preVoteRound EXCEPT ![s] = NoRound]
       /\ voteRound' = [voteRound EXCEPT ![s] = NoRound]
       /\ appendRound' = [appendRound EXCEPT ![s] = NoAppendRound]
       /\ phase' = [phase EXCEPT ![s] = Floor]
       /\ fence' = [fence EXCEPT ![s] = 0]
       /\ reporters' = [reporters EXCEPT ![s] = {}]
       /\ floorTerm' = [floorTerm EXCEPT ![s] = 0]
       /\ floorEmpty' = [floorEmpty EXCEPT ![s] = TRUE]
       /\ cAuth' = [cAuth EXCEPT ![s] = bootCAuth]
       /\ messages' = Staled(messages, s)
       /\ UNCHANGED <<configChanges, ghostVars>>

\* Recovery query from a rebuilding member to every other voter in C_auth.
SendRecoveryQuery(s, p) ==
    /\ phase[s] # Voter
    /\ p \in cAuth[s].voters \ {s}
    /\ phase[s] = Fenced \/ p \notin reporters[s]
    /\ Send([mtype   |-> "RQ",
             mterm   |-> currentTerm[s],
             msource |-> s,
             mdest   |-> p,
             mstale  |-> FALSE])
    /\ UNCHANGED <<coreVars, roundVars, rebuildVars, configChanges, losses, ghostVars>>

\* Proven committed-removal proof for advancing C_auth past a removed voter v:
\* 1. Quorum proof: strict majority of current C_auth voters hold a committed
\*    config entry at epoch = cAuth[s].epoch + 1 removing v, OR
\* 2. Snapshot-boundary proof: a voter in C_auth holds a verified snapshot
\*    boundary whose committed config has epoch > cAuth[s].epoch without v.
HasQuorumRemovalProof(curAuth, v, nextCfg) ==
    /\ nextCfg.epoch = curAuth.epoch + 1
    /\ nextCfg.voters = curAuth.voters \ {v}
    /\ v \notin nextCfg.voters
    /\ \E Q \in SUBSET curAuth.voters :
        /\ IsQuorum(Q, curAuth.voters)
        /\ \A p \in Q :
            \E i \in 1..commitIndex[p] :
                /\ log[p][i].isConfig
                /\ log[p][i].epoch = nextCfg.epoch
                /\ log[p][i].voters = nextCfg.voters
                /\ log[p][i].learners = nextCfg.learners
                /\ log[p][i].ref = nextCfg.ref

HasSnapshotRemovalProof(curAuth, v, nextCfg) ==
    /\ nextCfg.epoch > curAuth.epoch
    /\ v \notin nextCfg.voters
    /\ \E p \in curAuth.voters :
        /\ snapIdx[p] > 0
        /\ snapConfig[p] = nextCfg

AdvanceCAuth(s, v) ==
    /\ phase[s] = Floor
    /\ v \in cAuth[s].voters \ {s}
    /\ \E nextCfg \in committedConfigs :
        /\ s \in nextCfg.voters
        /\ \/ HasQuorumRemovalProof(cAuth[s], v, nextCfg)
           \/ HasSnapshotRemovalProof(cAuth[s], v, nextCfg)
        /\ cAuth' = [cAuth EXCEPT ![s] = nextCfg]
        /\ snapConfig' = [snapConfig EXCEPT ![s] = nextCfg]
        /\ reporters' = [reporters EXCEPT ![s] = @ \cap (nextCfg.voters \ {s})]
    /\ UNCHANGED <<currentTerm, votedFor, role, log, snapIdx, commitIndex,
                   nextIndex, matchIndex, contact, roundVars, phase, fence,
                   floorTerm, floorEmpty, metaVars, ghostVars>>

\* Floor readiness: every other voter in C_auth reported (or in Mutant 3,
\* a strict subset floor omitting a voter without proven committed removal).
FloorReady(s) ==
    LET required == cAuth[s].voters \ {s} IN
    IF DynamicMutation = "subset-floor-without-proof"
    THEN /\ reporters[s] \subseteq required
         /\ Cardinality(reporters[s]) >= Max(1, Cardinality(required) - 1)
    ELSE reporters[s] = required

\* Complete Floor phase:
\* - All-empty bootstrap branch: admit as Voter immediately (keep own term if
\*   floorTerm = 0, else move durably with no vote to max(own, floor) + 1).
\* - Nonempty history branch: move durably with no vote to strictly higher
\*   fence_term = max(own, floor) + 1 and enter Fenced (in Mutant 4, uses equal
\*   term max(own, floor) instead of + 1).
CompleteFloor(s) ==
    /\ phase[s] = Floor
    /\ FloorReady(s)
    /\ LET fresh == floorEmpty[s]
           rawMax == Max(floorTerm[s], currentTerm[s])
           f == IF fresh /\ floorTerm[s] = 0 THEN currentTerm[s]
                ELSE IF ~fresh /\ DynamicMutation = "equal-term-no-fence-commit" THEN rawMax
                ELSE rawMax + 1
       IN /\ f <= MaxTerm
          /\ currentTerm' = [currentTerm EXCEPT ![s] = f]
          /\ votedFor' = [votedFor EXCEPT ![s] = IF fresh /\ f = currentTerm[s] THEN @ ELSE Nil]
          /\ phase' = [phase EXCEPT ![s] = IF fresh THEN Voter ELSE Fenced]
          /\ fence' = [fence EXCEPT ![s] = IF fresh THEN 0 ELSE f]
    /\ reporters' = [reporters EXCEPT ![s] = {}]
    /\ floorTerm' = [floorTerm EXCEPT ![s] = 0]
    /\ floorEmpty' = [floorEmpty EXCEPT ![s] = TRUE]
    /\ UNCHANGED <<role, log, snapIdx, snapConfig, commitIndex, nextIndex, matchIndex,
                   contact, roundVars, cAuth, metaVars, ghostVars>>

\* Admit Fenced member back to Voter only once commitIndex covers an entry of
\* term >= fence[s] (bypassed in Mutant 4).
Admit(s) ==
    /\ phase[s] = Fenced
    /\ \/ DynamicMutation = "equal-term-no-fence-commit"
       \/ \E i \in 1..commitIndex[s] : log[s][i].term >= fence[s]
    /\ phase' = [phase EXCEPT ![s] = Voter]
    /\ fence' = [fence EXCEPT ![s] = 0]
    /\ UNCHANGED <<coreVars, roundVars, reporters, floorTerm, floorEmpty, cAuth,
                   metaVars, ghostVars>>

DropMessage(m) ==
    /\ m \in messages
    /\ messages' = messages \ {m}
    /\ UNCHANGED <<coreVars, roundVars, rebuildVars, configChanges, losses, ghostVars>>

----
\* Message handlers.

Higher(s, m) == m.mterm > currentTerm[s]
Term1(s, m) == Max(currentTerm[s], m.mterm)
Voted1(s, m) == IF Higher(s, m) THEN Nil ELSE votedFor[s]
Role1(s, m) == IF Higher(s, m) THEN Follower ELSE role[s]
Next1(s, m) == IF Higher(s, m) THEN Cleared ELSE nextIndex[s]
Match1(s, m) == IF Higher(s, m) THEN Cleared ELSE matchIndex[s]
Contact1(s, m) == IF Higher(s, m) THEN Nil ELSE contact[s]
PreVote1(s, m) == IF Higher(s, m) THEN NoRound ELSE preVoteRound[s]
Vote1(s, m) == IF Higher(s, m) THEN NoRound ELSE voteRound[s]
Append1(s, m) == IF Higher(s, m) THEN NoAppendRound ELSE appendRound[s]

ObserveOnly(s, m) ==
    /\ currentTerm' = [currentTerm EXCEPT ![s] = Term1(s, m)]
    /\ votedFor' = [votedFor EXCEPT ![s] = Voted1(s, m)]
    /\ role' = [role EXCEPT ![s] = Role1(s, m)]
    /\ nextIndex' = [nextIndex EXCEPT ![s] = Next1(s, m)]
    /\ matchIndex' = [matchIndex EXCEPT ![s] = Match1(s, m)]
    /\ contact' = [contact EXCEPT ![s] = Contact1(s, m)]
    /\ preVoteRound' = [preVoteRound EXCEPT ![s] = PreVote1(s, m)]
    /\ voteRound' = [voteRound EXCEPT ![s] = Vote1(s, m)]
    /\ appendRound' = [appendRound EXCEPT ![s] = Append1(s, m)]

StepDownVoting(s, m, vote, heard, cancelPreVote) ==
    /\ currentTerm' = [currentTerm EXCEPT ![s] = Term1(s, m)]
    /\ votedFor' = [votedFor EXCEPT ![s] = vote]
    /\ role' = [role EXCEPT ![s] = Follower]
    /\ nextIndex' = [nextIndex EXCEPT ![s] = Cleared]
    /\ matchIndex' = [matchIndex EXCEPT ![s] = Cleared]
    /\ contact' = [contact EXCEPT ![s] = heard]
    /\ preVoteRound' = IF cancelPreVote THEN [preVoteRound EXCEPT ![s] = NoRound] ELSE preVoteRound
    /\ voteRound' = [voteRound EXCEPT ![s] = NoRound]
    /\ appendRound' = [appendRound EXCEPT ![s] = NoAppendRound]

UpToDate(s, m) ==
    \/ m.mlastTerm > LastTerm(s)
    \/ m.mlastTerm = LastTerm(s) /\ m.mlastIndex >= LastIndex(s)

HandlePreVote(s, m) ==
    /\ PreVote
    /\ LET fresh == \/ role[s] = Leader
                    \/ role[s] = Follower /\ contact[s] \notin {Nil, m.msource}
           voteFree == /\ m.mterm >= currentTerm[s]
                       /\ m.mterm = currentTerm[s] => votedFor[s] \in {Nil, m.msource}
           granted == /\ phase[s] = Voter
                      /\ s \in ActiveVoters(s)
                      /\ voteFree
                      /\ UpToDate(s, m)
                      /\ ~fresh
       IN /\ messages' = Put(Base(m), [mtype      |-> "PVR",
                                       mterm      |-> m.mterm,
                                       msource    |-> s,
                                       mdest      |-> m.msource,
                                       mgranted   |-> granted,
                                       mconfigRef |-> m.mconfigRef])
          /\ UNCHANGED <<coreVars, roundVars, rebuildVars, configChanges, losses, ghostVars>>

HandlePreVoteResponse(s, m) ==
    /\ PreVote
    /\ messages' = Base(m)
    /\ LET r == preVoteRound[s]
           refOk == DynamicMutation = "stale-quorum-credit"
                    \/ (m.mconfigRef = r.configRef /\ r.configRef = ActiveRef(s) /\ m.msource \in ActiveVoters(s))
           grants == r.grants \cup {m.msource}
       IN IF phase[s] # Voter \/ ~r.active \/ m.mterm # r.term \/ ~m.mgranted \/ ~refOk
          THEN UNCHANGED <<coreVars, roundVars>>
          ELSE IF Cardinality(grants) >= QuorumSize(ActiveVoters(s))
               /\ (DynamicMutation = "stale-quorum-credit" \/ grants \subseteq ActiveVoters(s))
          THEN BeginElection(s) /\ UNCHANGED <<log, snapIdx, snapConfig, commitIndex>>
          ELSE /\ preVoteRound' = [preVoteRound EXCEPT ![s].grants = grants]
               /\ UNCHANGED <<coreVars, voteRound, appendRound>>
    /\ UNCHANGED <<rebuildVars, configChanges, losses, ghostVars>>

HandleRequestVote(s, m) ==
    LET t == Term1(s, m)
        granted == /\ phase[s] = Voter
                   /\ s \in ActiveVoters(s)
                   /\ m.mterm >= t
                   /\ Voted1(s, m) \in {Nil, m.msource}
                   /\ UpToDate(s, m)
    IN /\ IF granted
          THEN StepDownVoting(s, m, m.msource, Nil, TRUE)
          ELSE ObserveOnly(s, m)
       /\ messages' = Put(Base(m), [mtype      |-> "RVR",
                                    mterm      |-> t,
                                    msource    |-> s,
                                    mdest      |-> m.msource,
                                    mgranted   |-> granted,
                                    mconfigRef |-> m.mconfigRef])
       /\ UNCHANGED <<log, snapIdx, snapConfig, commitIndex, rebuildVars, configChanges, losses, ghostVars>>

HandleVoteResponse(s, m) ==
    LET t == Term1(s, m)
        r == Vote1(s, m)
        refOk == DynamicMutation = "stale-quorum-credit"
                 \/ (m.mconfigRef = r.configRef /\ r.configRef = ActiveRef(s) /\ m.msource \in ActiveVoters(s))
        grants == IF m.mgranted /\ refOk THEN r.grants \cup {m.msource} ELSE r.grants
    IN /\ messages' = Base(m)
       /\ IF phase[s] # Voter \/ m.mterm < t \/ Role1(s, m) # Candidate \/ ~r.active
          THEN /\ ObserveOnly(s, m)
               /\ UNCHANGED log
          ELSE IF Cardinality(grants) >= QuorumSize(ActiveVoters(s))
               /\ (DynamicMutation = "stale-quorum-credit" \/ grants \subseteq ActiveVoters(s))
          THEN /\ currentTerm' = [currentTerm EXCEPT ![s] = t]
               /\ votedFor' = [votedFor EXCEPT ![s] = Voted1(s, m)]
               /\ role' = [role EXCEPT ![s] = Leader]
               /\ voteRound' = [voteRound EXCEPT ![s] = NoRound]
               /\ preVoteRound' = [preVoteRound EXCEPT ![s] = NoRound]
               /\ appendRound' = [appendRound EXCEPT ![s] =
                      [configRef |-> ActiveRef(s), acked |-> Cleared]]
               /\ nextIndex' = [nextIndex EXCEPT ![s] =
                      [p \in Server |-> IF p = s THEN 0 ELSE LastIndex(s) + 1]]
               /\ matchIndex' = [matchIndex EXCEPT ![s] = Cleared]
               /\ log' = [log EXCEPT ![s] =
                      IF Len(@) < MaxLogLen THEN Append(@, DataEntry(t)) ELSE @]
               /\ UNCHANGED contact
          ELSE /\ voteRound' = [voteRound EXCEPT ![s] = [r EXCEPT !.grants = grants]]
               /\ UNCHANGED <<currentTerm, votedFor, role, nextIndex, matchIndex, contact,
                              preVoteRound, appendRound, log>>
       /\ UNCHANGED <<snapIdx, snapConfig, commitIndex, rebuildVars, configChanges, losses, ghostVars>>

AppendFailure(s, m, t) ==
    [mtype          |-> "AER",
     mterm          |-> t,
     msource        |-> s,
     mdest          |-> m.msource,
     msuccess       |-> FALSE,
     mprevIndex     |-> m.mprevIndex,
     mmatchIndex    |-> LastIndex(s),
     mconflictIndex |-> LastIndex(s) + 1,
     mconfigRef     |-> m.mconfigRef]

HandleAppendEntries(s, m) ==
    LET t == Term1(s, m) IN
    IF phase[s] = Floor \/ m.mterm < t
    THEN /\ ObserveOnly(s, m)
         /\ messages' = IF phase[s] = Floor THEN Base(m) ELSE Put(Base(m), AppendFailure(s, m, t))
         /\ UNCHANGED <<log, snapIdx, snapConfig, commitIndex, rebuildVars, configChanges, losses, ghostVars>>
    ELSE
      /\ Role1(s, m) # Leader
      /\ IF TermAt(s, m.mprevIndex) # m.mprevTerm
         THEN /\ StepDownVoting(s, m, Voted1(s, m), IF PreVote THEN m.msource ELSE Nil, TRUE)
              /\ messages' = Put(Base(m), AppendFailure(s, m, t))
              /\ UNCHANGED <<log, snapIdx, snapConfig, commitIndex, rebuildVars, configChanges, losses, ghostVars>>
         ELSE
           LET entries == m.mentries
               n == Len(entries)
               changes == {k \in 1..n : RetainedEntry(s, m.mprevIndex + k) # entries[k]}
               first == IF changes = {} THEN 0
                        ELSE CHOOSE k \in changes : \A j \in changes : k <= j
               newLog == IF first = 0 THEN log[s]
                         ELSE Prefix(log[s], m.mprevIndex + first - 1)
                              \o [k \in 1..(n - first + 1) |-> entries[first + k - 1]]
               ack == m.mprevIndex + n
               newCommit == Max(commitIndex[s], Min(Min(m.mcommit, ack), Len(newLog)))
               oldRef == ActiveRef(s)
               newRef == ConfigFromLog(snapConfig[s], snapIdx[s], newLog, Len(newLog)).ref
               cancelPreVote == DynamicMutation # "stale-quorum-credit" \/ newRef = oldRef
           IN /\ first = 0 \/ m.mprevIndex + first > commitIndex[s]
              /\ StepDownVoting(s, m, Voted1(s, m), IF PreVote THEN m.msource ELSE Nil, cancelPreVote)
              /\ log' = [log EXCEPT ![s] = newLog]
              /\ commitIndex' = [commitIndex EXCEPT ![s] = newCommit]
              /\ applied' = applied \cup {<<i, newLog[i]>> : i \in (commitIndex[s] + 1)..newCommit}
              /\ messages' = Put(Base(m),
                     [mtype          |-> "AER",
                      mterm          |-> t,
                      msource        |-> s,
                      mdest          |-> m.msource,
                      msuccess       |-> TRUE,
                      mprevIndex     |-> m.mprevIndex,
                      mmatchIndex    |-> ack,
                      mconflictIndex |-> Len(newLog) + 1,
                      mconfigRef     |-> m.mconfigRef])
              /\ UNCHANGED <<snapIdx, snapConfig, rebuildVars, configChanges, losses,
                             committed, committedConfigs>>

\* Commit index calculation over the active configuration's voters.
QuorumIndex(s, acked) ==
    LET voters == ActiveVoters(s)
        mf(v) == IF v = s THEN LastIndex(s) ELSE acked[v]
        ok(n) == /\ TermAt(s, n) = currentTerm[s]
                 /\ Cardinality({v \in voters : mf(v) >= n}) >= QuorumSize(voters)
        candidates == {n \in (commitIndex[s] + 1)..LastIndex(s) : ok(n)}
    IN IF candidates = {} THEN commitIndex[s]
       ELSE CHOOSE n \in candidates : \A k \in candidates : k <= n

HandleAppendResponse(s, m) ==
    LET t == Term1(s, m)
        src == m.msource
    IN
    IF phase[s] # Voter \/ m.mterm < t \/ Role1(s, m) # Leader
    THEN /\ ObserveOnly(s, m)
         /\ messages' = Base(m)
         /\ UNCHANGED <<log, snapIdx, snapConfig, commitIndex, rebuildVars, configChanges, losses, ghostVars>>
    ELSE IF m.msuccess
    THEN
      /\ m.mmatchIndex >= m.mprevIndex /\ m.mmatchIndex <= LastIndex(s)
      /\ messages' = Base(m)
      /\ LET newMatch == IF m.mmatchIndex > matchIndex[s][src] THEN m.mmatchIndex ELSE matchIndex[s][src]
             refOk == DynamicMutation = "stale-quorum-credit"
                      \/ (m.mconfigRef = appendRound[s].configRef
                          /\ appendRound[s].configRef = ActiveRef(s)
                          /\ src \in ActiveVoters(s))
             newAcked == IF refOk /\ m.mmatchIndex > appendRound[s].acked[src]
                         THEN [appendRound[s].acked EXCEPT ![src] = m.mmatchIndex]
                         ELSE appendRound[s].acked
             n == QuorumIndex(s, newAcked)
             \* Removed leader steps down once the entry removing it commits.
             stepDown == s \notin ActiveVoters(s) /\ n >= LastConfigIndex(s)
             newlyCommittedConfigs ==
                 {[voters |-> log[s][i].voters, learners |-> log[s][i].learners,
                   epoch |-> log[s][i].epoch, ref |-> log[s][i].ref] :
                  i \in {j \in (commitIndex[s] + 1)..n : log[s][j].isConfig}}
         IN /\ commitIndex' = [commitIndex EXCEPT ![s] = n]
            /\ committed' = committed \cup
                   {<<i, log[s][i], currentTerm[s]>> : i \in (commitIndex[s] + 1)..n}
            /\ applied' = applied \cup
                   {<<i, log[s][i]>> : i \in (commitIndex[s] + 1)..n}
            /\ committedConfigs' = committedConfigs \cup newlyCommittedConfigs
            /\ IF stepDown
               THEN /\ role' = [role EXCEPT ![s] = Follower]
                    /\ nextIndex' = [nextIndex EXCEPT ![s] = Cleared]
                    /\ matchIndex' = [matchIndex EXCEPT ![s] = Cleared]
                    /\ appendRound' = [appendRound EXCEPT ![s] = NoAppendRound]
               ELSE /\ role' = role
                    /\ nextIndex' = [nextIndex EXCEPT ![s][src] = newMatch + 1]
                    /\ matchIndex' = [matchIndex EXCEPT ![s][src] = newMatch]
                    /\ appendRound' = [appendRound EXCEPT ![s].acked = newAcked]
            /\ UNCHANGED <<currentTerm, votedFor, contact, log, snapIdx, snapConfig,
                           preVoteRound, voteRound, rebuildVars, configChanges, losses>>
    ELSE
      LET localNext == nextIndex[s][src]
          decremented == Max(localNext - 1, 1)
          retry == Max(1, Min(m.mconflictIndex, decremented))
      IN /\ messages' = Base(m)
         /\ IF m.mprevIndex + 1 # localNext
            THEN UNCHANGED <<coreVars, roundVars, rebuildVars, configChanges, losses, ghostVars>>
            ELSE /\ nextIndex' = [nextIndex EXCEPT ![s][src] = retry]
                 /\ UNCHANGED <<currentTerm, votedFor, role, log, snapIdx, snapConfig, commitIndex,
                                matchIndex, contact, roundVars, rebuildVars, configChanges, losses, ghostVars>>

\* Snapshot installation preserving any matching retained log suffix (including
\* suffix config entries!) and cancelling stale quorum rounds on config change.
HandleInstallSnapshot(s, m) ==
    /\ Snapshots
    /\ LET t == Term1(s, m)
           snap == m.msnapshot
           idx == Len(snap)
       IN
       IF phase[s] = Floor \/ m.mterm < t
       THEN /\ ObserveOnly(s, m)
            /\ messages' = IF phase[s] = Floor THEN Base(m)
                           ELSE Put(Base(m), [mtype      |-> "ISR",
                                              mterm      |-> t,
                                              msource    |-> s,
                                              mdest      |-> m.msource,
                                              msnapIndex |-> idx,
                                              maccepted  |-> FALSE,
                                              mconfigRef |-> m.mconfigRef])
            /\ UNCHANGED <<log, snapIdx, snapConfig, commitIndex, rebuildVars, configChanges, losses, ghostVars>>
       ELSE
         /\ snap[idx].term <= t
         /\ Role1(s, m) # Leader
         /\ LET matching == TermAt(s, idx) = snap[idx].term
                newLog == IF idx > commitIndex[s]
                          THEN (IF matching THEN snap \o SubSeq(log[s], idx + 1, Len(log[s])) ELSE snap)
                          ELSE log[s]
                newSnapIdx == IF idx > commitIndex[s] THEN idx ELSE snapIdx[s]
                newSnapCfg == IF idx > commitIndex[s] THEN m.msnapConfig ELSE snapConfig[s]
                newCommit == IF idx > commitIndex[s] THEN idx ELSE commitIndex[s]
                oldRef == ActiveRef(s)
                newRef == ConfigFromLog(newSnapCfg, newSnapIdx, newLog, Len(newLog)).ref
                cancelPreVote == DynamicMutation # "stale-quorum-credit" \/ newRef = oldRef
            IN /\ StepDownVoting(s, m, Voted1(s, m), IF PreVote THEN m.msource ELSE Nil, cancelPreVote)
               /\ log' = [log EXCEPT ![s] = newLog]
               /\ snapIdx' = [snapIdx EXCEPT ![s] = newSnapIdx]
               /\ snapConfig' = [snapConfig EXCEPT ![s] = newSnapCfg]
               /\ commitIndex' = [commitIndex EXCEPT ![s] = newCommit]
               /\ applied' = IF idx > commitIndex[s]
                             THEN applied \cup {<<i, snap[i]>> : i \in 1..idx}
                             ELSE applied
               /\ messages' = Put(Base(m), [mtype      |-> "ISR",
                                            mterm      |-> t,
                                            msource    |-> s,
                                            mdest      |-> m.msource,
                                            msnapIndex |-> idx,
                                            maccepted  |-> TRUE,
                                            mconfigRef |-> m.mconfigRef])
               /\ UNCHANGED <<rebuildVars, configChanges, losses, committed, committedConfigs>>

HandleSnapshotResponse(s, m) ==
    /\ Snapshots
    /\ LET t == Term1(s, m)
           src == m.msource
       IN /\ messages' = Base(m)
          /\ IF phase[s] # Voter \/ m.mterm < t \/ Role1(s, m) # Leader \/ ~m.maccepted
                \/ m.msnapIndex # snapIdx[s] \/ m.msnapIndex < matchIndex[s][src]
             THEN ObserveOnly(s, m)
             ELSE /\ matchIndex' = [matchIndex EXCEPT ![s][src] = m.msnapIndex]
                  /\ nextIndex' = [nextIndex EXCEPT ![s][src] = m.msnapIndex + 1]
                  /\ UNCHANGED <<currentTerm, votedFor, role, contact, roundVars>>
          /\ UNCHANGED <<log, snapIdx, snapConfig, commitIndex, rebuildVars, configChanges, losses, ghostVars>>

HandleRecoveryQuery(s, m) ==
    /\ ObserveOnly(s, m)
    /\ messages' = Put(Base(m), [mtype        |-> "RR",
                                 mterm        |-> Term1(s, m),
                                 msource      |-> s,
                                 mdest        |-> m.msource,
                                 mstale       |-> m.mstale,
                                 mhasEntries  |-> Len(log[s]) > snapIdx[s],
                                 mhasSnapshot |-> snapIdx[s] > 0])
    /\ UNCHANGED <<log, snapIdx, snapConfig, commitIndex, rebuildVars, configChanges, losses, ghostVars>>

HandleRecoveryReport(s, m) ==
    /\ ObserveOnly(s, m)
    /\ messages' = Base(m)
    /\ IF phase[s] = Floor /\ ~m.mstale /\ m.msource \in cAuth[s].voters \ {s}
       THEN /\ reporters' = [reporters EXCEPT ![s] = @ \cup {m.msource}]
            /\ floorTerm' = [floorTerm EXCEPT ![s] = Max(@, m.mterm)]
            /\ floorEmpty' = [floorEmpty EXCEPT ![s] = @ /\ ~m.mhasEntries /\ ~m.mhasSnapshot]
            /\ UNCHANGED <<phase, fence, cAuth>>
       ELSE UNCHANGED rebuildVars
    /\ UNCHANGED <<log, snapIdx, snapConfig, commitIndex, configChanges, losses, ghostVars>>

Receive(m) ==
    CASE m.mtype = "PV"  -> HandlePreVote(m.mdest, m)
      [] m.mtype = "PVR" -> HandlePreVoteResponse(m.mdest, m)
      [] m.mtype = "RV"  -> HandleRequestVote(m.mdest, m)
      [] m.mtype = "RVR" -> HandleVoteResponse(m.mdest, m)
      [] m.mtype = "AE"  -> HandleAppendEntries(m.mdest, m)
      [] m.mtype = "AER" -> HandleAppendResponse(m.mdest, m)
      [] m.mtype = "IS"  -> HandleInstallSnapshot(m.mdest, m)
      [] m.mtype = "ISR" -> HandleSnapshotResponse(m.mdest, m)
      [] m.mtype = "RQ"  -> HandleRecoveryQuery(m.mdest, m)
      [] m.mtype = "RR"  -> HandleRecoveryReport(m.mdest, m)

----
Next ==
    \/ \E s \in Server :
        \/ Timeout(s)
        \/ PreVote /\ LapseContact(s)
        \/ Snapshots /\ CreateSnapshot(s)
        \/ Restarts /\ Restart(s)
        \/ MaxDiskLosses > 0 /\ DiskLoss(s)
        \/ phase[s] = Floor /\ CompleteFloor(s)
        \/ phase[s] = Fenced /\ Admit(s)
        \/ role[s] = Leader /\
            (ClientRequest(s) \/ \E p \in Server :
                ProposeAddLearner(s, p) \/ ProposePromoteVoter(s, p)
                \/ ProposeRemoveVoter(s, p) \/ SendAppend(s, p))
        \/ PreVote /\ preVoteRound[s].active /\ \E p \in Server : SendPreVote(s, p)
        \/ role[s] = Candidate /\ \E p \in Server : SendRequestVote(s, p)
        \/ phase[s] # Voter /\ \E p \in Server : SendRecoveryQuery(s, p)
        \/ phase[s] = Floor /\ \E p \in Server : AdvanceCAuth(s, p)
    \/ \E m \in messages :
        \/ DropMessage(m)
        \/ Receive(m)

Spec == Init /\ [][Next]_vars

\* Symmetry sets for TLC state-space reduction.
SymmetryInitial == Permutations(InitialVoters)
SymmetryAll == Permutations(Server)
SymmetryNoLoss == Permutations(Server \ LossCandidates)

----
\* Structural and Safety Invariants.

TypeOK ==
    /\ currentTerm \in [Server -> 0..MaxTerm]
    /\ votedFor \in [Server -> Server \cup {Nil}]
    /\ role \in [Server -> {Follower, Candidate, Leader}]
    /\ snapIdx \in [Server -> 0..MaxLogLen]
    /\ commitIndex \in [Server -> 0..MaxLogLen]
    /\ \A s \in Server :
        /\ Len(log[s]) <= MaxLogLen
        /\ snapIdx[s] <= commitIndex[s]
        /\ commitIndex[s] <= Len(log[s])
    /\ phase \in [Server -> {Voter, Floor, Fenced}]
    /\ fence \in [Server -> 0..MaxTerm]
    /\ reporters \in [Server -> SUBSET Server]
    /\ floorTerm \in [Server -> 0..MaxTerm]
    /\ floorEmpty \in [Server -> BOOLEAN]
    /\ configChanges \in 0..MaxConfigChanges
    /\ losses \in 0..MaxDiskLosses
    /\ Cardinality(messages) <= MaxInFlight

\* 1. ElectionSafety: at most one leader per term.
ElectionSafety ==
    \A s, t \in Server :
        role[s] = Leader /\ role[t] = Leader /\ currentTerm[s] = currentTerm[t] => s = t

\* 2. LogMatching: logs that agree on term at index i agree on the full prefix
\*    (terms AND configuration payloads) through i.
LogMatching ==
    \A s, t \in Server :
        \A i \in 1..Min(Len(log[s]), Len(log[t])) :
            log[s][i].term = log[t][i].term => Prefix(log[s], i) = Prefix(log[t], i)

\* 3. LeaderCompleteness: every entry committed in a term <= a leader's term is
\*    present in that leader's log at the same index with the exact same payload.
LeaderCompleteness ==
    \A s \in Server : role[s] = Leader =>
        \A e \in committed : e[3] <= currentTerm[s] =>
            e[1] <= Len(log[s]) /\ log[s][e[1]] = e[2]

\* StateMachineSafety: no two replicas ever apply conflicting entries at an index.
StateMachineSafety ==
    \A a, b \in applied : a[1] = b[1] => a[2] = b[2]

\* 4. AtMostOneUncommittedConfig: at most one configuration entry exists above
\*    commitIndex on every replica, and every retained suffix config entry
\*    either matches a bootstrap C_auth boundary at snapIdx = 0 (epoch <=
\*    snapConfig.epoch, matching `verify_bootstrap_suffix_entry`) or is a valid
\*    single-server §4.1 step over the immediately preceding config.
AtMostOneUncommittedConfig ==
    \A s \in Server :
        /\ Cardinality({i \in (commitIndex[s] + 1)..Len(log[s]) : log[s][i].isConfig}) <= 1
        /\ \A i \in (snapIdx[s] + 1)..Len(log[s]) :
            log[s][i].isConfig =>
                LET entryCfg == [voters |-> log[s][i].voters, learners |-> log[s][i].learners,
                                 epoch |-> log[s][i].epoch, ref |-> log[s][i].ref]
                IN IF entryCfg.epoch <= snapConfig[s].epoch
                   THEN /\ entryCfg \in committedConfigs
                        /\ entryCfg.epoch = snapConfig[s].epoch => entryCfg = snapConfig[s]
                   ELSE IsSingleServerStep(
                            ConfigFromLog(snapConfig[s], snapIdx[s], log[s], i - 1),
                            entryCfg)

\* 5. ConfigBoundQuorumSafety: every active PreVote, RequestVote, and
\*    AppendCommit round binds the replica's current active config_ref and holds
\*    zero stale quorum credit from non-voters or superseded configurations.
ConfigBoundQuorumSafety ==
    \A s \in Server :
        /\ preVoteRound[s].active =>
            /\ preVoteRound[s].configRef = ActiveRef(s)
            /\ preVoteRound[s].grants \subseteq ActiveVoters(s)
        /\ voteRound[s].active =>
            /\ voteRound[s].configRef = ActiveRef(s)
            /\ voteRound[s].grants \subseteq ActiveVoters(s)
        /\ role[s] = Leader =>
            /\ appendRound[s].configRef = ActiveRef(s)
            /\ \A p \in Server : appendRound[s].acked[p] > 0 => p \in ActiveVoters(s)

\* 6. DiskLossFenceSafety:
\*    - A rebuilding member (Floor or Fenced) never leads, never holds an active
\*      vote or pre-vote round, and has a valid committed C_auth.
\*    - A Fenced member holds a positive fence term <= currentTerm, and has
\*      granted no vote while in its fence term itself.
DiskLossFenceSafety ==
    \A s \in Server :
        /\ cAuth[s] \in committedConfigs
        /\ phase[s] # Voter =>
            /\ role[s] # Leader
            /\ ~voteRound[s].active
            /\ ~preVoteRound[s].active
        /\ phase[s] = Fenced =>
            /\ fence[s] >= 1
            /\ currentTerm[s] >= fence[s]
            /\ currentTerm[s] = fence[s] => votedFor[s] = Nil

\* Snapshot + retained-suffix consistency: every replica's snapshot boundary
\* config is a committed config, and voters/learners remain disjoint.
SnapshotSuffixConsistency ==
    \A s \in Server :
        /\ snapConfig[s] \in committedConfigs
        /\ ActiveVoters(s) \cap ActiveLearners(s) = {}
        /\ Cardinality(ActiveVoters(s)) >= MinSafeVoters
====
