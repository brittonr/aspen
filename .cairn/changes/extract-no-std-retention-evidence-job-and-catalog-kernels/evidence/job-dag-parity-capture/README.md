# Job DAG parity capture at `6c0716b44`

The pins in `crates/molten-job-dag-core/src/tests/parity/pins.rs` and
`src/job/dag/tests/parity/pins/` come from the root test `job_dag_parity_capture`, run against
the pre-extraction root job DAG at commit `6c0716b44`. That test lived only in a scratch copy of
the base tree; this directory keeps it so anyone can regenerate the pins.

| File | Content |
| --- | --- |
| `capture.rs` | The capture test, a `mod parity_capture` that prints one `PARITY <row> <value>` line per row. It builds fixed literal inputs (no clock, entropy or paths in any value) and calls the base shell's private builders, so it must be included in the base's `mod tests` scope. |
| `p022-include.patch` | The one-line include that adds `capture.rs` to the `mod tests` block in `src/job/parts/dag/p022/body.rs`. |
| `capture-output.txt` | The 189 `PARITY` lines the capture printed. Two runs printed identical lines. |

## Regenerate

From the repository root, with `<scratch>` an empty directory:

```sh
git archive 6c0716b44 | tar -x -C <scratch>
evidence=.cairn/changes/extract-no-std-retention-evidence-job-and-catalog-kernels/evidence/job-dag-parity-capture
mkdir -p <scratch>/src/job/parts/dag/tests/m000/capture
cp "$evidence/capture.rs" <scratch>/src/job/parts/dag/tests/m000/capture/body.rs
patch -d <scratch> -p1 < "$evidence/p022-include.patch"
cd <scratch>
cargo test -p molten --lib job_dag_parity_capture -- --nocapture | grep '^PARITY ' > capture-output.txt
```

Compare the result with `capture-output.txt` here. Each pin table entry `(row, value)` must equal
the line `PARITY row value`. The kernel's table holds the 98 pure rows. The root tables hold the
shell-only rows: selected-sequence values, local runs and their memo keys, the tool ref, the
loopbacks and the worker delivery envelope.
