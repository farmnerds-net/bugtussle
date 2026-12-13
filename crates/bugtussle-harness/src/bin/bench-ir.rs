//! Runs one benchmark workload once, for counting instructions.
//!
//! `scripts/bench.sh` runs this under callgrind twice per workload: once
//! with `run` and once with `dry`, which does the same preparation but none
//! of the measured work. The difference between the two instruction counts
//! is the cost of the work alone, free of process start-up and of generating
//! the input.
//!
//! ```text
//! bench-ir list          print each workload: name, input bytes, description
//! bench-ir run  <name>   prepare the workload and execute it
//! bench-ir dry  <name>   prepare the workload only
//! ```

use std::hint::black_box;
use std::process::ExitCode;

use bugtussle_harness::workload::{self, Workload};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["list"] => {
            for w in workload::ALL {
                println!("{}\t{}\t{}", w.name, w.input().len(), w.about);
            }
            ExitCode::SUCCESS
        }
        ["run", name] => with_workload(name, |w| {
            let (terminal, witness) = w.prepare().execute();
            black_box(witness);
            // Freeing the terminal is not part of the workload, and after a
            // run it holds far more than after a dry run. Leave both to the
            // exit of the process so the difference is the work alone.
            std::mem::forget(terminal);
        }),
        ["dry", name] => with_workload(name, |w| {
            std::mem::forget(black_box(w.prepare()));
        }),
        _ => {
            eprintln!("usage: bench-ir list | run <workload> | dry <workload>");
            ExitCode::from(2)
        }
    }
}

fn with_workload(name: &str, action: impl FnOnce(&Workload)) -> ExitCode {
    match workload::find(name) {
        Some(w) => {
            action(w);
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("bench-ir: no workload named {name:?}; `bench-ir list` prints the names");
            ExitCode::from(2)
        }
    }
}
