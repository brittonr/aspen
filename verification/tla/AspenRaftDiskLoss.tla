---- MODULE AspenRaftDiskLoss ----
\* Empty starts, disk loss of one static voter and the rebuild protocol, over
\* the production Raft design model AspenRaft.tla (every protocol action is
\* reused unchanged).
\*
\* A member whose Raft state is empty at start, a fresh cohort's first start
\* included, is in the rebuild protocol of
\* crates/molten-raft-core/src/transition/diskloss/; no empty start makes an
\* ordinary voter. A member may lose every durable byte (term, vote, log,
\* snapshot, commit) while the network keeps whatever its old incarnation sent
\* or was sent, and restarts empty, so in the rebuild:
\*   Floor:  it grants no vote or pre-vote, opens no pre-vote round, starts no
\*           election and acknowledges nothing; it
\*           queries peers until it holds a post-loss report from every other
\*           voter, and takes the highest reported term as its floor. Every
\*           member, rebuilding or not, answers a query with its term and
\*           whether its log is empty.
\*   Fresh:  when every report shows an empty log, nothing was ever committed
\*           with its lost acknowledgements, so it is a voter at once: in its
\*           own term when the floor is 0 (no peer ever left term 0, so its
\*           lost incarnation voted for no one), else at max(floor, term) + 1
\*           with no vote.
\*   Fenced: otherwise it durably moves to the fence term max(floor, term) + 1
\*           with no vote and follows leaders of that term or later as an
\*           ordinary follower (appends, snapshots and read probes), still
\*           granting no vote or pre-vote and starting no election.
\*   Voter:  once its commit index covers an entry of a term at or above the
\*           fence, it is an ordinary voter again.
\* A restart before admission returns it to Floor with its durable term and
\* log. Election Safety, Log Matching, Leader Completeness and State Machine
\* Safety (history-based ghosts) stay checked invariants of AspenRaft.tla;
\* RebuildCanFinish is the deadlock-freedom invariant of the declared failure
\* model. With PreVote = FALSE (every disk-loss configuration) no pre-vote
\* state ever moves (PreVoteOffIsInert); docs/raft-tla.md gives the projection
\* argument that carries the results to the code with pre-vote. Finite-model
\* evidence only; not a proof of the Rust code.
\* r[impl molten.consensus.disk_loss_rebuild_model]
EXTENDS AspenRaft

CONSTANTS
    MaxDiskLosses,     \* members that may lose all durable state (model bound)
    LossCandidates,    \* the members that may lose it (a symmetry reduction)
    FreshStart,        \* whether the cohort starts empty (else: from settled voters)
    RecoveryMutation   \* "none" or one seeded rebuild bug, see RecoveryMutations

\* Each mutation removes exactly one guard of the rebuild protocol.
RecoveryMutations == {
    "none",
    \* an empty member starts as an ordinary voter: it votes and acknowledges
    \* at once (the naive restart the automatic rebuild replaces)
    "naive-restart",
    \* admission at the fence, before a fence-term commit covers its log
    "vote-before-catch-up",
    \* the floor from N - Q + 1 reports (a set meeting every majority that
    \* holds the member) instead of from every other voter
    "majority-floor"
}

ASSUME /\ MaxDiskLosses \in Nat
       /\ LossCandidates \subseteq Server
       /\ FreshStart \in BOOLEAN
       /\ RecoveryMutation \in RecoveryMutations

VARIABLES
    phase,       \* durable rebuild marker with its volatile phase
    fence,       \* the fence term of a Fenced member, else 0
    reporters,   \* peers whose report reached a Floor member in this phase
    floorTerm,   \* the highest term among those reports
    floorEmpty,  \* whether every one of those reports showed an empty log
    losses,      \* disk losses so far
    outOfModel   \* ghost: a loss struck while another member was not a voter

rebuildVars == <<phase, fence, reporters, floorTerm, floorEmpty, losses, outOfModel>>
varsDL == <<vars, rebuildVars>>

Voter == "voter"
Floor == "floor"
Fenced == "fenced"

\* The phase of a member that starts with no Raft state.
EmptyStartPhase == IF RecoveryMutation = "naive-restart" THEN Voter ELSE Floor

