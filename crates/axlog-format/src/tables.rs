//! Columnar encodings of the EVTC agent, skill and event tables, plus the header.

use crate::columns::{ColumnReader, ColumnWriter, Scalar};
use crate::error::FormatError;
use crate::evtc::{EvtcAgent, EvtcEvent, EvtcHeader, EvtcSkill};
use std::borrow::Cow;

pub fn encode_head(h: &EvtcHeader, trailing: &[u8]) -> Result<Vec<u8>, FormatError> {
    let mut w = ColumnWriter::new(1);
    w.bytes("build", [h.build]);
    w.scalars("revision", [h.revision]);
    w.scalars("boss_id", [h.boss_id]);
    w.scalars("tail", [h.tail]);
    w.blob("trailing", trailing);
    w.finish()
}

pub fn decode_head(b: &[u8]) -> Result<(EvtcHeader, Vec<u8>), FormatError> {
    head_from(&ColumnReader::parse(b)?)
}

pub(crate) fn head_from(r: &ColumnReader<'_>) -> Result<(EvtcHeader, Vec<u8>), FormatError> {
    if r.rows() != 1 {
        return Err(FormatError::Corrupt("head section must have one row".into()));
    }
    fn one<T>(v: Vec<T>) -> T {
        v.into_iter().next().unwrap()
    }
    let header = EvtcHeader {
        build: one(r.bytes::<[u8; 8]>("build")?),
        revision: one(r.scalars::<u8>("revision")?),
        boss_id: one(r.scalars::<u16>("boss_id")?),
        tail: one(r.scalars::<u8>("tail")?),
    };
    Ok((header, r.blob("trailing")?.to_vec()))
}

pub fn encode_agents(a: &[EvtcAgent]) -> Result<Vec<u8>, FormatError> {
    let mut w = ColumnWriter::new(a.len());
    w.scalars("addr", a.iter().map(|x| x.addr));
    w.scalars("prof", a.iter().map(|x| x.prof));
    w.scalars("is_elite", a.iter().map(|x| x.is_elite));
    w.scalars("toughness", a.iter().map(|x| x.toughness));
    w.scalars("concentration", a.iter().map(|x| x.concentration));
    w.scalars("healing", a.iter().map(|x| x.healing));
    w.scalars("hitbox_width", a.iter().map(|x| x.hitbox_width));
    w.scalars("condition", a.iter().map(|x| x.condition));
    w.scalars("hitbox_height", a.iter().map(|x| x.hitbox_height));
    w.bytes("name", a.iter().map(|x| x.name));
    w.bytes("pad", a.iter().map(|x| x.pad));
    w.finish()
}

pub fn decode_agents(b: &[u8]) -> Result<Vec<EvtcAgent>, FormatError> {
    agents_from(&ColumnReader::parse(b)?)
}

pub(crate) fn agents_from(r: &ColumnReader<'_>) -> Result<Vec<EvtcAgent>, FormatError> {
    let addr = r.scalars::<u64>("addr")?;
    let prof = r.scalars::<u32>("prof")?;
    let is_elite = r.scalars::<u32>("is_elite")?;
    let toughness = r.scalars::<i16>("toughness")?;
    let concentration = r.scalars::<i16>("concentration")?;
    let healing = r.scalars::<i16>("healing")?;
    let hitbox_width = r.scalars::<u16>("hitbox_width")?;
    let condition = r.scalars::<i16>("condition")?;
    let hitbox_height = r.scalars::<u16>("hitbox_height")?;
    let name = r.bytes::<[u8; 64]>("name")?;
    let pad = r.bytes::<[u8; 4]>("pad")?;
    Ok((0..r.rows())
        .map(|i| EvtcAgent {
            addr: addr[i],
            prof: prof[i],
            is_elite: is_elite[i],
            toughness: toughness[i],
            concentration: concentration[i],
            healing: healing[i],
            hitbox_width: hitbox_width[i],
            condition: condition[i],
            hitbox_height: hitbox_height[i],
            name: name[i],
            pad: pad[i],
        })
        .collect())
}

pub fn encode_skills(s: &[EvtcSkill]) -> Result<Vec<u8>, FormatError> {
    let mut w = ColumnWriter::new(s.len());
    w.scalars("id", s.iter().map(|x| x.id));
    w.bytes("name", s.iter().map(|x| x.name));
    w.finish()
}

