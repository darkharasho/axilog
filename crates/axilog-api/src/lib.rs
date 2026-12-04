//! The one place bytes become a native `ReportV1`.
//!
//! Both `axilog-node` and `axilog-cli` previously hand-rolled this
//! sequence independently; a third consumer (`arcdps-axipulse`) made the
//! drift risk concrete. The native paths now share this function; the
//! ei-json paths and `axilog-py` still carry their own sequence.

pub mod project;
pub mod results;

pub use axilog_core::evtc::EvtcError;
pub use axilog_schema::v1;

/// Per-call parse settings. Mirrors the Node SDK's `ParseOptions`
/// field-for-field, including `everything`'s union semantics.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ParseOpts {
    pub replay: bool,
    pub skill_damage: bool,
    pub timeseries: bool,
    pub missiles: bool,
    pub rotation: bool,
    pub modifiers: bool,
    /// Every analysis pass this build knows about. A UNION with the
    /// individual flags, never an override -- a consumer that sets this
    /// keeps getting complete documents as later milestones add passes.
    pub everything: bool,
}

impl ParseOpts {
    pub fn everything() -> Self {
        Self { everything: true, ..Default::default() }
    }
    pub(crate) fn want_replay(&self) -> bool { self.replay || self.everything }
    pub(crate) fn want_skill_damage(&self) -> bool { self.skill_damage || self.everything }
    pub(crate) fn want_timeseries(&self) -> bool { self.timeseries || self.everything }
    pub(crate) fn want_missiles(&self) -> bool { self.missiles || self.everything }
    pub(crate) fn want_rotation(&self) -> bool { self.rotation || self.everything }
    pub(crate) fn want_modifiers(&self) -> bool { self.modifiers || self.everything }
}

/// Parse `.evtc`/`.zevtc` bytes into the native 1.0 container.
///
/// `generated_from` is the origin file NAME, never a full path -- paths
/// are environment-specific and routinely contain a user name, which the
/// PII policy scrubs.
pub fn parse_report_v1(
    bytes: &[u8],
    opts: &ParseOpts,
    generated_from: Option<&str>,
) -> Result<v1::ReportV1, axilog_core::evtc::EvtcError> {
    analyze_bytes(bytes, opts, generated_from, false).map(|a| a.report)
}

/// One decode and one analysis, carrying everything either renderer needs.
///
/// `report` is the native 1.0 container; `ei_replay` is the one ei-json
/// input the native document deliberately does not model (combat-replay
/// positions in EI's shape -- see `axilog_ei::EiReplayInput`).
pub struct Analysis {
    pub report: v1::ReportV1,
    /// `Some` only when the analysis was run `for_ei` with `opts.replay`
    /// (or `everything`) set.
    pub ei_replay: Option<axilog_core::analysis::ei_replay::EiReplay>,
}

impl Analysis {
    /// Drops the parts of `report` that only the ei-json renderer asked
    /// for, leaving exactly what [`parse_report_v1`] would have returned
    /// for the same bytes and options.
    ///
    /// Today that is the damage-modifier per-target split
    /// (`blocks.damage_mods.by_entity.*.per_target`): the ei-json path
    /// computes it for `damageModifiersTarget`, the native path never
    /// does. It is a strict add-on -- the whole-fight rows, `meta`,
    /// `personal` and the catalog entries are identical either way (a
    /// per-target row only exists alongside its whole-fight row), so
    /// clearing the maps is enough. Call it AFTER rendering ei-json.
    pub fn strip_ei_only(&mut self) {
        if let Some(mods) = self.report.blocks.damage_mods.as_mut() {
            for entity in mods.by_entity.0.values_mut() {
                entity.per_target.clear();
            }
        }
    }
}