\* The peers whose post-loss reports bound every term the lost incarnation
\* acted in: every other voter (or, seeded, any N - Q + 1 of them).
FloorReady(s) ==
    IF RecoveryMutation = "majority-floor"
    THEN Cardinality(reporters[s]) >= Cardinality(Server) - QuorumCount + 1
    ELSE reporters[s] = Server \ {s}

TypeOKDL ==
    /\ TypeOK
    /\ phase \in [Server -> {Voter, Floor, Fenced}]
    /\ fence \in [Server -> 0..MaxTerm]
    /\ reporters \in [Server -> SUBSET Server]
    /\ floorTerm \in [Server -> 0..MaxTerm]
    /\ floorEmpty \in [Server -> BOOLEAN]
    /\ losses \in 0..MaxDiskLosses
    /\ outOfModel \in BOOLEAN

InitDL ==
    /\ Init
    /\ phase = [s \in Server |-> IF FreshStart THEN EmptyStartPhase ELSE Voter]
    /\ fence = [s \in Server |-> 0]
    /\ reporters = [s \in Server |-> {}]
    /\ floorTerm = [s \in Server |-> 0]
    /\ floorEmpty = [s \in Server |-> TRUE]
    /\ losses = 0
    /\ outOfModel = FALSE

----
\* Local events.

\* Every durable byte of s is lost and s restarts empty, so in its rebuild.
\* Messages already in the network, to or from its old incarnation, stay
\* deliverable; ghosts keep everything the old incarnation committed or
\* applied. A loss while another member is not yet a voter is outside the
\* declared failure model for liveness (two members then lack settled state);
\* every safety invariant still holds across it.
DiskLoss(s) ==
    /\ losses < MaxDiskLosses
    /\ s \in LossCandidates
    /\ losses' = losses + 1
    /\ outOfModel' = (outOfModel \/ \E p \in Server \ {s} : phase[p] # Voter)
    /\ currentTerm' = [currentTerm EXCEPT ![s] = 0]
    /\ votedFor' = [votedFor EXCEPT ![s] = Nil]
    /\ role' = [role EXCEPT ![s] = Follower]
    /\ log' = [log EXCEPT ![s] = <<>>]
    /\ snapIdx' = [snapIdx EXCEPT ![s] = 0]
    /\ commitIndex' = [commitIndex EXCEPT ![s] = 0]
    /\ votesGranted' = [votesGranted EXCEPT ![s] = {}]
    /\ nextIndex' = [nextIndex EXCEPT ![s] = Cleared]
    /\ matchIndex' = [matchIndex EXCEPT ![s] = Cleared]
    /\ pendingRead' = [pendingRead EXCEPT ![s] = NoRead]
    /\ preVotes' = [preVotes EXCEPT ![s] = {}]
    /\ contact' = [contact EXCEPT ![s] = Nil]
    /\ phase' = [phase EXCEPT ![s] = EmptyStartPhase]
    /\ fence' = [fence EXCEPT ![s] = 0]
    /\ reporters' = [reporters EXCEPT ![s] = {}]
    /\ floorTerm' = [floorTerm EXCEPT ![s] = 0]
    /\ floorEmpty' = [floorEmpty EXCEPT ![s] = TRUE]
    /\ UNCHANGED <<messages, readSeq, ghostVars>>

\* Process restart. The rebuild marker is durable; an unfinished rebuild
\* starts over at Floor with its durable term and log.
RestartDL(s) ==
    /\ Restart(s)
    /\ phase' = [phase EXCEPT ![s] = IF @ = Voter THEN Voter ELSE Floor]
    /\ fence' = [fence EXCEPT ![s] = 0]
    /\ reporters' = [reporters EXCEPT ![s] = {}]
    /\ floorTerm' = [floorTerm EXCEPT ![s] = 0]
    /\ floorEmpty' = [floorEmpty EXCEPT ![s] = TRUE]
    /\ UNCHANGED <<losses, outOfModel>>

