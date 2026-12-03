---- MODULE AspenRaft ----
\* Bounded design model of Aspen's production replicated Raft transition
\* function (crates/molten-raft-core/src/transition*). It starts from the
\* empty durable state of a fixed static group of three or five voters (by
\* configuration): nothing about leaders,
\* logs or commitment is assumed in Init. Election Safety, Log Matching,
\* Leader Completeness, State Machine Safety and ReadIndex linearizability are
\* checked invariants. An election timeout opens a pre-vote round (Raft
\* dissertation 9.6); only a quorum of grants starts the real election. With a
\* Rejoiner, Init is instead a leader holding a sticky quorum and only the
\* rejoiner may restart, time out or lose leader contact; RejoinKeepsTerm then
\* checks that it cannot raise the term. Finite-model evidence only; not a
\* proof of the Rust code.
\* r[impl molten.consensus.production_raft_formal_model]
EXTENDS Naturals, FiniteSets, Sequences, TLC

CONSTANTS
    Server,            \* static voter set (StaticVoterCount::voters)
    Nil,               \* "no vote" sentinel, not a server
    QuorumCount,       \* StaticVoterCount::quorum, a strict majority of Server
    MaxTerm,           \* election timeouts stop at this term (model bound)
    MaxLogLen,         \* proposals stop at this log length (model bound)
    MaxMessageEntries, \* profile.max_message_entries
    MaxInFlight,       \* network capacity (model bound)
    MaxReads,          \* linearizable read requests issued (model bound)
    Duplicates,        \* whether the network may deliver a message twice
    Restarts,          \* whether processes may crash and replay durable state
    Mutation,          \* "none" or one seeded protocol bug, see Mutations
    Rejoiner,          \* Nil, or the one member that rejoins a held leader
    PreVote            \* whether a timeout opens a pre-vote round (the code) or starts the election

\* Each mutation removes exactly one guard of the Rust transition function.
Mutations == {
    "none",
    \* highest_quorum_index without `term_at(candidate) == current_term`
    "commit-previous-term",
    \* handle_request_vote without candidate_log_is_up_to_date
    "vote-without-up-to-date",
    \* handle_read without is_commit_index_current
    "read-without-current-commit",
    \* handle_append_entries without the previous_log_matches term comparison
    \* (only the previous index must exist)
    "append-without-prev-match",
    \* pre_vote::handle_request without holds_fresh_leader (log check only)
    "pre-vote-without-stickiness"
}

ASSUME /\ Nil \notin Server
       /\ QuorumCount \in 1..Cardinality(Server)
       /\ MaxTerm \in Nat /\ MaxLogLen \in Nat
       /\ MaxMessageEntries \in Nat \ {0}
       /\ MaxInFlight \in Nat \ {0}
       /\ MaxReads \in Nat
       /\ Duplicates \in BOOLEAN
       /\ Restarts \in BOOLEAN
       /\ Mutation \in Mutations
       /\ Rejoiner \in Server \cup {Nil}
       /\ PreVote \in BOOLEAN

VARIABLES
    currentTerm,   \* durable hard state
    votedFor,      \* durable hard state
    role,          \* volatile
    log,           \* full log as terms by index; 1..snapIdx are compacted
    snapIdx,       \* durable snapshot boundary (last_included_index)
    commitIndex,   \* durable commit (PersistCommit); last_applied == commitIndex
    votesGranted,  \* candidate volatile state
    nextIndex,     \* leader volatile state
    matchIndex,    \* leader volatile state
    pendingRead,   \* leader volatile ReadIndex request
    preVotes,      \* pre-candidate volatile round: its grants, itself included; {} = none
    contact,       \* follower volatile: the leader it heard since its timer last fired, or Nil
    messages,      \* lossy, reordering, duplicating network, as canonical slots (see Network)
    readSeq,       \* request-ref allocator for linearizable reads
    \* Ghost history (never read by protocol actions):
    committed,     \* <<index, term, commitTerm>> committed by a leader
    applied,       \* <<index, term>> ever handed to any state machine
    reads          \* completed linearizable reads

serverVars == <<currentTerm, votedFor, role, votesGranted, nextIndex, matchIndex, pendingRead, preVotes, contact>>
logVars == <<log, snapIdx, commitIndex>>
ghostVars == <<committed, applied, reads>>
vars == <<serverVars, logVars, messages, readSeq, ghostVars>>

Follower == "Follower"
Candidate == "Candidate"
Leader == "Leader"

Min(a, b) == IF a < b THEN a ELSE b
Max(a, b) == IF a > b THEN a ELSE b
Range(f) == {f[x] : x \in DOMAIN f}
Cleared == [p \in Server |-> 0]
NoRead == [id |-> 0, term |-> 0, required |-> 0, acks |-> {}, mustObserve |-> 0]
\* Sentinel for term_at() == None; larger than every reachable term.
Absent == MaxTerm + 1

LastIndex(s) == Len(log[s])
LastTerm(s) == IF Len(log[s]) = 0 THEN 0 ELSE log[s][Len(log[s])]

\* support::term_at: index 0, the snapshot boundary, or a retained entry.
TermAt(s, i) ==
    IF i = 0 THEN 0
    ELSE IF i >= snapIdx[s] /\ i >= 1 /\ i <= Len(log[s]) THEN log[s][i]
    ELSE Absent

\* support::match_index_for
MatchFor(s, v) == IF v = s THEN LastIndex(s) ELSE matchIndex[s][v]

\* Highest committed index known anywhere; the ReadIndex obligation.
CommittedMax == IF committed = {} THEN 0
                ELSE CHOOSE i \in {e[1] : e \in committed} : \A e \in committed : e[1] <= i

Prefix(seq, n) == SubSeq(seq, 1, n)

----
\* Network. The network is a set of messages, stored canonically:
\* messages.slot[a][b] holds the codes of the messages from a to b in strictly
\* decreasing order in slots 1..MaxInFlight, then NoMessage, and
\* messages.count is their total. A code packs the message's type and every
\* field but msource and mdest, and no other field holds a server, so each
\* message set has exactly one network value (count is a function of slot),
\* and permuting Server permutes it as it permutes the set (SYMMETRY reduces
\* exactly as before). A model checker that compiles the spec to code
\* (warpspec) then handles a receipt per inbox entry (see Next) rather than
\* per possible message, and an update rewrites one row and the count. The
\* encoding covers AspenRaftDiskLoss.tla too; TLC shows it leaves each model's
\* state space unchanged (docs/raft-tla.md).
\* r[impl molten.consensus.raft_models_warpspec_cross_check]

Slots == 1..MaxInFlight
NoMessage == 0
EmptyNetwork == [count |-> 0, slot |-> [a \in Server |-> [b \in Server |-> [i \in Slots |-> NoMessage]]]]

\* RQ and RR, the rebuild's recovery query and report, are sent and received
\* only by AspenRaftDiskLoss.tla; their codes live here so that one table
\* covers both modules.
MessageTypes == <<"PV", "PVR", "RV", "RVR", "AE", "AER", "IS", "ISR", "RP", "RA", "RQ", "RR">>
NumTypes == Len(MessageTypes)
TypeIndex(t) == CHOOSE k \in 1..NumTypes : MessageTypes[k] = t

