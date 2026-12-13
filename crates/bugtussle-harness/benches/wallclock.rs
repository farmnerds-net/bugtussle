//! Wall-clock benchmarks of the core, over the shared workloads.
//!
//! These are for a quiet machine: the Windows VM, or your own.
//!
//! ```text
//! cargo bench -p bugtussle-harness --bench wallclock
//! cargo bench -p bugtussle-harness --bench wallclock -- screen/plain_scroll
//! ```
//!
//! CI does not gate on these numbers, because a shared runner's timings move
//! by more than the 5% a regression is allowed. It gates on the instruction
//! counts from `scripts/bench.sh`, and only checks that these still run.

use bugtussle_harness::workload;
use criterion::{BatchSize, Criterion, Throughput, criterion_group, criterion_main};

fn core(c: &mut Criterion) {
    let mut group = c.benchmark_group("core");
    for w in workload::ALL {
        group.throughput(Throughput::Bytes(w.input().len() as u64));
        group.bench_function(w.name, |b| {
            // Preparation (generating the input, and for the reflow workload
            // filling the terminal) is outside the timing, and so is freeing
            // the terminal afterwards.
            b.iter_batched(
                || w.prepare(),
                |prepared| prepared.execute(),
                BatchSize::LargeInput,
            );
        });
    }
    group.finish();
}

criterion_group!(benches, core);
criterion_main!(benches);
