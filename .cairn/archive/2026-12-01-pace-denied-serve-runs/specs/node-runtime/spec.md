# Node runtime deltas

## ADDED Requirements

### Requirement: A local serve run that ends early and idle is paced
r[molten.node.control_service_denied_run_pacing] A local `node serve` run that returns its service-run receipt before using all its ticks, having delivered no ingress and processed no request, and not at the stop marker or a shutdown, MUST NOT return sooner than one tick interval after it began. This includes a denial before ticking because a control-service lock exists or a supervisor's restart bound is spent, a failed stop-marker scan, and a run whose ingress scan or control loop fails on a tick. The wait MUST go through the injectable clock port, MUST poll the stop marker at most every 100 ms and end on it, MUST treat an unreadable marker as absent, and MUST NOT end on pending ingress or a pending control request. A stop marker present when the wait begins MUST end it at once. The run MUST still write its receipts and keep its exit status; a lock denial MUST keep the same receipt ref for the same inputs. A run that did work or ran all its ticks MUST NOT gain any wait. A run that returns an error and the live listener's single drain tick are not held.

#### Scenario: A lock bound to another startup denies each run after one interval
- GIVEN a running node whose control-service lock binds an earlier startup and a fake clock that advances only when the service sleeps
- WHEN two serve runs are served back to back
- THEN each is denied with zero ticks and the clock advances exactly one interval per run
- AND both runs write the same deny receipt ref, and the lock remains.

#### Scenario: Pending work does not end the wait, and a restart-bound denial is paced
- GIVEN a lock denial with a pending ingress envelope or a pending control request, or a supervisor policy whose restart bound is spent
- WHEN the run is served
- THEN it is denied with zero ticks, delivers nothing, and the clock advances exactly one interval.

#### Scenario: A run that fails on a tick or cannot read its marker is paced
- GIVEN an unparsable envelope in the ingress topic, or a stop marker path whose parent is a regular file
- WHEN a run of many ticks is served
- THEN it is denied after one tick (ingress) or zero ticks (marker) and the clock advances exactly one interval.

#### Scenario: The stop marker ends the wait
- GIVEN a denied run with a stop marker that appears 300 ms into the wait
- WHEN the run is served
- THEN it returns at 300 ms.

#### Scenario: A marker present at start does not wait
- GIVEN a denied run whose stop marker already exists
- WHEN the run is served
- THEN it returns without sleeping.

#### Scenario: A run that did work or ran all its ticks is unchanged
- GIVEN an idle node
- WHEN a one-tick run is served
- THEN it passes without sleeping, and the idle and busy pacing tests of the paced control service hold unchanged.