\* Mixed-radix digits of a code's payload.
TermRadix == MaxTerm + 1                       \* a term, 0..MaxTerm
IndexRadix == MaxLogLen + 2                    \* a log index or length, 0..MaxLogLen + 1
ReadRadix == MaxReads + 1                      \* a read id, 0..MaxReads
EntriesRadix == TermRadix ^ MaxMessageEntries  \* mentries, see SeqCode
SnapshotRadix == TermRadix ^ MaxLogLen         \* msnapshot, see SeqCode
PayloadRadix ==
    LET sizes == {TermRadix * IndexRadix * TermRadix,                         \* PV, RV
                  TermRadix * 2,                                              \* PVR, RVR
                  TermRadix * IndexRadix * TermRadix * EntriesRadix * IndexRadix, \* AE
                  TermRadix * 2 * IndexRadix * IndexRadix * IndexRadix,       \* AER
                  TermRadix * SnapshotRadix,                                  \* IS
                  TermRadix * IndexRadix * 2,                                 \* ISR
                  TermRadix * ReadRadix * IndexRadix,                         \* RP
                  TermRadix * ReadRadix,                                      \* RA
                  TermRadix * 2,                                              \* RQ
                  TermRadix * 2 * 2 * 2}                                      \* RR
    IN CHOOSE n \in sizes : \A k \in sizes : k <= n
MaxCode == NumTypes * PayloadRadix

Bit(b) == IF b THEN 1 ELSE 0
InRadix(v, r) == v \in 0..(r - 1)

\* A sequence of at most maxLen terms (each 1..MaxTerm) as base-TermRadix
\* digits, first entry lowest; no digit is 0, so the digit count is the
\* length. The recursion runs over the constant digit position only.
RECURSIVE DigitsFrom(_, _, _)
DigitsFrom(seq, k, maxLen) ==
    IF k > maxLen THEN 0
    ELSE (IF k <= Len(seq) THEN seq[k] ELSE 0) + TermRadix * DigitsFrom(seq, k + 1, maxLen)
