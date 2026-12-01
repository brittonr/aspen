# Artifact registry deltas

## ADDED Requirements

### Requirement: Ledger content members survive a crash whole or are repaired
r[molten.artifacts.local_evidence_ledger.torn_member_repair] The local evidence ledger MUST create a new content member through a synchronized stage published without replacement, so a crash leaves the member absent or holding all of its canonical bytes. When an import finds an existing member whose bytes are a proper prefix of the artifact's canonical bytes, including an empty member, it MUST replace the member with the canonical bytes through a synchronized replacing stage, MUST report the repair in the import result, and MUST add a `torn-member-repair` check and the torn and canonical lengths to the import receipt. An existing member holding any other bytes MUST be denied as before and left unchanged, an intact member MUST be left untouched with an unchanged receipt, and ledger reads MUST NOT repair a member.

#### Scenario: An empty or truncated member is repaired on import
- GIVEN a ledger content member left empty or holding a proper prefix of an artifact's canonical bytes
- WHEN the artifact is imported
- THEN the member holds the canonical bytes and reads back as the artifact
- AND the import result and its receipt name the repair and the torn length
- AND no publication stage remains in the content directory.

#### Scenario: Other bytes are still denied
- GIVEN a member holding bytes of another value, same-length altered or zero-filled bytes, or the canonical bytes followed by more bytes
- WHEN the artifact is imported
- THEN the import fails and the member is unchanged.

#### Scenario: A serve run after a power loss is not wedged
- GIVEN a node whose served heartbeat left its ledger member zero-length
- WHEN a later serve run on the same startup imports the same heartbeat
- THEN the run passes and the member is repaired.

#### Scenario: Reads do not repair
- GIVEN an empty ledger member
- WHEN the artifact is read by ref
- THEN the read fails and the member stays empty.