\* diskloss::retry: query every peer that has not reported (Floor), or every
\* peer at the fence term (Fenced, the barrier that ends older terms).
SendRecoveryQuery(s, p) ==
    /\ phase[s] # Voter
    /\ p # s
    /\ phase[s] = Fenced \/ p \notin reporters[s]
    /\ Send([mtype |-> "RQ", mterm |-> currentTerm[s], msource |-> s, mdest |-> p])
    /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars, rebuildVars>>

\* diskloss::fence::complete_floor: every required report is in. With every
\* reported log empty the member is admitted at once (in its own term when the
\* floor is 0, else one above it with no vote); otherwise it is fenced. Each new
\* term is durable, with no vote, before any later acknowledgement.
CompleteFloor(s) ==
    /\ phase[s] = Floor
    /\ FloorReady(s)
    /\ LET fresh == floorEmpty[s]
           f == IF fresh /\ floorTerm[s] = 0 THEN currentTerm[s]
                ELSE Max(floorTerm[s], currentTerm[s]) + 1
       IN /\ f <= MaxTerm
          /\ currentTerm' = [currentTerm EXCEPT ![s] = f]
          /\ votedFor' = [votedFor EXCEPT ![s] = IF f = currentTerm[s] THEN @ ELSE Nil]
          /\ phase' = [phase EXCEPT ![s] = IF fresh THEN Voter ELSE Fenced]
          /\ fence' = [fence EXCEPT ![s] = IF fresh THEN 0 ELSE f]
    /\ reporters' = [reporters EXCEPT ![s] = {}]
    /\ floorTerm' = [floorTerm EXCEPT ![s] = 0]
    /\ floorEmpty' = [floorEmpty EXCEPT ![s] = TRUE]
    /\ UNCHANGED <<role, votesGranted, nextIndex, matchIndex, pendingRead, preVotes, contact, logVars,
                   messages, readSeq, ghostVars, losses, outOfModel>>

\* diskloss::admit: the commit index covers an entry of a term at or above the
\* fence, so the log holds every entry committed before that term.
Admit(s) ==
    /\ phase[s] = Fenced
    /\ \/ RecoveryMutation = "vote-before-catch-up"
       \/ \E i \in 1..commitIndex[s] : log[s][i] >= fence[s]
    /\ phase' = [phase EXCEPT ![s] = Voter]
    /\ fence' = [fence EXCEPT ![s] = 0]
    /\ UNCHANGED <<serverVars, logVars, messages, readSeq, ghostVars, reporters, floorTerm,
                   floorEmpty, losses, outOfModel>>

----
\* Message receipt by phase. observe_higher_term runs first in every case.

\* rejoin::report, at a member in any phase: its current term (after
\* observing the query's term) and whether its log is empty.
HandleRecoveryQuery(s, m, keep) ==
    /\ ObserveOnly(s, m)
    /\ messages' = Put(Base(m, keep), [mtype |-> "RR", mterm |-> Term1(s, m), msource |-> s,
                                       mdest |-> m.msource, mempty |-> Len(log[s]) = 0])
    /\ UNCHANGED <<logVars, readSeq, ghostVars, rebuildVars>>

\* diskloss::fence::observe_report at a Floor member.
HandleRecoveryReport(s, m, keep) ==
    /\ ObserveOnly(s, m)
    /\ messages' = Base(m, keep)
    /\ reporters' = [reporters EXCEPT ![s] = @ \cup {m.msource}]
    /\ floorTerm' = [floorTerm EXCEPT ![s] = Max(@, m.mterm)]
    /\ floorEmpty' = [floorEmpty EXCEPT ![s] = @ /\ m.mempty]
    /\ UNCHANGED <<logVars, readSeq, ghostVars, phase, fence, losses, outOfModel>>

\* A rebuilding member refuses every vote.
RefuseVote(s, m, keep) ==
    /\ ObserveOnly(s, m)
    /\ messages' = Put(Base(m, keep), [mtype |-> "RVR", mterm |-> Term1(s, m), msource |-> s,
                                       mdest |-> m.msource, mgranted |-> FALSE])
    /\ UNCHANGED <<logVars, readSeq, ghostVars, rebuildVars>>