pub fn decode_skills(b: &[u8]) -> Result<Vec<EvtcSkill>, FormatError> {
    skills_from(&ColumnReader::parse(b)?)
}

pub(crate) fn skills_from(r: &ColumnReader<'_>) -> Result<Vec<EvtcSkill>, FormatError> {
    let id = r.scalars::<i32>("id")?;
    let name = r.bytes::<[u8; 64]>("name")?;
    Ok((0..r.rows()).map(|i| EvtcSkill { id: id[i], name: name[i] }).collect())
}

/// `EventColumns::map` uses at most this many threads, and only when each gets at least
/// `MIN_ROWS_PER_THREAD` rows.
const MAX_MAP_THREADS: usize = 8;
const MIN_ROWS_PER_THREAD: usize = 16 * 1024;

/// zstd level for the per-column frames of `EVNT`; the same level as the container sections.
const EVNT_ZSTD_LEVEL: i32 = 3;

/// Encode the event table. Every column is its own zstd frame
/// ([`TAG_ZSTD`](crate::columns::TAG_ZSTD)), so the `EVNT` section is stored uncompressed and a
/// reader decompresses the columns in parallel.
pub fn encode_events(e: &[EvtcEvent]) -> Result<Vec<u8>, FormatError> {
    encode_events_with(e, true)
}

/// [`encode_events`], or with plain columns when `zstd` is false.
pub(crate) fn encode_events_with(e: &[EvtcEvent], zstd: bool) -> Result<Vec<u8>, FormatError> {
    let mut w = ColumnWriter::new(e.len());
    if zstd {
        w.zstd_columns(EVNT_ZSTD_LEVEL);
    }
    let mut prev = 0u64;
    w.scalars(
        "time",
        e.iter().map(|x| {
            let d = x.time.wrapping_sub(prev);
            prev = x.time;
            d
        }),
    );
    w.scalars("src_agent", e.iter().map(|x| x.src_agent));
    w.scalars("dst_agent", e.iter().map(|x| x.dst_agent));
    w.scalars("value", e.iter().map(|x| x.value));
    w.scalars("buff_dmg", e.iter().map(|x| x.buff_dmg));
    w.scalars("overstack", e.iter().map(|x| x.overstack));
    w.scalars("skillid", e.iter().map(|x| x.skillid));
    w.scalars("src_instid", e.iter().map(|x| x.src_instid));
    w.scalars("dst_instid", e.iter().map(|x| x.dst_instid));
    w.scalars("src_master_instid", e.iter().map(|x| x.src_master_instid));
    w.scalars("dst_master_instid", e.iter().map(|x| x.dst_master_instid));
    w.scalars("iff", e.iter().map(|x| x.iff));
    w.scalars("buff", e.iter().map(|x| x.buff));
    w.scalars("result", e.iter().map(|x| x.result));
    w.scalars("is_activation", e.iter().map(|x| x.is_activation));
    w.scalars("is_buffremove", e.iter().map(|x| x.is_buffremove));
    w.scalars("is_ninety", e.iter().map(|x| x.is_ninety));
    w.scalars("is_fifty", e.iter().map(|x| x.is_fifty));
    w.scalars("is_moving", e.iter().map(|x| x.is_moving));
    w.scalars("is_statechange", e.iter().map(|x| x.is_statechange));
    w.scalars("is_flanking", e.iter().map(|x| x.is_flanking));
    w.scalars("is_shields", e.iter().map(|x| x.is_shields));
    w.scalars("is_offcycle", e.iter().map(|x| x.is_offcycle));
    w.scalars("pad", e.iter().map(|x| x.pad));
    w.finish()
}

pub fn decode_events(b: &[u8]) -> Result<Vec<EvtcEvent>, FormatError> {
    Ok(EventColumns::parse(b)?.to_vec())
}

