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
\*           whether it holds log entries and a snapshot. Each process start
\*           of a rebuilding member (a loss or a restart) draws a fresh round
\*           ref, which its queries carry and the reports echo; only a report
\*           of the current round counts.
\*   Fresh:  when no report shows a log entry or a snapshot, nothing was ever
\*           committed with its lost acknowledgements, so it is a voter at once: in its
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
    MaxDiskLosses,       \* members that may lose all durable state (model bound)
    LossCandidates,      \* the members that may lose it (a symmetry reduction)
    FreshStart,          \* whether the cohort starts empty (else: from settled voters)
    RecoveryMutation,    \* "none" or one seeded rebuild bug, see RecoveryMutations
    WitnessSnapshotOnly  \* whether snapshotOnlyCounted is tracked (its witness configuration only)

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

\* Staled rewrites codes in place, which keeps each row in order only with
\* one slot; every disk-loss configuration has one message in flight.
ASSUME /\ MaxDiskLosses \in Nat
       /\ LossCandidates \subseteq Server
       /\ FreshStart \in BOOLEAN
       /\ RecoveryMutation \in RecoveryMutations
       /\ WitnessSnapshotOnly \in BOOLEAN
       /\ MaxInFlight = 1

VARIABLES
    phase,       \* durable rebuild marker with its volatile phase
    fence,       \* the fence term of a Fenced member, else 0
    reporters,   \* peers whose current-round report reached a Floor member
    floorTerm,   \* the highest term among those reports
    floorEmpty,  \* whether none of those reports showed a log entry or a snapshot
    losses,      \* disk losses so far
    outOfModel,  \* ghost: a loss struck while another member was not a voter
    snapshotOnlyCounted  \* ghost: a Floor member counted a report from a peer holding only a snapshot

rebuildVars == <<phase, fence, reporters, floorTerm, floorEmpty, losses, outOfModel, snapshotOnlyCounted>>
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

\* Round refs. Each process start of a rebuilding member draws a ref that is
\* unique to it; its queries carry it, reports echo the query's, and only a
\* report carrying the member's current ref counts. A ref is only compared for
\* equality, and a fresh one differs from every ref in flight, so a query or
\* report needs only whether it carries its rebuilding member's current ref
\* (mstale = FALSE) or an earlier one: a new process start marks every query
\* from the member and every report to it that is in flight stale, and a stale
\* one never becomes current again.
StaleCode(c, t) ==
    IF c # NoMessage /\ IsType(c, t) /\ Digit(c, TermRadix, 2) = 0 THEN c + NumTypes * TermRadix ELSE c
Staled(net, s) ==
    [count |-> net.count,
     slot |-> [a \in Server |-> [b \in Server |-> [i \in Slots |->
                  IF a = s THEN StaleCode(net.slot[a][b][i], "RQ")
                  ELSE IF b = s THEN StaleCode(net.slot[a][b][i], "RR")
                  ELSE net.slot[a][b][i]]]]]

TypeOKDL ==
    /\ TypeOK
    /\ phase \in [Server -> {Voter, Floor, Fenced}]
    /\ fence \in [Server -> 0..MaxTerm]
    /\ reporters \in [Server -> SUBSET Server]
    /\ floorTerm \in [Server -> 0..MaxTerm]
    /\ floorEmpty \in [Server -> BOOLEAN]
    /\ losses \in 0..MaxDiskLosses
    /\ outOfModel \in BOOLEAN
    /\ snapshotOnlyCounted \in BOOLEAN

InitDL ==
    /\ Init
    /\ phase = [s \in Server |-> IF FreshStart THEN EmptyStartPhase ELSE Voter]
    /\ fence = [s \in Server |-> 0]
    /\ reporters = [s \in Server |-> {}]
    /\ floorTerm = [s \in Server |-> 0]
    /\ floorEmpty = [s \in Server |-> TRUE]
    /\ losses = 0
    /\ outOfModel = FALSE
    /\ snapshotOnlyCounted = FALSE

----
\* Local events.

\* Every durable byte of s is lost and s restarts empty, so in its rebuild, in
\* a fresh round. Messages already in the network, to or from its old
\* incarnation, stay deliverable; ghosts keep everything the old incarnation
\* committed or applied. A loss while another member is not yet a voter is
\* outside the declared failure model for liveness (two members then lack
\* settled state); every safety invariant still holds across it.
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
    /\ messages' = Staled(messages, s)
    /\ UNCHANGED <<readSeq, ghostVars, snapshotOnlyCounted>>