SeqCode(seq, maxLen) == DigitsFrom(seq, 1, maxLen)
\* Each digit d of the first n is 1..MaxTerm, so ((d - 1) % MaxTerm) + 1 = d;
\* that form gives the elements the type of log's (1..MaxTerm) for warpspec.
SeqOf(code, maxLen) ==
    LET n == Cardinality({k \in 1..maxLen : code \div (TermRadix ^ (k - 1)) # 0})
    IN [k \in 1..n |-> ((((code \div (TermRadix ^ (k - 1))) % TermRadix) - 1) % MaxTerm) + 1]
TermsFit(seq, maxLen) == Len(seq) <= maxLen /\ \A k \in 1..Len(seq) : seq[k] \in 1..MaxTerm

\* Every field of m lies within its digit, so Encode is injective on m.
Encodable(m) ==
    /\ InRadix(m.mterm, TermRadix)
    /\ CASE m.mtype \in {"PV", "RV"} -> InRadix(m.mlastIndex, IndexRadix) /\ InRadix(m.mlastTerm, TermRadix)
         [] m.mtype \in {"PVR", "RVR", "RQ", "RR"} -> TRUE
         [] m.mtype = "AE" -> /\ InRadix(m.mprevIndex, IndexRadix) /\ InRadix(m.mprevTerm, TermRadix)
                              /\ TermsFit(m.mentries, MaxMessageEntries) /\ InRadix(m.mcommit, IndexRadix)
         [] m.mtype = "AER" -> /\ InRadix(m.mprevIndex, IndexRadix) /\ InRadix(m.mmatchIndex, IndexRadix)
                               /\ InRadix(m.mconflictIndex, IndexRadix)
         [] m.mtype = "IS" -> TermsFit(m.msnapshot, MaxLogLen) /\ m.msnapshot # <<>>
         [] m.mtype = "ISR" -> InRadix(m.msnapIndex, IndexRadix)
         [] m.mtype \in {"RP", "RA"} -> /\ InRadix(m.mread, ReadRadix)
                                        /\ m.mtype = "RP" => InRadix(m.mrequired, IndexRadix)

Encode(m) ==
    LET payload ==
          CASE m.mtype \in {"PV", "RV"} ->
                 m.mterm + TermRadix * (m.mlastIndex + IndexRadix * m.mlastTerm)
            [] m.mtype \in {"PVR", "RVR"} -> m.mterm + TermRadix * Bit(m.mgranted)
            [] m.mtype = "AE" ->
                 m.mterm + TermRadix * (m.mprevIndex + IndexRadix * (m.mprevTerm + TermRadix *
                     (SeqCode(m.mentries, MaxMessageEntries) + EntriesRadix * m.mcommit)))
            [] m.mtype = "AER" ->
                 m.mterm + TermRadix * (Bit(m.msuccess) + 2 * (m.mprevIndex + IndexRadix *
                     (m.mmatchIndex + IndexRadix * m.mconflictIndex)))
            [] m.mtype = "IS" -> m.mterm + TermRadix * SeqCode(m.msnapshot, MaxLogLen)
            [] m.mtype = "ISR" -> m.mterm + TermRadix * (m.msnapIndex + IndexRadix * Bit(m.maccepted))
            [] m.mtype = "RP" -> m.mterm + TermRadix * (m.mread + ReadRadix * m.mrequired)
            [] m.mtype = "RA" -> m.mterm + TermRadix * m.mread
            [] m.mtype = "RQ" -> m.mterm + TermRadix * Bit(m.mstale)
            [] m.mtype = "RR" ->
                 m.mterm + TermRadix * (Bit(m.mstale) + 2 * (Bit(m.mhasEntries) + 2 * Bit(m.mhasSnapshot)))
    IN TypeIndex(m.mtype) + NumTypes * payload

\* Whether code c is a message of type t (an integer test, cheap for warpspec).
IsType(c, t) == ((c - 1) % NumTypes) + 1 = TypeIndex(t)
Payload(c) == (c - 1) \div NumTypes
\* Payload digit at place value `place`, of radix `radix`.
Digit(c, place, radix) == (Payload(c) \div place) % radix

\* The message of type t from a to b with code c; one operator per record shape.
DecodeVoteRequest(t, c, a, b) ==
    [mtype |-> t, mterm |-> Digit(c, 1, TermRadix), msource |-> a, mdest |-> b,
     mlastIndex |-> Digit(c, TermRadix, IndexRadix),
     mlastTerm |-> Digit(c, TermRadix * IndexRadix, TermRadix)]
DecodeVoteResponse(t, c, a, b) ==
    [mtype |-> t, mterm |-> Digit(c, 1, TermRadix), msource |-> a, mdest |-> b,
     mgranted |-> Digit(c, TermRadix, 2) = 1]
DecodeAppend(c, a, b) ==
    LET place == TermRadix * IndexRadix * TermRadix IN
    [mtype |-> "AE", mterm |-> Digit(c, 1, TermRadix), msource |-> a, mdest |-> b,
     mprevIndex |-> Digit(c, TermRadix, IndexRadix),
     mprevTerm |-> Digit(c, TermRadix * IndexRadix, TermRadix),
     mentries |-> SeqOf(Digit(c, place, EntriesRadix), MaxMessageEntries),
     mcommit |-> Digit(c, place * EntriesRadix, IndexRadix)]
DecodeAppendResponse(c, a, b) ==
    [mtype |-> "AER", mterm |-> Digit(c, 1, TermRadix), msource |-> a, mdest |-> b,
     msuccess |-> Digit(c, TermRadix, 2) = 1,
     mprevIndex |-> Digit(c, TermRadix * 2, IndexRadix),
     mmatchIndex |-> Digit(c, TermRadix * 2 * IndexRadix, IndexRadix),
     mconflictIndex |-> Digit(c, TermRadix * 2 * IndexRadix * IndexRadix, IndexRadix)]
DecodeSnapshot(c, a, b) ==
    [mtype |-> "IS", mterm |-> Digit(c, 1, TermRadix), msource |-> a, mdest |-> b,
     msnapshot |-> SeqOf(Digit(c, TermRadix, SnapshotRadix), MaxLogLen)]
DecodeSnapshotResponse(c, a, b) ==
    [mtype |-> "ISR", mterm |-> Digit(c, 1, TermRadix), msource |-> a, mdest |-> b,
     msnapIndex |-> Digit(c, TermRadix, IndexRadix),
     maccepted |-> Digit(c, TermRadix * IndexRadix, 2) = 1]
DecodeReadProbe(c, a, b) ==
    [mtype |-> "RP", mterm |-> Digit(c, 1, TermRadix), msource |-> a, mdest |-> b,
     mread |-> Digit(c, TermRadix, ReadRadix),
     mrequired |-> Digit(c, TermRadix * ReadRadix, IndexRadix)]
DecodeReadAck(c, a, b) ==
    [mtype |-> "RA", mterm |-> Digit(c, 1, TermRadix), msource |-> a, mdest |-> b,
     mread |-> Digit(c, TermRadix, ReadRadix)]
DecodeRecoveryQuery(c, a, b) ==
    [mtype |-> "RQ", mterm |-> Digit(c, 1, TermRadix), msource |-> a, mdest |-> b,
     mstale |-> Digit(c, TermRadix, 2) = 1]
DecodeRecoveryReport(c, a, b) ==
    [mtype |-> "RR", mterm |-> Digit(c, 1, TermRadix), msource |-> a, mdest |-> b,
     mstale |-> Digit(c, TermRadix, 2) = 1,
     mhasEntries |-> Digit(c, TermRadix * 2, 2) = 1,
     mhasSnapshot |-> Digit(c, TermRadix * 4, 2) = 1]

\* A row with code c inserted at its place (the row has a free slot), or removed.
InsertCode(row, c) ==
    [i \in Slots |-> IF row[i] > c THEN row[i]
                     ELSE IF i = 1 THEN c
                     ELSE IF row[i - 1] > c THEN c
                     ELSE row[i - 1]]
RemoveCode(row, c) ==
    [i \in Slots |-> IF row[i] > c THEN row[i]
                     ELSE IF i < MaxInFlight THEN row[i + 1]
                     ELSE NoMessage]

Holds(net, m) == \E i \in Slots : net.slot[m.msource][m.mdest][i] = Encode(m)
\* Encode(m), failing the check if a field of m is outside its digit.
CheckedCode(m) ==
    IF Assert(Encodable(m), <<"message outside its encoding", m>>) THEN Encode(m) ELSE NoMessage
\* net without the code c from a to b, which it holds: equal to
\* [net EXCEPT !.count = @ - 1, !.slot[a][b] = RemoveCode(@, c)], written per
\* source so that warpspec, with a runtime source a, rewrites only b's column.
Without(net, a, b, c) ==
    [count |-> net.count - 1,
     slot |-> [x \in Server |-> [net.slot[x] EXCEPT ![b] = IF x = a THEN RemoveCode(@, c) ELSE @]]]
Remove(net, m) == Without(net, m.msource, m.mdest, Encode(m))

\* Add r unless it is in flight already. A response that would exceed the
\* bound is lost, which the model's lossy network permits anyway.
Put(base, r) ==
    LET add == ~Holds(base, r) /\ base.count < MaxInFlight IN
    [base EXCEPT !.count = IF add THEN @ + 1 ELSE @,
                 !.slot[r.msource][r.mdest] = IF add THEN InsertCode(@, CheckedCode(r)) ELSE @]

Send(m) ==
    /\ ~Holds(messages, m)
    /\ messages.count < MaxInFlight
    /\ messages' = [messages EXCEPT !.count = @ + 1,
                                    !.slot[m.msource][m.mdest] = InsertCode(@, CheckedCode(m))]

\* Consume m, or keep it for a later duplicate delivery.
Base(m, keep) == IF keep THEN messages ELSE Remove(messages, m)

----
TypeOK ==
    /\ currentTerm \in [Server -> 0..MaxTerm]
    /\ votedFor \in [Server -> Server \cup {Nil}]
    /\ role \in [Server -> {Follower, Candidate, Leader}]
    /\ log \in [Server -> Seq(1..MaxTerm)]
    /\ snapIdx \in [Server -> 0..MaxLogLen]
    /\ commitIndex \in [Server -> 0..MaxLogLen]
    /\ \A s \in Server :
        /\ Len(log[s]) <= MaxLogLen
        /\ snapIdx[s] \in 0..commitIndex[s]
        /\ commitIndex[s] \in 0..Len(log[s])
    /\ votesGranted \in [Server -> SUBSET Server]
    /\ nextIndex \in [Server -> [Server -> 0..(MaxLogLen + 1)]]
    /\ matchIndex \in [Server -> [Server -> 0..MaxLogLen]]
    /\ preVotes \in [Server -> SUBSET Server]
    /\ contact \in [Server -> Server \cup {Nil}]
    /\ readSeq \in 0..MaxReads
    /\ pendingRead \in [Server -> [id : 0..MaxReads, term : 0..MaxTerm, required : 0..MaxLogLen,
                                   acks : SUBSET Server, mustObserve : 0..MaxLogLen]]
    /\ committed \subseteq (1..MaxLogLen) \X (1..MaxTerm) \X (1..MaxTerm)
    /\ applied \subseteq (1..MaxLogLen) \X (1..MaxTerm)
    /\ reads \subseteq [id : 1..MaxReads, leader : Server, term : 0..MaxTerm,
                        observed : 0..MaxLogLen, mustObserve : 0..MaxLogLen]
    /\ messages \in [count : 0..MaxInFlight, slot : [Server -> [Server -> [Slots -> 0..MaxCode]]]]
    /\ messages.count = Cardinality({x \in Server \X Server \X Slots : messages.slot[x[1]][x[2]][x[3]] # NoMessage})
    \* Canonical: no message to oneself; each row's codes strictly decrease, then NoMessage.
    /\ \A a, b \in Server : \A i \in Slots :
        /\ a = b => messages.slot[a][b][i] = NoMessage
        /\ i < MaxInFlight => \/ messages.slot[a][b][i + 1] < messages.slot[a][b][i]
                              \/ messages.slot[a][b][i + 1] = NoMessage

\* Quiet servers of the rejoin scenario: their leader's heartbeats keep
\* reaching them, so their timers never fire while they hold its contact, their
\* contact never lapses, they never restart, and a quiet leader keeps quorum
\* contact. Without a Rejoiner no server is quiet.
Quiet(s) == Rejoiner # Nil /\ s # Rejoiner

\* The empty durable state of the whole group.
EmptyInit ==
    /\ currentTerm = [s \in Server |-> 0]
    /\ votedFor = [s \in Server |-> Nil]
    /\ role = [s \in Server |-> Follower]
    /\ log = [s \in Server |-> <<>>]
    /\ snapIdx = [s \in Server |-> 0]
    /\ commitIndex = [s \in Server |-> 0]
    /\ votesGranted = [s \in Server |-> {}]
    /\ nextIndex = [s \in Server |-> Cleared]
    /\ matchIndex = [s \in Server |-> Cleared]
    /\ pendingRead = [s \in Server |-> NoRead]
    /\ preVotes = [s \in Server |-> {}]
    /\ contact = [s \in Server |-> Nil]
    /\ messages = EmptyNetwork
    /\ readSeq = 0
    /\ committed = {}
    /\ applied = {}
    /\ reads = {}

\* The rejoin scenario: a state EmptyInit reaches, where a leader of term 1
\* committed its no-op on every member and each follower, the rejoiner
\* included, last heard from it.
RejoinLeader == CHOOSE l \in Server \ {Rejoiner} : TRUE
RejoinTerm == 1
RejoinInit ==
    /\ currentTerm = [s \in Server |-> RejoinTerm]
    /\ votedFor = [s \in Server |-> RejoinLeader]
    /\ role = [s \in Server |-> IF s = RejoinLeader THEN Leader ELSE Follower]
    /\ log = [s \in Server |-> <<RejoinTerm>>]
    /\ snapIdx = [s \in Server |-> 0]
    /\ commitIndex = [s \in Server |-> 1]
    /\ votesGranted = [s \in Server |-> {}]
    /\ nextIndex = [s \in Server |-> IF s = RejoinLeader THEN [p \in Server |-> IF p = s THEN 0 ELSE 2] ELSE Cleared]
    /\ matchIndex = [s \in Server |-> IF s = RejoinLeader THEN [p \in Server |-> IF p = s THEN 0 ELSE 1] ELSE Cleared]
    /\ pendingRead = [s \in Server |-> NoRead]
    /\ preVotes = [s \in Server |-> {}]
    /\ contact = [s \in Server |-> IF s = RejoinLeader THEN Nil ELSE RejoinLeader]
    /\ messages = EmptyNetwork
    /\ readSeq = 0
    /\ committed = {<<1, RejoinTerm, RejoinTerm>>}
    /\ applied = {<<1, RejoinTerm>>}
    /\ reads = {}

Init == IF Rejoiner = Nil THEN EmptyInit ELSE RejoinInit

----
\* Local events.

\* election::begin_election: the real election in the next term, a vote for
\* itself; RequestVote follows through SendRequestVote.
BeginElection(s) ==
    /\ currentTerm' = [currentTerm EXCEPT ![s] = @ + 1]
    /\ votedFor' = [votedFor EXCEPT ![s] = s]
    /\ role' = [role EXCEPT ![s] = Candidate]
    /\ votesGranted' = [votesGranted EXCEPT ![s] = {s}]
    /\ nextIndex' = [nextIndex EXCEPT ![s] = Cleared]
    /\ matchIndex' = [matchIndex EXCEPT ![s] = Cleared]
    /\ pendingRead' = [pendingRead EXCEPT ![s] = NoRead]
    /\ preVotes' = [preVotes EXCEPT ![s] = {}]
    /\ contact' = [contact EXCEPT ![s] = Nil]

\* election::handle_timeout -> pre_vote::begin (any non-leader voter): a
\* pre-vote round for the next term that changes neither term nor vote. With
\* PreVote off it starts the real election at once, the pre-pre-vote code; then
\* preVotes stays {} and contact stays Nil in every reachable state, so the
\* model is exactly the earlier one.
Timeout(s) ==
    /\ role[s] # Leader
    /\ ~Quiet(s) \/ contact[s] = Nil
    /\ currentTerm[s] < MaxTerm
    /\ IF ~PreVote
       THEN BeginElection(s)
       ELSE /\ role' = [role EXCEPT ![s] = Follower]
            /\ votesGranted' = [votesGranted EXCEPT ![s] = {}]
            /\ preVotes' = [preVotes EXCEPT ![s] = {s}]
            /\ contact' = [contact EXCEPT ![s] = Nil]
            /\ UNCHANGED <<currentTerm, votedFor, nextIndex, matchIndex, pendingRead>>
    /\ UNCHANGED <<logVars, messages, readSeq, ghostVars>>

\* ReplicaEvent::LeaderContactLapsed: the minimum election timeout passes
\* without leader messages before the follower's own timer fires.
LapseContact(s) ==
    /\ contact[s] # Nil
    /\ PreVote
    /\ ~Quiet(s)
    /\ contact' = [contact EXCEPT ![s] = Nil]
    /\ UNCHANGED <<currentTerm, votedFor, role, votesGranted, nextIndex, matchIndex, pendingRead, preVotes,
                   logVars, messages, readSeq, ghostVars>>

\* PreVote effects of pre_vote::begin, for the term after the current one.
SendPreVote(s, p) ==
    /\ s \in preVotes[s]
    /\ p # s
    /\ Send([mtype |-> "PV", mterm |-> currentTerm[s] + 1, msource |-> s, mdest |-> p,
             mlastIndex |-> LastIndex(s), mlastTerm |-> LastTerm(s)])
    /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars>>

\* RequestVote effects of handle_timeout; a candidate's log and term are
\* stable while it remains candidate, so a later send carries the same fields.
SendRequestVote(s, p) ==
    /\ role[s] = Candidate
    /\ p # s
    /\ Send([mtype |-> "RV", mterm |-> currentTerm[s], msource |-> s, mdest |-> p,
             mlastIndex |-> LastIndex(s), mlastTerm |-> LastTerm(s)])
    /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars>>

\* client::handle_proposal -> append_proposal.
ClientRequest(s) ==
    /\ role[s] = Leader
    /\ Len(log[s]) < MaxLogLen
    /\ log' = [log EXCEPT ![s] = Append(@, currentTerm[s])]
    /\ UNCHANGED <<serverVars, snapIdx, commitIndex, messages, readSeq, ghostVars>>

\* support::append_effect_for: snapshot below nextIndex, else AppendEntries.
SendAppend(s, p) ==
    /\ role[s] = Leader
    /\ p # s
    /\ LET ni == nextIndex[s][p] IN
       IF snapIdx[s] > 0 /\ ni <= snapIdx[s]
       THEN Send([mtype |-> "IS", mterm |-> currentTerm[s], msource |-> s, mdest |-> p,
                  msnapshot |-> Prefix(log[s], snapIdx[s])])
       ELSE LET prevTerm == TermAt(s, ni - 1) IN
            Send([mtype |-> "AE", mterm |-> currentTerm[s], msource |-> s, mdest |-> p,
                  mprevIndex |-> ni - 1,
                  mprevTerm |-> IF prevTerm = Absent THEN 0 ELSE prevTerm,
                  mentries |-> SubSeq(log[s], ni, Min(Len(log[s]), ni + MaxMessageEntries - 1)),
                  mcommit |-> commitIndex[s]])
    /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars>>

IsCommitIndexCurrent(s) ==
    TermAt(s, commitIndex[s]) = currentTerm[s] \/ commitIndex[s] >= LastIndex(s)

\* client::handle_read, Linearizable mode -> begin_linearizable_read.
ReadStart(s) ==
    /\ role[s] = Leader
    /\ pendingRead[s] = NoRead
    /\ readSeq < MaxReads
    /\ Mutation = "read-without-current-commit" \/ IsCommitIndexCurrent(s)
    /\ readSeq' = readSeq + 1
    /\ pendingRead' = [pendingRead EXCEPT ![s] =
           [id |-> readSeq + 1, term |-> currentTerm[s], required |-> commitIndex[s],
            acks |-> {s}, mustObserve |-> CommittedMax]]
    /\ UNCHANGED <<currentTerm, votedFor, role, votesGranted, nextIndex, matchIndex, preVotes, contact,
                   logVars, messages, ghostVars>>

SendReadProbe(s, p) ==
    /\ pendingRead[s] # NoRead
    /\ p # s
    /\ Send([mtype |-> "RP", mterm |-> currentTerm[s], msource |-> s, mdest |-> p,
             mread |-> pendingRead[s].id, mrequired |-> pendingRead[s].required])
    /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars>>

\* client::handle_create_snapshot at the applied (== committed) boundary.
CreateSnapshot(s) ==
    /\ commitIndex[s] > snapIdx[s]
    /\ snapIdx' = [snapIdx EXCEPT ![s] = commitIndex[s]]
    /\ UNCHANGED <<serverVars, log, commitIndex, messages, readSeq, ghostVars>>

\* Process restart: durable hard state, log, snapshot and commit survive
\* (durable replay); every volatile field resets. RestartLocal leaves the
\* network to the caller (AspenRaftDiskLoss.tla marks a rebuild's round stale).
RestartLocal(s) ==
    /\ ~Quiet(s)
    /\ role' = [role EXCEPT ![s] = Follower]
    /\ votesGranted' = [votesGranted EXCEPT ![s] = {}]
    /\ nextIndex' = [nextIndex EXCEPT ![s] = Cleared]
    /\ matchIndex' = [matchIndex EXCEPT ![s] = Cleared]
    /\ pendingRead' = [pendingRead EXCEPT ![s] = NoRead]
    /\ preVotes' = [preVotes EXCEPT ![s] = {}]
    /\ contact' = [contact EXCEPT ![s] = Nil]
    /\ UNCHANGED <<currentTerm, votedFor, logVars, readSeq, ghostVars>>
Restart(s) == RestartLocal(s) /\ UNCHANGED messages

\* Lose the message in slot i from a to b.
DropMessage(a, b, i) ==
    /\ messages' = Without(messages, a, b, messages.slot[a][b][i])
    /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars>>

----
\* Message receipt. observe_higher_term runs first; an Err from the Rust
\* handler rejects the whole transition, so such a receipt is disabled here.

Higher(s, m) == m.mterm > currentTerm[s]
Term1(s, m) == Max(currentTerm[s], m.mterm)
Voted1(s, m) == IF Higher(s, m) THEN Nil ELSE votedFor[s]
Role1(s, m) == IF Higher(s, m) THEN Follower ELSE role[s]
Votes1(s, m) == IF Higher(s, m) THEN {} ELSE votesGranted[s]
Next1(s, m) == IF Higher(s, m) THEN Cleared ELSE nextIndex[s]
Match1(s, m) == IF Higher(s, m) THEN Cleared ELSE matchIndex[s]
Read1(s, m) == IF Higher(s, m) THEN NoRead ELSE pendingRead[s]
PreVotes1(s, m) == IF Higher(s, m) THEN {} ELSE preVotes[s]
Contact1(s, m) == IF Higher(s, m) THEN Nil ELSE contact[s]

\* Apply observe_higher_term only.
ObserveOnly(s, m) ==
    /\ currentTerm' = [currentTerm EXCEPT ![s] = Term1(s, m)]
    /\ votedFor' = [votedFor EXCEPT ![s] = Voted1(s, m)]
    /\ role' = [role EXCEPT ![s] = Role1(s, m)]
    /\ votesGranted' = [votesGranted EXCEPT ![s] = Votes1(s, m)]
    /\ nextIndex' = [nextIndex EXCEPT ![s] = Next1(s, m)]
    /\ matchIndex' = [matchIndex EXCEPT ![s] = Match1(s, m)]
    /\ pendingRead' = [pendingRead EXCEPT ![s] = Read1(s, m)]
    /\ preVotes' = [preVotes EXCEPT ![s] = PreVotes1(s, m)]
    /\ contact' = [contact EXCEPT ![s] = Contact1(s, m)]

\* Higher-term observation followed by stepping down to follower in the
\* message term with the given vote (non-leader volatile state is canonical),
\* holding contact with `heard` (Nil after granting a vote) and no open round.
StepDownVoting(s, m, vote, heard) ==
    /\ currentTerm' = [currentTerm EXCEPT ![s] = Term1(s, m)]
    /\ votedFor' = [votedFor EXCEPT ![s] = vote]
    /\ role' = [role EXCEPT ![s] = Follower]
    /\ votesGranted' = [votesGranted EXCEPT ![s] = {}]
    /\ nextIndex' = [nextIndex EXCEPT ![s] = Cleared]
    /\ matchIndex' = [matchIndex EXCEPT ![s] = Cleared]
    /\ pendingRead' = [pendingRead EXCEPT ![s] = NoRead]
    /\ preVotes' = [preVotes EXCEPT ![s] = {}]
    /\ contact' = [contact EXCEPT ![s] = heard]

\* Contact from the current-term leader that sent m
\* (pre_vote::observe_leader_contact); none is tracked without pre-vote.
StepDown(s, m) == StepDownVoting(s, m, Voted1(s, m), IF PreVote THEN m.msource ELSE Nil)

UpToDate(s, m) ==
    \/ m.mlastTerm > LastTerm(s)
    \/ m.mlastTerm = LastTerm(s) /\ m.mlastIndex >= LastIndex(s)

\* election::handle_request_vote
HandleRequestVote(s, m, keep) ==
    LET t == Term1(s, m)
        granted == /\ m.mterm >= t
                   /\ Voted1(s, m) \in {Nil, m.msource}
                   /\ Mutation = "vote-without-up-to-date" \/ UpToDate(s, m)
    IN /\ IF granted
             THEN StepDownVoting(s, m, m.msource, Nil)
             ELSE ObserveOnly(s, m)
       /\ messages' = Put(Base(m, keep), [mtype |-> "RVR", mterm |-> t, msource |-> s,
                                           mdest |-> m.msource, mgranted |-> granted])
       /\ UNCHANGED <<logVars, readSeq, ghostVars>>

\* election::handle_vote_response and become_leader. A win appends the
\* current-term no-op (append_leader_noop, Raft 5.4.2 and 8) unless the log is
\* at its bound, which MaxLogLen stands for as it does for ClientRequest.
HandleVoteResponse(s, m, keep) ==
    LET t == Term1(s, m)
        votes == IF m.mgranted THEN Votes1(s, m) \cup {m.msource} ELSE Votes1(s, m)
    IN /\ messages' = Base(m, keep)
       /\ IF m.mterm < t \/ Role1(s, m) # Candidate
             THEN /\ ObserveOnly(s, m)
                  /\ UNCHANGED log
             ELSE IF Cardinality(votes) >= QuorumCount
             THEN /\ currentTerm' = [currentTerm EXCEPT ![s] = t]
                  /\ votedFor' = [votedFor EXCEPT ![s] = Voted1(s, m)]
                  /\ role' = [role EXCEPT ![s] = Leader]
                  /\ votesGranted' = [votesGranted EXCEPT ![s] = {}]
                  /\ nextIndex' = [nextIndex EXCEPT ![s] =
                         [p \in Server |-> IF p = s THEN 0 ELSE LastIndex(s) + 1]]
                  /\ matchIndex' = [matchIndex EXCEPT ![s] = Cleared]
                  /\ pendingRead' = [pendingRead EXCEPT ![s] = NoRead]
                  /\ log' = [log EXCEPT ![s] = IF Len(@) < MaxLogLen THEN Append(@, t) ELSE @]
                  /\ UNCHANGED <<preVotes, contact>>
             ELSE /\ votesGranted' = [votesGranted EXCEPT ![s] = votes]
                  /\ UNCHANGED <<currentTerm, votedFor, role, nextIndex, matchIndex,
                                 pendingRead, preVotes, contact, log>>
       /\ UNCHANGED <<snapIdx, commitIndex, readSeq, committed, applied, reads>>