/// The `EVNT` section's columns, checked but not yet turned into rows. Plain columns are
/// borrowed from the section bytes; [`TAG_ZSTD`](crate::columns::TAG_ZSTD) ones are
/// decompressed, in parallel. Lets a caller build its own row type in one pass instead of
/// going through `Vec<EvtcEvent>` first.
pub struct EventColumns<'a> {
    rows: usize,
    time: Cow<'a, [u8]>,
    src_agent: Cow<'a, [u8]>,
    dst_agent: Cow<'a, [u8]>,
    value: Cow<'a, [u8]>,
    buff_dmg: Cow<'a, [u8]>,
    overstack: Cow<'a, [u8]>,
    skillid: Cow<'a, [u8]>,
    src_instid: Cow<'a, [u8]>,
    dst_instid: Cow<'a, [u8]>,
    src_master_instid: Cow<'a, [u8]>,
    dst_master_instid: Cow<'a, [u8]>,
    iff: Cow<'a, [u8]>,
    buff: Cow<'a, [u8]>,
    result: Cow<'a, [u8]>,
    is_activation: Cow<'a, [u8]>,
    is_buffremove: Cow<'a, [u8]>,
    is_ninety: Cow<'a, [u8]>,
    is_fifty: Cow<'a, [u8]>,
    is_moving: Cow<'a, [u8]>,
    is_statechange: Cow<'a, [u8]>,
    is_flanking: Cow<'a, [u8]>,
    is_shields: Cow<'a, [u8]>,
    is_offcycle: Cow<'a, [u8]>,
    pad: Cow<'a, [u8]>,
}

impl<'a> EventColumns<'a> {
    /// Parse and check an encoded `EVNT` section. Every required column must be present with
    /// its expected type tag; unknown columns are ignored.
    pub fn parse(b: &'a [u8]) -> Result<Self, FormatError> {
        Self::from_reader(&ColumnReader::parse(b)?)
    }

    /// Like [`parse`](Self::parse), over an already parsed table.
    pub(crate) fn from_reader(r: &ColumnReader<'a>) -> Result<Self, FormatError> {
        const U8: u8 = <u8 as Scalar>::TAG;
        const U16: u8 = <u16 as Scalar>::TAG;
        const U32: u8 = <u32 as Scalar>::TAG;
        const U64: u8 = <u64 as Scalar>::TAG;
        const I32: u8 = <i32 as Scalar>::TAG;
        let cols = r.plain_many(&[
            ("time", U64),
            ("src_agent", U64),
            ("dst_agent", U64),
            ("value", I32),
            ("buff_dmg", I32),
            ("overstack", U32),
            ("skillid", U32),
            ("src_instid", U16),
            ("dst_instid", U16),
            ("src_master_instid", U16),
            ("dst_master_instid", U16),
            ("iff", U8),
            ("buff", U8),
            ("result", U8),
            ("is_activation", U8),
            ("is_buffremove", U8),
            ("is_ninety", U8),
            ("is_fifty", U8),
            ("is_moving", U8),
            ("is_statechange", U8),
            ("is_flanking", U8),
            ("is_shields", U8),
            ("is_offcycle", U8),
            ("pad", U32),
        ])?;
        let mut c = cols.into_iter();
        let mut next = || c.next().expect("one column per name");
        Ok(Self {
            rows: r.rows(),
            time: next(),
            src_agent: next(),
            dst_agent: next(),
            value: next(),
            buff_dmg: next(),
            overstack: next(),
            skillid: next(),
            src_instid: next(),
            dst_instid: next(),
            src_master_instid: next(),
            dst_master_instid: next(),
            iff: next(),
            buff: next(),
            result: next(),
            is_activation: next(),
            is_buffremove: next(),
            is_ninety: next(),
            is_fifty: next(),
            is_moving: next(),
            is_statechange: next(),
            is_flanking: next(),
            is_shields: next(),
            is_offcycle: next(),
            pad: next(),
        })
    }

    /// Number of events.
    pub fn len(&self) -> usize {
        self.rows
    }

    pub fn is_empty(&self) -> bool {
        self.rows == 0
    }

    /// Call `f` with every event in order, `time` un-delta'd, in one pass over the columns.
    /// The event is built on the stack, so mapping it into another row type in `f` is the
    /// only copy.
    pub fn for_each(&self, f: impl FnMut(&EvtcEvent)) {
        self.for_range(0, self.rows, 0, f);
    }

    /// Map every event to an `R`, in order, in one pass. Large tables are split into row
    /// ranges mapped on scoped threads, each writing its own part of the output, so the
    /// output's first-touch cost is spread over the threads too.
    pub fn map<R: Send>(&self, f: impl Fn(&EvtcEvent) -> R + Sync) -> Vec<R> {
        let threads = std::thread::available_parallelism()
            .map_or(1, |t| t.get())
            .min(MAX_MAP_THREADS)
            .min(self.rows / MIN_ROWS_PER_THREAD);
        self.map_threads(f, threads)
    }