\* Process restart. The rebuild marker is durable; an unfinished rebuild
\* starts over at Floor with its durable term and log, in a fresh round.
RestartDL(s) ==
    /\ RestartLocal(s)
    /\ messages' = IF phase[s] = Voter THEN messages ELSE Staled(messages, s)
    /\ phase' = [phase EXCEPT ![s] = IF @ = Voter THEN Voter ELSE Floor]
    /\ fence' = [fence EXCEPT ![s] = 0]
    /\ reporters' = [reporters EXCEPT ![s] = {}]
    /\ floorTerm' = [floorTerm EXCEPT ![s] = 0]
    /\ floorEmpty' = [floorEmpty EXCEPT ![s] = TRUE]
    /\ UNCHANGED <<losses, outOfModel, snapshotOnlyCounted>>

\* diskloss::retry: query every peer that has not reported (Floor), or every
\* peer at the fence term (Fenced, the barrier that ends older terms).
SendRecoveryQuery(s, p) ==
    /\ phase[s] # Voter
    /\ p # s
    /\ phase[s] = Fenced \/ p \notin reporters[s]
    /\ Send([mtype |-> "RQ", mterm |-> currentTerm[s], msource |-> s, mdest |-> p, mstale |-> FALSE])
    /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars, rebuildVars>>

\* diskloss::fence::complete_floor: every required report is in. With no
\* report showing a log entry or a snapshot the member is admitted at once (in
\* its own term when the floor is 0, else one above it with no vote); otherwise
\* it is fenced. Each new term is durable, with no vote, before any later
\* acknowledgement.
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
                   messages, readSeq, ghostVars, losses, outOfModel, snapshotOnlyCounted>>

\* diskloss::admit: the commit index covers an entry of a term at or above the
\* fence, so the log holds every entry committed before that term.
Admit(s) ==
    /\ phase[s] = Fenced
    /\ \/ RecoveryMutation = "vote-before-catch-up"
       \/ \E i \in 1..commitIndex[s] : log[s][i] >= fence[s]
    /\ phase' = [phase EXCEPT ![s] = Voter]
    /\ fence' = [fence EXCEPT ![s] = 0]
    /\ UNCHANGED <<serverVars, logVars, messages, readSeq, ghostVars, reporters, floorTerm,
                   floorEmpty, losses, outOfModel, snapshotOnlyCounted>>

----
\* Message receipt by phase. observe_higher_term runs first in every case.
\* Receipts walk the receiver's inbox as AspenRaft.tla's Next does; a handler
\* gets the decoded message, or, when it reads only the term, the code itself.

\* Code c from a to b consumed, or kept for a later duplicate delivery.
Consume(c, a, b, keep) == IF keep THEN messages ELSE Without(messages, a, b, c)
\* The term and endpoints of code c from a to b; every code's lowest digit is its term.
TermView(c, a, b) == [mterm |-> Digit(c, 1, TermRadix), msource |-> a, mdest |-> b]

\* rejoin::report, at a member in any phase: its current term (after
\* observing the query's term), the query's round ref, and whether it holds a
\* log entry (one past its snapshot boundary) and a snapshot.
HandleRecoveryQuery(s, m, keep) ==
    /\ ObserveOnly(s, m)
    /\ messages' = Put(Base(m, keep), [mtype |-> "RR", mterm |-> Term1(s, m), msource |-> s,
                                       mdest |-> m.msource, mstale |-> m.mstale,
                                       mhasEntries |-> Len(log[s]) > snapIdx[s],
                                       mhasSnapshot |-> snapIdx[s] > 0])
    /\ UNCHANGED <<logVars, readSeq, ghostVars, rebuildVars>>