\* Entry at index i of the receiver as merge_entries sees it (compacted
\* entries are absent from the retained log).
Retained(s, i) == IF i > snapIdx[s] /\ i <= Len(log[s]) THEN log[s][i] ELSE Absent

AppendFailure(s, m, t) ==
    [mtype |-> "AER", mterm |-> t, msource |-> s, mdest |-> m.msource, msuccess |-> FALSE,
     mprevIndex |-> m.mprevIndex, mmatchIndex |-> LastIndex(s), mconflictIndex |-> LastIndex(s) + 1]

\* replication::handle_append_entries (with merge_entries and apply_leader_commit).
HandleAppendEntries(s, m, keep) ==
    LET t == Term1(s, m) IN
    IF m.mterm < t
    THEN /\ messages' = Put(Base(m, keep), AppendFailure(s, m, t))
         /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars>>
    ELSE
      /\ Role1(s, m) # Leader            \* "Raft observed two leaders in one term"
      /\ StepDown(s, m)
      /\ IF IF Mutation = "append-without-prev-match"
            THEN m.mprevIndex > Len(log[s])
            ELSE TermAt(s, m.mprevIndex) # m.mprevTerm
         THEN /\ messages' = Put(Base(m, keep), AppendFailure(s, m, t))
              /\ UNCHANGED <<logVars, readSeq, ghostVars>>
         ELSE
           LET entries == m.mentries
               n == Len(entries)
               changes == {k \in 1..n : Retained(s, m.mprevIndex + k) # entries[k]}
               first == IF changes = {} THEN 0
                        ELSE CHOOSE k \in changes : \A j \in changes : k <= j
               newLog == IF first = 0 THEN log[s]
                         ELSE Prefix(log[s], m.mprevIndex + first - 1)
                              \o [k \in 1..(n - first + 1) |-> entries[first + k - 1]]  \* SubSeq(entries, first, n)
               ack == m.mprevIndex + n
               newCommit == Min(Min(m.mcommit, ack), Len(newLog))
           IN /\ first = 0 \/ m.mprevIndex + first > commitIndex[s]   \* overwrite of a committed entry is an Err
              /\ log' = [log EXCEPT ![s] = newLog]
              /\ commitIndex' = [commitIndex EXCEPT ![s] = Max(@, newCommit)]
              /\ applied' = applied \cup {<<i, newLog[i]>> : i \in (commitIndex[s] + 1)..newCommit}
              /\ messages' = Put(Base(m, keep),
                     [mtype |-> "AER", mterm |-> t, msource |-> s, mdest |-> m.msource,
                      msuccess |-> TRUE, mprevIndex |-> m.mprevIndex, mmatchIndex |-> ack,
                      mconflictIndex |-> Len(newLog) + 1])
              /\ UNCHANGED <<snapIdx, readSeq, committed, reads>>