    /// [`map`](Self::map) on at most `threads` threads (1 = this thread only). Separate so
    /// tests can force the parallel path on any machine.
    pub(crate) fn map_threads<R: Send>(
        &self,
        f: impl Fn(&EvtcEvent) -> R + Sync,
        threads: usize,
    ) -> Vec<R> {
        let n = self.rows;
        let mut out = Vec::with_capacity(n);
        if threads <= 1 || n == 0 {
            self.for_each(|e| out.push(f(e)));
            return out;
        }
        let per = n.div_ceil(threads);
        let f = &f;
        std::thread::scope(|s| {
            for (k, slots) in out.spare_capacity_mut()[..n].chunks_mut(per).enumerate() {
                s.spawn(move || {
                    let start = k * per;
                    let end = start + slots.len();
                    let mut slots = slots.iter_mut();
                    self.for_range(start, end, self.time_before(start), |e| {
                        slots.next().expect("one slot per row").write(f(e));
                    });
                    // The SAFETY argument below needs every slot written.
                    assert!(slots.next().is_none(), "rows {start}..{end}: slot left unwritten");
                });
            }
        });
        // SAFETY: the chunks cover `out`'s first `n` spare slots, the scope joined every
        // thread (a panic in one, including the assert above, propagates before this line),
        // and each thread wrote every slot of its chunk.
        unsafe { out.set_len(n) };
        out
    }

    /// The absolute `time` of the row before `start` (0 for the first row).
    fn time_before(&self, start: usize) -> u64 {
        self.time[..start * 8].chunks_exact(8).fold(0u64, |acc, c| {
            acc.wrapping_add(u64::from_le_bytes(c.try_into().unwrap()))
        })
    }

    /// Visit rows `start..end`; `acc` is the absolute time of the row before `start`.
    fn for_range(&self, start: usize, end: usize, mut acc: u64, mut f: impl FnMut(&EvtcEvent)) {
        let n = self.rows;
        debug_assert!(start <= end && end <= n);
        // Exact-length slices (every column was checked to hold `n` elements) help the
        // compiler drop per-field bounds checks; this indexed loop measured fastest.
        let time = &self.time[..n * 8];
        let src_agent = &self.src_agent[..n * 8];
        let dst_agent = &self.dst_agent[..n * 8];
        let value = &self.value[..n * 4];
        let buff_dmg = &self.buff_dmg[..n * 4];
        let overstack = &self.overstack[..n * 4];
        let skillid = &self.skillid[..n * 4];
        let pad = &self.pad[..n * 4];
        let src_instid = &self.src_instid[..n * 2];
        let dst_instid = &self.dst_instid[..n * 2];
        let src_master_instid = &self.src_master_instid[..n * 2];
        let dst_master_instid = &self.dst_master_instid[..n * 2];
        let iff = &self.iff[..n];
        let buff = &self.buff[..n];
        let result = &self.result[..n];
        let is_activation = &self.is_activation[..n];
        let is_buffremove = &self.is_buffremove[..n];
        let is_ninety = &self.is_ninety[..n];
        let is_fifty = &self.is_fifty[..n];
        let is_moving = &self.is_moving[..n];
        let is_statechange = &self.is_statechange[..n];
        let is_flanking = &self.is_flanking[..n];
        let is_shields = &self.is_shields[..n];
        let is_offcycle = &self.is_offcycle[..n];
        for i in start..end {
            acc = acc.wrapping_add(at::<u64>(time, i));
            f(&EvtcEvent {
                time: acc,
                src_agent: at(src_agent, i),
                dst_agent: at(dst_agent, i),
                value: at(value, i),
                buff_dmg: at(buff_dmg, i),
                overstack: at(overstack, i),
                skillid: at(skillid, i),
                src_instid: at(src_instid, i),
                dst_instid: at(dst_instid, i),
                src_master_instid: at(src_master_instid, i),
                dst_master_instid: at(dst_master_instid, i),
                iff: iff[i],
                buff: buff[i],
                result: result[i],
                is_activation: is_activation[i],
                is_buffremove: is_buffremove[i],
                is_ninety: is_ninety[i],
                is_fifty: is_fifty[i],
                is_moving: is_moving[i],
                is_statechange: is_statechange[i],
                is_flanking: is_flanking[i],
                is_shields: is_shields[i],
                is_offcycle: is_offcycle[i],
                pad: at(pad, i),
            });
        }
    }

