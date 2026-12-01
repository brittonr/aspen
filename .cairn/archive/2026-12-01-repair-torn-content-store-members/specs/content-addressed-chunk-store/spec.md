# Content-addressed chunk store deltas

## ADDED Requirements

### Requirement: Immutable chunk-store members survive a crash whole or are repaired
r[molten.chunk_store.torn_member_repair] The chunk store MUST create new immutable members (chunks, manifests, metadata, Iroh blobs and tickets) through a synchronized stage published without replacement, so a crash leaves a member absent or whole. When a put, publish, sync or fetch writes a member that exists with bytes that are a proper prefix of the expected bytes, including an empty member, it MUST replace the member through a synchronized replacing stage and MUST index a `torn-member-repair` receipt naming the member ref and the torn and expected lengths; a repaired put chunk MUST NOT count as a dedup hit. An existing member holding any other bytes MUST be denied with the existing error and left unchanged, an intact member MUST record no repair, and reads MUST NOT repair a member.

#### Scenario: Torn manifest, chunk and blob members are repaired
- GIVEN an empty manifest member, a truncated chunk member and a truncated Iroh blob member
- WHEN the same object is put again and published again
- THEN each member holds its expected bytes, the object reads back, and one repair receipt per member names its torn length
- AND no publication stage remains in the member directories.

#### Scenario: Sync and fetch repair a torn destination
- GIVEN a destination whose manifest member is empty and whose chunk member holds a prefix of the chunk after an earlier sync or fetch
- WHEN the manifest is synced or fetched again
- THEN the chunk is copied as missing, both members hold their expected bytes, and one repair receipt per member names its torn length
- AND a short destination chunk that is not a prefix is denied and left unchanged.

#### Scenario: Other bytes are still denied
- GIVEN a chunk member holding altered, shorter non-prefix, zero-filled or longer bytes, a manifest member holding another value, or an altered Iroh blob
- WHEN the object is put or published again
- THEN the operation fails with the existing error and the member is unchanged.

#### Scenario: Reads do not repair
- GIVEN an empty chunk member
- WHEN the object is read or verified
- THEN the operation fails and the member stays empty.