\* advance_leader_commit / highest_quorum_index over the post-response state.
QuorumIndex(s, match) ==
    LET mf(v) == IF v = s THEN LastIndex(s) ELSE match[v]
        ok(n) == /\ Mutation = "commit-previous-term" \/ TermAt(s, n) = currentTerm[s]
                 /\ Cardinality({v \in Server : mf(v) >= n}) >= QuorumCount
        candidates == {n \in (commitIndex[s] + 1)..LastIndex(s) : ok(n)}
    IN IF candidates = {} THEN commitIndex[s]
       ELSE CHOOSE n \in candidates : \A k \in candidates : k <= n

\* replication::handle_append_response
HandleAppendResponse(s, m, keep) ==
    LET t == Term1(s, m)
        src == m.msource
    IN
    IF m.mterm < t \/ Role1(s, m) # Leader
    THEN /\ ObserveOnly(s, m)
         /\ messages' = Base(m, keep)
         /\ UNCHANGED <<logVars, readSeq, ghostVars>>
    ELSE IF m.msuccess
    THEN
      /\ m.mmatchIndex >= m.mprevIndex /\ m.mmatchIndex <= LastIndex(s)  \* else Err
      /\ messages' = Base(m, keep)
      /\ IF m.mmatchIndex < matchIndex[s][src]
         THEN UNCHANGED <<serverVars, logVars, readSeq, ghostVars>>
         ELSE LET match == [matchIndex[s] EXCEPT ![src] = m.mmatchIndex]
                  n == QuorumIndex(s, match)
              IN /\ matchIndex' = [matchIndex EXCEPT ![s] = match]
                 /\ nextIndex' = [nextIndex EXCEPT ![s][src] = m.mmatchIndex + 1]
                 /\ commitIndex' = [commitIndex EXCEPT ![s] = n]
                 /\ committed' = committed \cup
                        {<<i, log[s][i], currentTerm[s]>> : i \in (commitIndex[s] + 1)..n}
                 /\ applied' = applied \cup {<<i, log[s][i]>> : i \in (commitIndex[s] + 1)..n}
                 /\ UNCHANGED <<currentTerm, votedFor, role, votesGranted, pendingRead, preVotes, contact,
                                log, snapIdx, readSeq, reads>>
    ELSE
      LET localNext == nextIndex[s][src]
          decremented == Max(localNext - 1, 1)
          retry == Max(1, Min(m.mconflictIndex, decremented))
      IN /\ messages' = Base(m, keep)
         /\ IF m.mprevIndex + 1 # localNext
            THEN UNCHANGED <<serverVars, logVars, readSeq, ghostVars>>
            ELSE /\ nextIndex' = [nextIndex EXCEPT ![s][src] = retry]
                 /\ UNCHANGED <<currentTerm, votedFor, role, votesGranted, matchIndex,
                                pendingRead, preVotes, contact, logVars, readSeq, ghostVars>>