\* diskloss::fence::observe_report at a Floor member: a report of an earlier
\* round is observed only for its term. A report is empty only when it shows
\* neither a log entry nor a snapshot.
\* r[impl molten.consensus.disk_loss_model_report_fidelity]
HandleRecoveryReport(s, m, keep) ==
    /\ ObserveOnly(s, m)
    /\ messages' = Base(m, keep)
    /\ IF m.mstale
       THEN UNCHANGED rebuildVars
       ELSE /\ reporters' = [reporters EXCEPT ![s] = @ \cup {m.msource}]
            /\ floorTerm' = [floorTerm EXCEPT ![s] = Max(@, m.mterm)]
            /\ floorEmpty' = [floorEmpty EXCEPT ![s] = @ /\ ~m.mhasEntries /\ ~m.mhasSnapshot]
            /\ snapshotOnlyCounted' =
                   (snapshotOnlyCounted \/ (WitnessSnapshotOnly /\ ~m.mhasEntries /\ m.mhasSnapshot))
            /\ UNCHANGED <<phase, fence, losses, outOfModel>>
    /\ UNCHANGED <<logVars, readSeq, ghostVars>>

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

\* A pre-vote response from a at a rebuilding member, which holds no round:
\* ignored, with no term observed.
IgnorePreVoteResponse(s, c, a, keep) ==
    /\ messages' = Consume(c, a, s, keep)
    /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars, rebuildVars>>

\* Everything else a member observes only for its term.
Ignore(s, c, a, keep) ==
    /\ ObserveOnly(s, TermView(c, a, s))
    /\ messages' = Consume(c, a, s, keep)
    /\ UNCHANGED <<logVars, readSeq, ghostVars, rebuildVars>>

\* Receipt by b of the message from a with code c. A voter handles every base
\* message, and a Fenced member appends, snapshots and read probes, through
\* Receive; ordering the tests so Receive appears once keeps warpspec's
\* generated code for five voters under its size limit. Pre-vote messages exist
\* only with PreVote, so those arms are FALSE otherwise, as in Receive.
ReceiveDL(c, a, b, keep) ==
    IF IsType(c, "RQ") THEN HandleRecoveryQuery(b, DecodeRecoveryQuery(c, a, b), keep)
    ELSE IF phase[b] = Voter /\ IsType(c, "RR") THEN Ignore(b, c, a, keep)
    ELSE IF \/ phase[b] = Voter
            \/ phase[b] = Fenced /\ (IsType(c, "AE") \/ IsType(c, "IS") \/ IsType(c, "RP"))
         THEN Receive(c, a, b, keep) /\ UNCHANGED rebuildVars
    ELSE IF IsType(c, "PV") THEN PreVote /\ RefusePreVote(b, DecodeVoteRequest("PV", c, a, b), keep)
    ELSE IF IsType(c, "PVR") THEN PreVote /\ IgnorePreVoteResponse(b, c, a, keep)
    ELSE IF phase[b] = Floor /\ IsType(c, "RR")
         THEN HandleRecoveryReport(b, DecodeRecoveryReport(c, a, b), keep)
    ELSE IF IsType(c, "RV") THEN RefuseVote(b, DecodeVoteRequest("RV", c, a, b), keep)
    ELSE Ignore(b, c, a, keep)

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
    \/ \E b \in Server : \E k \in 1..InboxLast(b) :
        InboxFull(b, k) /\ DropMessage(InboxSource(k), b, InboxSlot(k)) /\ UNCHANGED rebuildVars
    \/ \E b \in Server : \E e \in (1..InboxLast(b)) \X (0..Bit(Duplicates)) :
        LET a == InboxSource(e[1])
            i == InboxSlot(e[1])
        IN /\ InboxFull(b, e[1])
           /\ ReceiveDL(messages.slot[a][b][i], a, b, e[2] = 1)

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
\* a report showed a log entry or a snapshot, so after some leader was elected by a
\* quorum of voters; those stay voters, so a quorum of voters remains to
\* elect the fence-term leader whose commit admits every fenced member.
RebuildCanFinish ==
    ~outOfModel /\ (\E s \in Server : phase[s] = Fenced)
        => Cardinality({s \in Server : phase[s] = Voter}) >= QuorumCount

\* Reachability witness, checked as an invariant TLC must violate: a cohort
\* that starts with every member empty elects a leader.
FreshCohortNeverElects ==
    \A s \in Server : role[s] # Leader

\* Reachability witness, checked as an invariant TLC must violate (with
\* WitnessSnapshotOnly): a peer holding a snapshot and no log entry answers a
\* Floor member's query of the current round, and the member counts the report
\* as not empty (floorEmpty is FALSE in the violating state).
SnapshotOnlyReportNeverCounted == ~snapshotOnlyCounted
====