\* diskloss::refuse_vote for a pre-vote: poll::handle_request refuses a
\* rebuilding member's grant (can_vote_in). As every pre-vote answer, it
\* observes no term and changes no state.
RefusePreVote(s, m, keep) ==
    /\ messages' = Put(Base(m, keep), [mtype |-> "PVR", mterm |-> m.mterm, msource |-> s,
                                       mdest |-> m.msource, mgranted |-> FALSE])
    /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars, rebuildVars>>

\* A pre-vote response at a rebuilding member, which holds no round: ignored,
\* with no term observed.
IgnorePreVoteResponse(s, m, keep) ==
    /\ messages' = Base(m, keep)
    /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars, rebuildVars>>

\* Everything else a member observes only for its term.
Ignore(s, m, keep) ==
    /\ ObserveOnly(s, m)
    /\ messages' = Base(m, keep)
    /\ UNCHANGED <<logVars, readSeq, ghostVars, rebuildVars>>

ReceiveDL(m, keep) ==
    LET s == m.mdest IN
    IF m.mtype = "RQ" THEN HandleRecoveryQuery(s, m, keep)
    ELSE IF phase[s] = Voter THEN
           IF m.mtype = "RR" THEN Ignore(s, m, keep)
           ELSE Receive(m, keep) /\ UNCHANGED rebuildVars
    ELSE IF m.mtype = "PV" THEN RefusePreVote(s, m, keep)
    ELSE IF m.mtype = "PVR" THEN IgnorePreVoteResponse(s, m, keep)
    ELSE IF phase[s] = Floor THEN
           IF m.mtype = "RR" THEN HandleRecoveryReport(s, m, keep)
           ELSE IF m.mtype = "RV" THEN RefuseVote(s, m, keep)
           ELSE Ignore(s, m, keep)
    ELSE   \* Fenced
           IF m.mtype \in {"AE", "IS", "RP"} THEN Receive(m, keep) /\ UNCHANGED rebuildVars
           ELSE IF m.mtype = "RV" THEN RefuseVote(s, m, keep)
           ELSE Ignore(s, m, keep)

----
\* A rebuilding member never times out into an election or a pre-vote round:
\* its diskloss::retry is SendRecoveryQuery. LapseContact is harmless in any phase.
NextDL ==
    \/ \E s \in Server :
        \/ phase[s] = Voter /\ Timeout(s) /\ UNCHANGED rebuildVars
        \/ (LapseContact(s) \/ ClientRequest(s) \/ ReadStart(s) \/ CreateSnapshot(s)) /\ UNCHANGED rebuildVars
        \/ Restarts /\ RestartDL(s)
        \/ DiskLoss(s) \/ CompleteFloor(s) \/ Admit(s)
        \/ \E p \in Server :
            \/ (SendPreVote(s, p) \/ SendRequestVote(s, p) \/ SendAppend(s, p) \/ SendReadProbe(s, p))
               /\ UNCHANGED rebuildVars
            \/ SendRecoveryQuery(s, p)
    \/ \E m \in messages :
        \/ DropMessage(m) /\ UNCHANGED rebuildVars
        \/ \E keep \in (IF Duplicates THEN BOOLEAN ELSE {FALSE}) : ReceiveDL(m, keep)

SpecDL == InitDL /\ [][NextDL]_varsDL

\* Symmetry over the members that cannot lose their state (all of Server when
\* any member may; see the five-voter configuration).
SymmetryNoLoss == Permutations(Server \ LossCandidates)

\* A rebuilding member never leads (it never campaigns).
RebuildingNeverLeads ==
    \A s \in Server : phase[s] # Voter => role[s] # Leader

\* Deadlock freedom of the rebuild within the declared failure model (one
\* loss, struck while every other member was a voter). A Floor member always
\* completes: every member answers its queries. A member is fenced only after
\* a report showed a non-empty log, so after some leader was elected by a
\* quorum of voters; those stay voters, so a quorum of voters remains to
\* elect the fence-term leader whose commit admits every fenced member.
RebuildCanFinish ==
    ~outOfModel /\ (\E s \in Server : phase[s] = Fenced)
        => Cardinality({s \in Server : phase[s] = Voter}) >= QuorumCount

\* Reachability witness, checked as an invariant TLC must violate: a cohort
\* that starts with every member empty elects a leader.
FreshCohortNeverElects ==
    \A s \in Server : role[s] # Leader
====