\* snapshot::handle_install
HandleInstallSnapshot(s, m, keep) ==
    LET t == Term1(s, m)
        snap == m.msnapshot
        idx == Len(snap)
    IN
    IF m.mterm < t
    THEN /\ messages' = Put(Base(m, keep),
                [mtype |-> "ISR", mterm |-> t, msource |-> s, mdest |-> m.msource,
                 msnapIndex |-> idx, maccepted |-> FALSE])
         /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars>>
    ELSE
      /\ snap[idx] <= t                  \* snapshot term above leader term is an Err
      /\ Role1(s, m) # Leader            \* "two leaders in one term"
      /\ StepDown(s, m)
      /\ IF idx > commitIndex[s]
         THEN LET matching == TermAt(s, idx) = snap[idx]
                  newLog == IF matching THEN snap \o SubSeq(log[s], idx + 1, Len(log[s])) ELSE snap
              IN /\ log' = [log EXCEPT ![s] = newLog]
                 /\ snapIdx' = [snapIdx EXCEPT ![s] = idx]
                 /\ commitIndex' = [commitIndex EXCEPT ![s] = idx]
                 /\ applied' = applied \cup {<<i, snap[i]>> : i \in 1..idx}
         ELSE UNCHANGED <<logVars, applied>>
      /\ messages' = Put(Base(m, keep),
             [mtype |-> "ISR", mterm |-> t, msource |-> s, mdest |-> m.msource,
              msnapIndex |-> idx, maccepted |-> TRUE])
      /\ UNCHANGED <<readSeq, committed, reads>>

