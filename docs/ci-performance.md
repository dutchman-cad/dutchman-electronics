# Pull request CI timing

We run formatting and Clippy independently of Rust tests. The `test` check
requires both linting and every Rust test job to succeed, including after a
failure or cancellation. No path filters or test assertions changed.

The `lint` job keeps every check the single job had: the fuzz crate format and
Clippy checks, the `altium-diff` tests, and workspace Clippy with `--locked`.
Each Rust test job downloads the Eagle fixture boards first and sets
`DUTCHMAN_EAGLE_BOARDS`, as the single job did.

## Work distribution

| Previous job | New jobs | Expected wall time, excluding setup |
|---|---|---|
| `test`: formatting + Clippy + all Rust tests | `lint`, `rust-tests (readers)`, `rust-tests (module)`, four CLI shards; `test` collects their results | Maximum of the independent jobs, instead of their sum |
| CLI integration tests, about 350 s in the reported baseline | `cli-0` through `cli-3` | Ideal balanced estimate: about 88 s each; actual time depends on the longest test and distribution |
| `altium-bodies`: release compilation + Python checks + comparisons | Shared `release-tools`, then the same checks and comparisons | Shared build time + original checking time + artifact transfer |
| `board-step-readers`: release compilation + two sequential reader versions | Shared `release-tools`, then one job per reader version | Shared build time + maximum of the two version times + artifact transfer |
| `layer-compare` | Unchanged | Unchanged |
| `provenance` and conditional release workflow | Unchanged | Unchanged |

The 350 s baseline was supplied with the task; it is not a new measurement.
The 88 s figure is a division estimate, not a measured result or guarantee.
We cannot rank the remaining jobs or individual tests without completed timing
results. Whole-workflow savings depend on which job is on the critical path.

The CLI runner uses stable Rust's test listing and runs each discovered test
by exact name. Sorted names are distributed round-robin, including newly added
tests. Each shard runs two tests at a time. It writes per-test seconds, failures,
and total execution time to `cli-timings-<index>.json`, retained as artifacts,
and lists the slowest tests first in the job summary. These measurements exclude
compilation. They make imbalance and regressions visible without nightly Rust
or an additional test runner.

Reader crates retain Cargo's normal test and doctest selection. The module job
runs libraries, binaries, examples, every non-CLI integration target discovered
from Cargo metadata, and doctests. Ignored tests remain ignored; the explicit
measurement commands and nightly fuzz schedule remain unchanged. Windows and
macOS retain their original checks and triggers.

## Build and cache costs

We compile the release module and the two helper examples once, then transfer
them to the body comparison and both reader jobs. The sphere check accepts a
prebuilt example; its existing compile-and-run fallback remains available.
Both SolidCraft versions still check every board, component, plating tube, and
generated sphere with the same assertions and cadmpeg checks.

Rust test jobs have separate cache keys so their target selections do not
compete to save the same cache entry. Cold caches require repeated debug
compilation across the test jobs, and more simultaneous runners are needed.
The shared release build reduces duplicate compilation, but artifact transfer
and scheduling add overhead. Compare warm and cold workflow durations before
claiming a measured overall improvement.
