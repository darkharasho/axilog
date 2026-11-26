//! `run_sim` is public so callers outside the crate (axidps's live boon
//! tracker) can run Regeneration through `HealingLogic`, exactly as
//! `simulate_boon_generation_ms` does, instead of `run_segments`' queue
//! logic.

use axilog_core::analysis::buffs::events::{BuffEvent, BuffEventKind};
use axilog_core::analysis::buffs::generation::{run_segments, run_sim};
use axilog_core::analysis::buffs::REGENERATION;

fn apply(time: u64, src: u64, duration_ms: u32) -> BuffEvent {
    BuffEvent {
        time,
        buff_id: REGENERATION,
        owner: 1,
        agent: src,
        buff_instance: 0,
        kind: BuffEventKind::Apply {
            duration_ms,
            is_shields: false,
        },
    }
}

/// Three sources overstack a capacity-2 Regeneration. Under the queue the
/// 900-healing source's stack never ticks; `HealingLogic` sorts by healing
/// power, so it does.
fn overstacked() -> Vec<BuffEvent> {
    vec![
        apply(0, 10, 8_000),
        apply(100, 20, 2_000),
        apply(200, 30, 6_000),
    ]
}

fn healing(addr: u64) -> i16 {
    match addr {
        10 => 300,
        20 => 900,
        _ => 100,
    }
}

#[test]
fn queue_mode_is_run_segments() {
    let sim = run_sim(overstacked(), 2, false, 20_000, false, &|_| 0);
    assert_eq!(sim.segments, run_segments(overstacked(), 2, false, 20_000));
}

#[test]
fn regeneration_mode_uses_healing_logic() {
    let queue = run_sim(overstacked(), 2, false, 20_000, false, &healing);
    let heal = run_sim(overstacked(), 2, false, 20_000, true, &healing);
    let held = |segs: &[axilog_core::analysis::buffs::generation::HeldSegment], src| {
        segs.iter()
            .filter(|s| s.source == src)
            .map(|s| s.end - s.start)
            .sum::<u64>()
    };
    assert_ne!(queue.segments, heal.segments);
    assert!(held(&heal.segments, 20) > held(&queue.segments, 20));
}