\* snapshot::handle_response
HandleSnapshotResponse(s, m, keep) ==
    LET t == Term1(s, m)
        src == m.msource
    IN /\ messages' = Base(m, keep)
       /\ IF \/ m.mterm < t \/ Role1(s, m) # Leader \/ ~m.maccepted
             \/ m.msnapIndex # snapIdx[s] \/ m.msnapIndex < matchIndex[s][src]
          THEN ObserveOnly(s, m)
          ELSE /\ matchIndex' = [matchIndex EXCEPT ![s][src] = m.msnapIndex]
               /\ nextIndex' = [nextIndex EXCEPT ![s][src] = m.msnapIndex + 1]
               /\ UNCHANGED <<currentTerm, votedFor, role, votesGranted, pendingRead, preVotes, contact>>
       /\ UNCHANGED <<logVars, readSeq, ghostVars>>

\* read::handle_probe. The required-index availability check is not modeled
\* as a guard: an Err only loses the probe, which the lossy network already
\* allows, so the model covers both the code with and without that check.
HandleReadProbe(s, m, keep) ==
    LET t == Term1(s, m) IN
    IF m.mterm < t
    THEN /\ messages' = Base(m, keep)
         /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars>>
    ELSE /\ Role1(s, m) # Leader          \* "two leaders in one term"
         /\ StepDown(s, m)
         /\ messages' = Put(Base(m, keep),
                [mtype |-> "RA", mterm |-> t, msource |-> s, mdest |-> m.msource, mread |-> m.mread])
         /\ UNCHANGED <<logVars, readSeq, ghostVars>>

\* read::handle_acknowledgement
HandleReadAck(s, m, keep) ==
    LET t == Term1(s, m)
        pending == pendingRead[s]
        acks == pending.acks \cup {m.msource}
    IN /\ messages' = Base(m, keep)
       /\ IF \/ m.mterm < t \/ Role1(s, m) # Leader
             \/ pending = NoRead \/ pending.id # m.mread \/ pending.term # t
          THEN /\ ObserveOnly(s, m)
               /\ UNCHANGED reads
          ELSE IF Cardinality(acks) >= QuorumCount
          THEN /\ pendingRead' = [pendingRead EXCEPT ![s] = NoRead]
               /\ reads' = reads \cup {[id |-> pending.id, leader |-> s, term |-> t,
                                        observed |-> pending.required,
                                        mustObserve |-> pending.mustObserve]}
               /\ UNCHANGED <<currentTerm, votedFor, role, votesGranted, nextIndex, matchIndex, preVotes, contact>>
          ELSE /\ pendingRead' = [pendingRead EXCEPT ![s].acks = acks]
               /\ UNCHANGED <<currentTerm, votedFor, role, votesGranted, nextIndex, matchIndex, preVotes, contact,
                              reads>>
       /\ UNCHANGED <<logVars, readSeq, committed, applied>>

\* pre_vote::handle_request. Neither answer changes the voter: its term is not
\* observed and nothing else moves. The voter refuses a term it could not vote
\* in as RequestVote judges it: one below its own, or its own after a vote for
\* another candidate. A follower refuses while it holds contact
\* with a leader other than the asker; a leader refuses unless cut off from a
\* quorum, which the model leaves open (no clock) except for the rejoin
\* scenario's quiet leader, which holds quorum contact.
HandlePreVote(s, m, keep) ==
    \E cutOff \in (IF role[s] = Leader /\ ~Quiet(s) THEN BOOLEAN ELSE {FALSE}) :
        LET fresh == \/ role[s] = Leader /\ ~cutOff
                     \/ role[s] = Follower /\ contact[s] \notin {Nil, m.msource}
            voteFree == /\ m.mterm >= currentTerm[s]
                        /\ m.mterm = currentTerm[s] => votedFor[s] \in {Nil, m.msource}
            granted == /\ voteFree
                       /\ UpToDate(s, m)
                       /\ Mutation = "pre-vote-without-stickiness" \/ ~fresh
        IN /\ messages' = Put(Base(m, keep), [mtype |-> "PVR", mterm |-> m.mterm, msource |-> s,
                                               mdest |-> m.msource, mgranted |-> granted])
           /\ UNCHANGED <<serverVars, logVars, readSeq, ghostVars>>

\* pre_vote::handle_response: a grant counts only toward the open round for
\* that term; a quorum, the pre-candidate included, starts the real election.
HandlePreVoteResponse(s, m, keep) ==
    LET grants == preVotes[s] \cup {m.msource}
    IN /\ messages' = Base(m, keep)
       /\ IF preVotes[s] = {} \/ m.mterm # currentTerm[s] + 1 \/ ~m.mgranted
             THEN UNCHANGED serverVars
          ELSE IF Cardinality(grants) >= QuorumCount
             THEN BeginElection(s)
          ELSE /\ preVotes' = [preVotes EXCEPT ![s] = grants]
               /\ UNCHANGED <<currentTerm, votedFor, role, votesGranted, nextIndex, matchIndex,
                              pendingRead, contact>>
       /\ UNCHANGED <<logVars, readSeq, ghostVars>>

