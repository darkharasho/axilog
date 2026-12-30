//! MPERF Milestone, Task 1: criterion measurement baseline.
//!
//! Pure measurement -- this file does not change any analysis/parsing code.
//! It benchmarks each stage of the axilog pipeline separately (decode ->
//! resolve -> analyze), plus the full pipeline through
//! `axilog_schema::build_report`, over the committed anonymized fixture
//! `fixtures/wvw-small.anon.zevtc` (always present, so this arm always
//! runs -- in CI and locally).
//!
//! A second, env-gated arm (`AXILOG_BENCH_LOG=<path>`) benchmarks the same
//! stages over a real, larger log a developer has locally. That file is
//! never committed (see `fixtures/local/` in `.gitignore` -- real logs
//! contain player account names, which is PII); when the env var is unset,
//! or points at a file that doesn't exist, this arm prints a note to
//! stderr and returns without registering any benchmark -- it never panics
//! and never fails the run, so `cargo bench` (and CI's `cargo bench --no-run`
//! / smoke run) stay green with no local log present.
//!
//! Bench location: this lives in `axilog-cli` rather than `axilog-core`
//! because the full pipeline needs `axilog_schema::build_report`, and
//! `axilog-cli` already depends on both `axilog-core` and `axilog-schema`
//! as regular dependencies -- benchmarking here adds exactly one new
//! dependency edge (criterion, dev-only) instead of introducing a new
//! axilog-core -> axilog-schema dev-dependency edge that doesn't exist
//! today.

use criterion::{criterion_group, criterion_main, Criterion};
use std::hint::black_box;

/// Committed, anonymized, always-available fixture (Task 5 / M2's
/// `anonymize` subcommand product). Resolved relative to this crate's
/// manifest dir so `cargo bench` works regardless of the invoking cwd.
const FIXTURE_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/wvw-small.anon.zevtc"
);