    /// All events as `EvtcEvent` rows.
    pub fn to_vec(&self) -> Vec<EvtcEvent> {
        let mut out = Vec::with_capacity(self.rows);
        self.for_each(|e| out.push(e.clone()));
        out
    }

    /// Detach from the bytes the columns were parsed from. Decompressed columns move; plain
    /// (borrowed) ones are copied.
    pub fn into_owned(self) -> EventColumns<'static> {
        fn o(c: Cow<'_, [u8]>) -> Cow<'static, [u8]> {
            Cow::Owned(c.into_owned())
        }
        EventColumns {
            rows: self.rows,
            time: o(self.time),
            src_agent: o(self.src_agent),
            dst_agent: o(self.dst_agent),
            value: o(self.value),
            buff_dmg: o(self.buff_dmg),
            overstack: o(self.overstack),
            skillid: o(self.skillid),
            src_instid: o(self.src_instid),
            dst_instid: o(self.dst_instid),
            src_master_instid: o(self.src_master_instid),
            dst_master_instid: o(self.dst_master_instid),
            iff: o(self.iff),
            buff: o(self.buff),
            result: o(self.result),
            is_activation: o(self.is_activation),
            is_buffremove: o(self.is_buffremove),
            is_ninety: o(self.is_ninety),
            is_fifty: o(self.is_fifty),
            is_moving: o(self.is_moving),
            is_statechange: o(self.is_statechange),
            is_flanking: o(self.is_flanking),
            is_shields: o(self.is_shields),
            is_offcycle: o(self.is_offcycle),
            pad: o(self.pad),
        }
    }
}