\* Receipt by b of the message from a with code c. Pre-vote messages exist
\* only with PreVote and read probes and acknowledgements only with MaxReads
\* > 0 (PreVoteOffIsInert checks the first), so those arms are FALSE
\* otherwise, which disables nothing and lets warpspec drop their code. RQ and
\* RR exist only in AspenRaftDiskLoss.tla, whose ReceiveDL handles them itself.
Receive(c, a, b, keep) ==
    CASE IsType(c, "PV")  -> PreVote /\ HandlePreVote(b, DecodeVoteRequest("PV", c, a, b), keep)
      [] IsType(c, "PVR") -> PreVote /\ HandlePreVoteResponse(b, DecodeVoteResponse("PVR", c, a, b), keep)
      [] IsType(c, "RV")  -> HandleRequestVote(b, DecodeVoteRequest("RV", c, a, b), keep)
      [] IsType(c, "RVR") -> HandleVoteResponse(b, DecodeVoteResponse("RVR", c, a, b), keep)
      [] IsType(c, "AE")  -> HandleAppendEntries(b, DecodeAppend(c, a, b), keep)
      [] IsType(c, "AER") -> HandleAppendResponse(b, DecodeAppendResponse(c, a, b), keep)
      [] IsType(c, "IS")  -> HandleInstallSnapshot(b, DecodeSnapshot(c, a, b), keep)
      [] IsType(c, "ISR") -> HandleSnapshotResponse(b, DecodeSnapshotResponse(c, a, b), keep)
      [] IsType(c, "RP")  -> MaxReads > 0 /\ HandleReadProbe(b, DecodeReadProbe(c, a, b), keep)
      [] IsType(c, "RA")  -> MaxReads > 0 /\ HandleReadAck(b, DecodeReadAck(c, a, b), keep)

\* b's inbox: entry k is slot InboxSlot(k) of the row from InboxSource(k),
\* rows in a fixed server order; each message to b is one nonempty entry, at
\* or before InboxLast(b), the last nonempty one (0 for none). A receipt
\* ranges over <<entry, keep>> in (1..InboxLast(b)) \X (0..Bit(Duplicates)), a
\* product of ranges with a runtime end, which warpspec walks in one loop per
\* receiver, the source a runtime value, rather than generating each handler
\* once per source, slot and keep. The set of receipts, and so the state
\* graph, is the same for any order.
ServerOrder == CHOOSE f \in [1..Cardinality(Server) -> Server] : Range(f) = Server
InboxSize == Cardinality(Server) * MaxInFlight
InboxSource(k) == ServerOrder[((k - 1) \div MaxInFlight) + 1]
InboxSlot(k) == ((k - 1) % MaxInFlight) + 1
\* b's own row is always empty (TypeOK); testing the source first lets an
\* unrolled entry from b fold away.
InboxFull(b, k) == InboxSource(k) # b /\ messages.slot[InboxSource(k)][b][InboxSlot(k)] # NoMessage
InboxLast(b) ==
    IF \E k \in 1..InboxSize : InboxFull(b, k)
    THEN CHOOSE k \in 1..InboxSize : InboxFull(b, k) /\ \A l \in (k + 1)..InboxSize : ~InboxFull(b, l)
    ELSE 0

----
Next ==
    \/ \E s \in Server :
        \/ Timeout(s) \/ LapseContact(s) \/ ClientRequest(s) \/ ReadStart(s)
        \/ CreateSnapshot(s)
        \/ Restarts /\ Restart(s)
        \/ \E p \in Server :
            \/ SendPreVote(s, p) \/ SendRequestVote(s, p) \/ SendAppend(s, p) \/ SendReadProbe(s, p)
    \/ \E b \in Server : \E k \in 1..InboxLast(b) :
        InboxFull(b, k) /\ DropMessage(InboxSource(k), b, InboxSlot(k))
    \/ \E b \in Server : \E e \in (1..InboxLast(b)) \X (0..Bit(Duplicates)) :
        LET a == InboxSource(e[1])
            i == InboxSlot(e[1])
        IN /\ InboxFull(b, e[1])
           /\ Receive(messages.slot[a][b][i], a, b, e[2] = 1)

Spec == Init /\ [][Next]_vars

Symmetry == Permutations(Server)

----
\* Safety properties (Raft paper Figure 3 and ReadIndex, dissertation 6.4).

\* At most one leader per term (no two servers lead the same term at once).
ElectionSafety ==
    \A s, t \in Server :
        role[s] = Leader /\ role[t] = Leader /\ currentTerm[s] = currentTerm[t] => s = t

\* Logs that agree at an index agree on the whole prefix through it.
LogMatching ==
    \A s, t \in Server :
        \A i \in 1..Min(Len(log[s]), Len(log[t])) :
            log[s][i] = log[t][i] => Prefix(log[s], i) = Prefix(log[t], i)

\* Every entry committed in a term no later than a leader's term is in that
\* leader's log at the same index.
LeaderCompleteness ==
    \A s \in Server : role[s] = Leader =>
        \A e \in committed : e[3] <= currentTerm[s] =>
            e[1] <= Len(log[s]) /\ log[s][e[1]] = e[2]

\* No two state machines (across servers, restarts, snapshot restores and
\* time) are ever handed different entries at one index.
StateMachineSafety ==
    \A a, b \in applied : a[1] = b[1] => a[2] = b[2]

\* A completed ReadIndex read observes every index committed (and therefore
\* acknowledged to a client) before the read started.
ReadIndexLinearizable ==
    \A r \in reads : r.observed >= r.mustObserve

\* Local durable structure (validate_replica_state).
CommitWithinLog ==
    \A s \in Server : snapIdx[s] <= commitIndex[s] /\ commitIndex[s] <= Len(log[s])

\* Leader stickiness (pre_vote::handle_request): in the rejoin scenario, where
\* every quiet member keeps hearing a leader that holds quorum contact, the
\* rejoiner restarts, times out and opens pre-vote rounds at will, yet no term
\* rises. r[verify molten.consensus.raft_leader_stickiness]
RejoinKeepsTerm ==
    Rejoiner # Nil => \A s \in Server : currentTerm[s] <= RejoinTerm

\* With PreVote off no pre-vote state ever moves, so the model's state graph is
\* the one without pre-vote, and its safety results carry over to pre-vote by
\* the projection argument in docs/raft-tla.md.
PreVoteOffIsInert ==
    ~PreVote => /\ \A s \in Server : preVotes[s] = {} /\ contact[s] = Nil
                /\ \A a, b \in Server : \A i \in Slots :
                       LET c == messages.slot[a][b][i]
                       IN c = NoMessage \/ (~IsType(c, "PV") /\ ~IsType(c, "PVR"))
====