/// The shared pipeline behind [`parse_report_v1`] and the Node SDK's
/// ei-json / one-call entry points.
///
/// `for_ei` adds the two ei-json-only inputs: the damage-modifier
/// per-target split (when `modifiers` is on) and the EI-shaped replay
/// (when `replay` is on). With `for_ei == false` the result is exactly
/// [`parse_report_v1`]'s; with `for_ei == true`,
/// [`Analysis::strip_ei_only`] brings `report` back to that.
///
/// The `InstidRegistry` (a full scan of `raw.events`) is built once here
/// and shared by `analyze` and every optional pass that needs one; before
/// this they each built a private copy (up to ~10 per `everything` parse).
pub fn analyze_bytes(
    bytes: &[u8],
    opts: &ParseOpts,
    generated_from: Option<&str>,
    for_ei: bool,
) -> Result<Analysis, axilog_core::evtc::EvtcError> {
    let want_replay = opts.want_replay();
    let want_skill_damage = opts.want_skill_damage();
    let want_timeseries = opts.want_timeseries();
    let want_missiles = opts.want_missiles();
    let want_rotation = opts.want_rotation();
    let want_modifiers = opts.want_modifiers();

    // --- body copied verbatim from axilog-node's
    // --- build_report_v1_from_bytes, minus its `.map_err(napi_err)`.
    let (raw, axlog_meta) = axilog_core::evtc::decode_raw_with_meta(bytes)?;
    let input_format = axlog_meta.is_some().then(|| "axlog".to_string());
    let enc = axilog_core::model::resolve(&raw);
    let registry = axilog_core::analysis::damage::InstidRegistry::build(&raw);
    let metrics = axilog_core::analysis::analyze_with_registry(&enc, &raw, &registry);
    let replay = want_replay.then(|| {
        axilog_core::analysis::replay::build_replay(
            &raw,
            &enc,
            axilog_core::analysis::replay::DEFAULT_POLL_MS,
        )
    });
    let missiles = want_missiles
        .then(|| axilog_core::analysis::missiles::build_missiles(&raw, &enc));
    // Native path: whole-fight only -- the per-target split has no native
    // counterpart on this path -- it is the expensive half, and only the
    // ei-json builder below asks for it (absorption Task 13 gave it a native
    // home on `blocks.damage_mods`, but not a reason to always pay for it).
    // The ei-json path additionally asks for the per-target split
    // (`damageModifiersTarget`); `Analysis::strip_ei_only` removes it again.
    let damage_mods = want_modifiers.then(|| {
        axilog_core::analysis::damage_mods::evaluate_catalog_full(&raw, &registry, &enc, for_ei)
    });
    // Side-channel absorption Task 6: these two passes were previously run
    // only on the ei-json path, so the NATIVE path emitted no `minions`
    // block and no `healthPercents` even when the caller asked for the
    // gates that produce them. They are native blocks now, so they run
    // here on the same options that gate them everywhere else.
    let minion_rollups =
        want_skill_damage
            .then(|| axilog_core::analysis::minions::build_with_registry(&raw, &registry, &enc));
    let health_percents =
        want_timeseries.then(|| axilog_core::analysis::health::ei_health_percents(&raw, &enc));
    // Tasks 7 and 8, same story: enemy per-skill damage and the per-enemy
    // outgoing series now land on the native `damage` and `series` blocks,
    // so the native path has to run both passes too. The addr set and the
    // representative fold are shared, and built at most once.
    let enemy_sets = (want_skill_damage || want_timeseries).then(|| {
        let enemies: std::collections::BTreeSet<u64> =
            enc.enemies.iter().flat_map(|e| e.agent_addrs.iter().copied()).collect();
        let rep: std::collections::BTreeMap<u64, u64> = enc
            .enemies
            .iter()
            .flat_map(|e| e.agent_addrs.iter().map(move |&a| (a, e.id)))
            .collect();
        (enemies, rep)
    });
    let enemy_dist = enemy_sets
        .as_ref()
        .filter(|_| want_skill_damage)
        .map(|(en, rep)| axilog_core::analysis::skill_damage::build_enemy_dist(&raw, en, rep));
    let enemy_series = enemy_sets.as_ref().filter(|_| want_timeseries).map(|(en, rep)| {
        axilog_core::analysis::timeseries::build_enemy_series(
            &enc,
            &raw,
            &registry,
            en,
            rep,
        )
    });
    // Task 9, same story again: the outcome columns are native now, so the
    // native path runs the pass on the gate that produces them.
    let dist_outcomes =
        want_skill_damage.then(|| {
            axilog_core::analysis::dist_outcomes::build_for_encounter(&raw, &registry, &enc)
        });
    // Task 11: ungated on purpose. `blocks.replay.by_entity` is the
    // always-on half of that block, so the native document carries
    // down/dead intervals whether or not positions were asked for.
    let activity = axilog_core::analysis::replay::build_activity_intervals(&raw, &enc);
    let replay_extras = axilog_core::analysis::replay_extras::build(&raw);
    // Task 10, the last of the same story: one pass, two families, two
    // flags -- so it runs on EITHER gate and each `Passes` field is
    // re-filtered to the flag that family actually rides.
    let healing_detail = (want_skill_damage || want_timeseries)
        .then(|| axilog_core::analysis::healing_detail::build_with_registry(&raw, &registry, &enc))
        .flatten();
    // CC-strip-timelines Task 4: the per-player 1s CC/strip lanes on
    // `blocks.series.by_entity`. Gated on `--timeseries` because it is NOT
    // cheap: `build_from` derives an `InstidRegistry` (a full pass over
    // `raw.events`) and the pass itself makes several more scans on top of
    // that. Only the three address folds it also does are cheap.
    let entity_series = want_timeseries
        .then(|| {
            axilog_core::analysis::entity_series::build_from_with_registry(
                &enc, &raw, &metrics, &registry,
            )
        });
    let report = axilog_schema::build_report(
        &enc, &metrics, env!("CARGO_PKG_VERSION"), replay.as_ref(), missiles.as_ref(),
        want_skill_damage, want_timeseries, want_rotation, damage_mods.as_ref(),
    );
    // Task 12: the native path needs these too -- they feed
    // `blocks.boons`/`blocks.conditions`, not just the ei-json adapter.
    let boon_states = want_timeseries
        .then(|| axilog_core::analysis::buffs::states::build(&raw, &enc, &metrics.boons));
    let target_conditions = want_timeseries.then(|| {
        axilog_core::analysis::target_conditions::build_with_registry(&raw, &registry, &enc)
    });
    let self_effects = want_timeseries.then(|| {
        axilog_core::analysis::self_effects::build_with_registry(&raw, &registry, &enc)
    });
    // Always-on, like `activity` above: this pass emits uptime only, at
    // the cost `blocks.boons`' own always-on half already carries. Gating
    // it would empty axibridge's Special Buffs and Sigil/Relic sections on
    // every default parse.
    let squad_buffs =
        axilog_core::analysis::squad_buffs::build_with_registry(&raw, &registry, &enc);
    // The attributed detail behind `received_cc_count` and the `cc_taken`
    // lane -- which skill landed each incoming CC, from whom, and when.
    // Gated with the lane it decomposes (see `Passes::cc_taken_events`).
    let cc_taken_events =
        want_timeseries.then(|| axilog_core::analysis::cc::taken_events_for(&enc, &raw));
    // Always-on, like `activity`/`squad_buffs` above: one linear scan of
    // `raw.events` with no per-event allocation.
    let focus = axilog_core::analysis::focus::build(&enc, &raw);
    // ei-json only: GW2EI's own combat-replay surface (M15 Task 3), the
    // one input the native document does not model.
    let ei_replay = (for_ei && want_replay)
        .then(|| axilog_core::analysis::ei_replay::build_ei_replay_auto(&raw, &enc));
    let mut report = axilog_schema::v1::build_report_v1(
        &enc,
        &metrics,
        &report,
        env!("CARGO_PKG_VERSION"),
        generated_from,
        &axilog_schema::v1::Passes {
            damage_mods: damage_mods.as_ref(),
            minions: minion_rollups.as_ref(),
            health_percents: health_percents.as_ref(),
            enemy_dist: enemy_dist.as_ref(),
            enemy_series: enemy_series.as_ref(),
            dist_outcomes: dist_outcomes.as_ref(),
            healing_detail: healing_detail.as_ref().filter(|_| want_skill_damage),
            healing_series: healing_detail.as_ref().filter(|_| want_timeseries),
            entity_series: entity_series.as_ref(),
            activity: Some(&activity),
            replay_extras: Some(&replay_extras),
            boon_states: boon_states.as_ref(),
            target_conditions: target_conditions.as_ref(),
            self_effects: self_effects.as_ref(),
            squad_buffs: Some(&squad_buffs),
            cc_taken_events: cc_taken_events.as_deref(),
            focus: Some(&focus),
        },
    );
    report.axilog.input_format = input_format;
    report.attach_squad(bytes, raw.events.last().map(|e| e.time).unwrap_or(0));
    report.attach_revives(&raw, &enc);
    report.attach_targets_and_stats(bytes, &enc, raw.events.last().map(|e| e.time).unwrap_or(0));
    Ok(Analysis { report, ei_replay })
}