/// Element `i` of a little-endian scalar column.
#[inline(always)]
fn at<T: Scalar>(col: &[u8], i: usize) -> T {
    T::get(&col[i * T::WIDTH..i * T::WIDTH + T::WIDTH])
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    fn name(r: &mut Rng) -> [u8; 64] {
        let mut n = [0u8; 64];
        for b in n.iter_mut() {
            *b = r.next() as u8;
        }
        n
    }

    fn events(n: usize) -> Vec<EvtcEvent> {
        let mut r = Rng(0x9E37_79B9_7F4A_7C15);
        (0..n)
            .map(|i| {
                let a = r.next();
                let b = r.next();
                let c = r.next();
                let time = match i % 50 {
                    0 => u64::MAX,
                    1 => 0,
                    _ if r.next() % 5 == 0 => r.next(),
                    _ => 1000 + (i as u64 * 7) % 100,
                };
                EvtcEvent {
                    time,
                    src_agent: a,
                    dst_agent: b,
                    value: c as i32,
                    buff_dmg: (c >> 32) as i32,
                    overstack: (a >> 7) as u32,
                    skillid: (b >> 9) as u32,
                    src_instid: a as u16,
                    dst_instid: (a >> 16) as u16,
                    src_master_instid: b as u16,
                    dst_master_instid: (b >> 16) as u16,
                    iff: c as u8,
                    buff: (c >> 8) as u8,
                    result: (c >> 16) as u8,
                    is_activation: (c >> 24) as u8,
                    is_buffremove: (a >> 40) as u8,
                    is_ninety: (a >> 48) as u8,
                    is_fifty: (b >> 40) as u8,
                    is_moving: (b >> 48) as u8,
                    is_statechange: (c >> 40) as u8,
                    is_flanking: (c >> 48) as u8,
                    is_shields: (a >> 56) as u8,
                    is_offcycle: (b >> 56) as u8,
                    pad: (c >> 3) as u32,
                }
            })
            .collect()
    }

    #[test]
    fn events_round_trip() {
        let ev = events(10_000);
        assert!(ev.iter().any(|e| e.time == u64::MAX));
        assert!(ev.windows(2).any(|w| w[1].time < w[0].time));
        assert_eq!(decode_events(&encode_events(&ev).unwrap()).unwrap(), ev);
        assert_eq!(decode_events(&encode_events(&[]).unwrap()).unwrap(), vec![]);
    }

    #[test]
    fn event_columns_map_matches_serial() {
        // Enough rows for `map` to split across threads; wrapping times cross the splits.
        let ev = events(100_000);
        let b = encode_events(&ev).unwrap();
        let cols = EventColumns::parse(&b).unwrap();
        assert_eq!(cols.len(), ev.len());
        assert_eq!(cols.map(|e| e.clone()), ev);
        assert_eq!(cols.to_vec(), ev);
        let empty = encode_events(&[]).unwrap();
        assert!(EventColumns::parse(&empty).unwrap().map(|e| e.time).is_empty());
    }

    #[test]
    fn forced_parallel_map_matches_serial() {
        for n in [1usize, 3, 1000, 4097] {
            let ev = events(n);
            let b = encode_events(&ev).unwrap();
            let cols = EventColumns::parse(&b).unwrap();
            let serial = cols.map_threads(|e| e.clone(), 1);
            assert_eq!(serial, ev);
            for threads in [2, 4, 7] {
                assert_eq!(cols.map_threads(|e| e.clone(), threads), ev, "{n} rows, {threads} threads");
            }
        }
        let empty = encode_events(&[]).unwrap();
        assert!(EventColumns::parse(&empty).unwrap().map_threads(|e| e.time, 4).is_empty());
    }

    #[test]
    #[should_panic]
    fn panic_in_parallel_map_propagates() {
        let ev = events(1000);
        let b = encode_events(&ev).unwrap();
        let cols = EventColumns::parse(&b).unwrap();
        let bad = ev[777].clone();
        // Rows hold heap data, so a half-initialised output would be visible to a leak or
        // double-free checker; the panic must surface before `set_len`.
        let _ = cols.map_threads(
            |e| {
                assert!(*e != bad, "row 777");
                vec![e.time; 4]
            },
            4,
        );
    }

    #[test]
    fn plain_event_columns_still_read() {
        // The layout before per-column zstd: plain columns, compressed as a whole section.
        let ev = events(500);
        let mut w = ColumnWriter::new(ev.len());
        let mut prev = 0u64;
        w.scalars(
            "time",
            ev.iter().map(|x| {
                let d = x.time.wrapping_sub(prev);
                prev = x.time;
                d
            }),
        );
        w.scalars("src_agent", ev.iter().map(|x| x.src_agent));
        w.scalars("dst_agent", ev.iter().map(|x| x.dst_agent));
        w.scalars("value", ev.iter().map(|x| x.value));
        w.scalars("buff_dmg", ev.iter().map(|x| x.buff_dmg));
        w.scalars("overstack", ev.iter().map(|x| x.overstack));
        w.scalars("skillid", ev.iter().map(|x| x.skillid));
        w.scalars("src_instid", ev.iter().map(|x| x.src_instid));
        w.scalars("dst_instid", ev.iter().map(|x| x.dst_instid));
        w.scalars("src_master_instid", ev.iter().map(|x| x.src_master_instid));
        w.scalars("dst_master_instid", ev.iter().map(|x| x.dst_master_instid));
        w.scalars("iff", ev.iter().map(|x| x.iff));
        w.scalars("buff", ev.iter().map(|x| x.buff));
        w.scalars("result", ev.iter().map(|x| x.result));
        w.scalars("is_activation", ev.iter().map(|x| x.is_activation));
        w.scalars("is_buffremove", ev.iter().map(|x| x.is_buffremove));
        w.scalars("is_ninety", ev.iter().map(|x| x.is_ninety));
        w.scalars("is_fifty", ev.iter().map(|x| x.is_fifty));
        w.scalars("is_moving", ev.iter().map(|x| x.is_moving));
        w.scalars("is_statechange", ev.iter().map(|x| x.is_statechange));
        w.scalars("is_flanking", ev.iter().map(|x| x.is_flanking));
        w.scalars("is_shields", ev.iter().map(|x| x.is_shields));
        w.scalars("is_offcycle", ev.iter().map(|x| x.is_offcycle));
        w.scalars("pad", ev.iter().map(|x| x.pad));
        assert_eq!(decode_events(&w.finish().unwrap()).unwrap(), ev);
    }

    #[test]
    fn agents_and_skills_round_trip() {
        let mut r = Rng(42);
        let agents: Vec<EvtcAgent> = (0..200)
            .map(|_| {
                let v = r.next();
                EvtcAgent {
                    addr: v,
                    prof: (v >> 3) as u32,
                    is_elite: (v >> 5) as u32,
                    toughness: v as i16,
                    concentration: (v >> 16) as i16,
                    healing: (v >> 32) as i16,
                    hitbox_width: (v >> 8) as u16,
                    condition: (v >> 24) as i16,
                    hitbox_height: (v >> 40) as u16,
                    name: name(&mut r),
                    pad: [v as u8, (v >> 8) as u8, 0xff, 0],
                }
            })
            .collect();
        let skills: Vec<EvtcSkill> =
            (0..200).map(|_| EvtcSkill { id: r.next() as i32, name: name(&mut r) }).collect();
        assert_eq!(decode_agents(&encode_agents(&agents).unwrap()).unwrap(), agents);
        assert_eq!(decode_skills(&encode_skills(&skills).unwrap()).unwrap(), skills);
        assert_eq!(decode_agents(&encode_agents(&[]).unwrap()).unwrap(), vec![]);
        assert_eq!(decode_skills(&encode_skills(&[]).unwrap()).unwrap(), vec![]);
    }

    #[test]
    fn head_round_trip() {
        let h = EvtcHeader { build: *b"20240101", revision: 1, boss_id: 0x4321, tail: 0x7f };
        let (h2, t) = decode_head(&encode_head(&h, &[1, 2, 3]).unwrap()).unwrap();
        assert_eq!((h2, t), (h.clone(), vec![1, 2, 3]));
        let (_, t) = decode_head(&encode_head(&h, &[]).unwrap()).unwrap();
        assert!(t.is_empty());
    }

    /// Rebuild an encoded table, optionally dropping a column and appending one.
    fn rewrite(b: &[u8], drop: Option<&str>, extra: Option<(&str, &[u8])>) -> Vec<u8> {
        let rows = &b[0..4];
        let n = u16::from_le_bytes(b[4..6].try_into().unwrap()) as usize;
        let mut pos = 6;
        let mut dir = Vec::new();
        for _ in 0..n {
            let nl = b[pos] as usize;
            let name = String::from_utf8(b[pos + 1..pos + 1 + nl].to_vec()).unwrap();
            let tag = b[pos + 1 + nl];
            let len = u64::from_le_bytes(b[pos + 2 + nl..pos + 10 + nl].try_into().unwrap()) as usize;
            dir.push((name, tag, len));
            pos += 10 + nl;
        }
        let mut cols = Vec::new();
        for (name, tag, len) in dir {
            if drop != Some(name.as_str()) {
                cols.push((name, tag, b[pos..pos + len].to_vec()));
            }
            pos += len;
        }
        if let Some((name, data)) = extra {
            cols.push((name.to_string(), 13, data.to_vec()));
        }
        let mut out = rows.to_vec();
        out.extend_from_slice(&(cols.len() as u16).to_le_bytes());
        for (name, tag, data) in &cols {
            out.push(name.len() as u8);
            out.extend_from_slice(name.as_bytes());
            out.push(*tag);
            out.extend_from_slice(&(data.len() as u64).to_le_bytes());
        }
        for (_, _, data) in &cols {
            out.extend_from_slice(data);
        }
        out
    }

    #[test]
    fn unknown_column_ignored() {
        let ev = events(100);
        let b = rewrite(&encode_events(&ev).unwrap(), None, Some(("future", &[1, 2, 3])));
        assert_eq!(decode_events(&b).unwrap(), ev);
    }

    #[test]
    fn missing_required_column_errors() {
        let ev = events(100);
        let b = rewrite(&encode_events(&ev).unwrap(), Some("skillid"), None);
        match decode_events(&b) {
            Err(FormatError::Corrupt(m)) => assert!(m.contains("skillid"), "{m}"),
            other => panic!("expected Corrupt, got {other:?}"),
        }
    }

    #[test]
    fn hostile_bytes_never_panic() {
        let b = encode_events(&events(20)).unwrap();
        for n in 0..b.len() {
            assert!(decode_events(&b[..n]).is_err());
        }
        let mut huge = b.clone();
        huge[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode_events(&huge).is_err());
    }
}