/// Registers `decode_raw` / `model::resolve` / `analysis::analyze` /
/// `full_pipeline` benchmarks under `group_name`, over `bytes`. Each stage
/// benchmark measures only its own stage's cost -- upstream stages are
/// computed once outside the `b.iter` closure and fed in by reference,
/// except `full_pipeline`, which intentionally redoes every stage inside
/// the closure to measure the whole thing end to end (matching what the
/// CLI's `axilog parse` actually does per invocation).
fn bench_pipeline(c: &mut Criterion, group_name: &str, bytes: &[u8], sample_size: Option<usize>) {
    let mut group = c.benchmark_group(group_name);
    if let Some(n) = sample_size {
        group.sample_size(n);
    }

    group.bench_function("decode_raw", |b| {
        b.iter(|| {
            let raw = axilog_core::evtc::decode_raw(black_box(bytes)).expect("decode_raw");
            black_box(raw)
        });
    });

    // The same log as `.axlog`, built once outside the timed loop, so the
    // two decode arms compare formats on identical content in one run.
    let evtc = axilog_core::evtc::inflate_zevtc(bytes).expect("inflate_zevtc");
    let axlog = axlog_format::write_axlog(
        &axlog_format::from_evtc_bytes(&evtc, axlog_format::Meta::default())
            .expect("from_evtc_bytes"),
    )
    .expect("write_axlog");
    eprintln!(
        "{group_name}: .zevtc {} bytes, .axlog {} bytes",
        bytes.len(),
        axlog.len()
    );

    group.bench_function("decode_raw (.axlog)", |b| {
        b.iter(|| {
            let raw = axilog_core::evtc::decode_raw(black_box(&axlog)).expect("decode_raw .axlog");
            black_box(raw)
        });
    });

    // Encode cost: what a writer (axidps, `axilog convert`) pays per fight, from the parsed
    // EVTC to `.axlog` bytes. Parsing the EVTC is outside the timed loop.
    let parsed = axlog_format::from_evtc_bytes(&evtc, axlog_format::Meta::default())
        .expect("from_evtc_bytes");
    group.bench_function("write_axlog", |b| {
        b.iter(|| {
            let out = axlog_format::write_axlog(black_box(&parsed)).expect("write_axlog");
            black_box(out)
        });
    });

    let raw = axilog_core::evtc::decode_raw(bytes).expect("decode_raw");

    group.bench_function("model::resolve", |b| {
        b.iter(|| {
            let enc = axilog_core::model::resolve(black_box(&raw));
            black_box(enc)
        });
    });

    let enc = axilog_core::model::resolve(&raw);

    group.bench_function("analysis::analyze", |b| {
        b.iter(|| {
            let metrics = axilog_core::analysis::analyze(black_box(&enc), black_box(&raw));
            black_box(metrics)
        });
    });

    // Passes every parse runs after `analyze` with no flags set. They live
    // outside `full_pipeline`, so time the two that scale worst on their own.
    group.bench_function("replay::build_activity_intervals", |b| {
        b.iter(|| {
            black_box(axilog_core::analysis::replay::build_activity_intervals(
                black_box(&raw),
                black_box(&enc),
            ))
        });
    });

    group.bench_function("squad_buffs::build", |b| {
        b.iter(|| {
            black_box(axilog_core::analysis::squad_buffs::build(black_box(&raw), black_box(&enc)))
        });
    });

    // The whole shared entry point (`axilog parse` and both SDKs), so a slow
    // always-on pass cannot hide from the harness again.
    group.bench_function("parse_report_v1 (no flags)", |b| {
        b.iter(|| {
            let opts = axilog_api::ParseOpts::default();
            black_box(axilog_api::parse_report_v1(black_box(bytes), &opts, None).expect("parse"))
        });
    });

    group.bench_function("full_pipeline (decode+resolve+analyze+build_report)", |b| {
        b.iter(|| {
            let raw = axilog_core::evtc::decode_raw(black_box(bytes)).expect("decode_raw");
            let enc = axilog_core::model::resolve(&raw);
            let metrics = axilog_core::analysis::analyze(&enc, &raw);
            // Full pipeline, always-on path: no replay/missiles blocks, and
            // every opt-in Report field (skill_damage/timeseries/rotation)
            // off, matching a plain `axilog parse` with no flags -- see the
            // task brief's instruction to pass None/false for opt-in
            // blocks so this measures the always-on path.
            let report = axilog_schema::build_report(
                &enc, &metrics, "bench", None, None, false, false, false, None,
            );
            black_box(report)
        });
    });

    group.finish();
}

fn bench_fixture(c: &mut Criterion) {
    let bytes = std::fs::read(FIXTURE_PATH)
        .unwrap_or_else(|e| panic!("read committed fixture {FIXTURE_PATH}: {e}"));
    bench_pipeline(c, "fixture/wvw-small", &bytes, None);
}

/// Env-gated real-log arm. See module doc comment for the PII/gitignore
/// rationale and the "skip cleanly" contract.
fn bench_real_log(c: &mut Criterion) {
    let path = match std::env::var("AXILOG_BENCH_LOG") {
        Ok(p) => p,
        Err(_) => {
            eprintln!("AXILOG_BENCH_LOG not set -- skipping real-log benchmark arm");
            return;
        }
    };
    if !std::path::Path::new(&path).exists() {
        eprintln!("AXILOG_BENCH_LOG={path} does not exist -- skipping real-log benchmark arm");
        return;
    }
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("AXILOG_BENCH_LOG={path} could not be read ({e}) -- skipping real-log benchmark arm");
            return;
        }
    };
    // Real logs are much larger (the milestone brief references a 583k-event
    // local log) -- a lower sample size keeps a full `cargo bench` run
    // finishing in a reasonable time locally.
    bench_pipeline(c, "real_log", &bytes, Some(10));
}

criterion_group!(benches, bench_fixture, bench_real_log);
criterion_main!(benches);