/// Which documents [`render`] produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outputs {
    pub native: bool,
    pub ei: bool,
}

/// The documents [`render`] produced; `None` for an output not asked for.
pub struct Rendered {
    pub native: Option<v1::ReportV1>,
    pub ei: Option<serde_json::Value>,
}

/// One decode and one analysis, then each asked-for output rendered from it.
///
/// The analysis runs `for_ei` exactly when `outputs.ei` is set. ei-json is
/// rendered first; [`Analysis::strip_ei_only`] then removes the ei-only
/// extras so `native` is exactly [`parse_report_v1`]'s document.
pub fn render(
    bytes: &[u8],
    opts: &ParseOpts,
    outputs: Outputs,
    generated_from: Option<&str>,
) -> Result<Rendered, EvtcError> {
    let mut a = analyze_bytes(bytes, opts, generated_from, outputs.ei)?;
    let ei = outputs
        .ei
        .then(|| axilog_ei::to_ei_json(&a.report, a.ei_replay.take().as_ref()));
    let native = outputs.native.then(|| {
        a.strip_ei_only();
        a.report
    });
    Ok(Rendered { native, ei })
}

/// serde_json's compact formatter, except that an `f32` is written as the
/// `f64` it widens to. The object outputs go through `serde_json::Value`,
/// which stores every float as `f64`, so a position `-8385.735_f32` reaches
/// JS as `-8385.7353515625`. Writing the short `f32` form would make
/// `JSON.parse(raw)` disagree with the non-raw result in the low digits.
struct WidenF32;

impl serde_json::ser::Formatter for WidenF32 {
    fn write_f32<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        value: f32,
    ) -> std::io::Result<()> {
        self.write_f64(writer, f64::from(value))
    }
}

/// Compact JSON for `value`, with every `f32` written as its widened `f64`.
pub fn json_bytes<T: serde::Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, serde_json::Error> {
    let mut out = Vec::with_capacity(1 << 20);
    let mut ser = serde_json::Serializer::with_formatter(&mut out, WidenF32);
    value.serialize(&mut ser)?;
    Ok(out)
}
