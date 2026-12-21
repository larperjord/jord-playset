//! What the card's use leaves out: the process's memory the system moved to
//! the PC's memory, and the player's "free video memory" key.
//!
//! **Moved memory.** The figures the layer goes by ([`super::Figures`]) are
//! the system's count of the card's own memory in use; the PC's memory the
//! system counts for the process is not among them. When the card's use
//! passes the budget the system may move what does not fit to the PC's
//! memory, and the card then reads it over the bus; the card's count falls
//! with the move, so the layer sees room again and fills it. One run after
//! a few upscaler mode changes (each a frame reset with five to seven looks
//! past the budget): the card's count 12.7 GB of a 13.4 GB budget, the
//! system's performance counters 2.3 GB more of the process in the PC's
//! memory, the frame rate about half, for minutes. (That the 2.3 GB was
//! moved, and not placed there, is read from those figures, not measured:
//! the run logged no PC memory figures. The summary line has them now.)
//!
//! So after a look past the budget, what of the PC's memory in use no pool
//! of the layer's names ([`Demotion`]'s `extra`) is watched against what it
//! was at the last look with the card under its target; what it grew by is
//! counted with the card's use while it is at least [`DEMOTED_LEAST`]
//! ([`charged_use`]). The streaming pressure and every trim that goes by the
//! card's use then act as for a full card, and the room they make is the
//! room the system needs to move the memory back. Counting stops when it
//! falls under half of that, or when it has not fallen for
//! [`GIVE_UP_LOOKS`] looks (the system keeps it there: thinning longer buys
//! nothing). `LARP_DEMOTION_PRESSURE=0` turns it off.
//!
//! **The key.** [`free_memory`] (F12, `larp_hle` `gameinput`) has the card
//! counted as past its budget for [`FREE_MEMORY_MS`]: the streaming pressure
//! goes to its last level at once, and the trims that go by the card's use
//! let go of what they hold at their strongest, each on its own cadence and
//! with its own care for what lists still name. It ends by itself; the
//! pressure then steps down as after any pressure. A line before and one
//! after give the card's use, the PC's memory in use and the layer's own
//! account.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// The least growth counted.
pub(crate) const DEMOTED_LEAST: u64 = 256 << 20;
/// Looks in a row with nothing counted before watching stops.
const RELEASE_LOOKS: u32 = 300;
/// Looks while counting with no fall of [`GIVE_UP_STEP`] before what stayed
/// is taken as the new normal (about two minutes at 30 frames a second).
const GIVE_UP_LOOKS: u32 = 3600;
const GIVE_UP_STEP: u64 = 128 << 20;

/// One look's figures for [`Demotion::step`], in bytes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sample {
    /// The card's own memory in use, by the system's count.
    pub(crate) used: u64,
    pub(crate) budget: u64,
    pub(crate) target: u64,
    /// The PC's memory in use for the card, by the system's count, less
    /// what the layer's pools and heaps there take.
    pub(crate) extra: u64,
}

/// What a step changed, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Event {
    /// The card's use passed its budget: watched from what was there before.
    Watched { before: u64 },
    /// This much grew since: counted with the card's use.
    Counted { moved: u64 },
    /// Fell under half of [`DEMOTED_LEAST`]: no longer counted.
    Back,
    /// Did not fall while counted: taken as where it stays.
    Kept { moved: u64 },
}

/// The watch on the PC's memory in use (module comment).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Demotion {
    /// `extra` at the last look with the card at or under its target.
    calm: Option<u64>,
    /// Watching since the card passed its budget, from this `extra`.
    from: Option<u64>,
    counting: bool,
    /// The least counted since counting began, and looks since it last fell.
    least: u64,
    stale: u32,
    /// Looks in a row watched with nothing counted.
    idle: u32,
}

impl Demotion {
    pub(crate) const NEW: Demotion = Demotion { calm: None, from: None, counting: false, least: 0, stale: 0, idle: 0 };

    /// Steps by one look; what to count with the card's use, and what changed.
    pub(crate) fn step(&mut self, s: Sample) -> (u64, Option<Event>) {
        if s.budget == 0 {
            return (0, None);
        }
        let Some(from) = self.from else {
            if s.used >= s.budget {
                let before = self.calm.unwrap_or(s.extra);
                self.from = Some(before);
                self.idle = 0;
                return (0, Some(Event::Watched { before }));
            }
            if s.used <= s.target {
                self.calm = Some(s.extra);
            }
            return (0, None);
        };
        let moved = s.extra.saturating_sub(from);
        if self.counting {
            if moved < DEMOTED_LEAST / 2 {
                self.counting = false;
                self.idle = 0;
                return (0, Some(Event::Back));
            }
            if moved.saturating_add(GIVE_UP_STEP) <= self.least {
                self.least = moved;
                self.stale = 0;
            } else {
                self.stale += 1;
            }
            if self.stale >= GIVE_UP_LOOKS {
                *self = Demotion { calm: Some(s.extra), ..Demotion::NEW };
                return (0, Some(Event::Kept { moved }));
            }
            return (moved, None);
        }
        if moved >= DEMOTED_LEAST {
            self.counting = true;
            self.least = moved;
            self.stale = 0;
            return (moved, Some(Event::Counted { moved }));
        }
        self.idle += 1;
        if self.idle >= RELEASE_LOOKS {
            self.from = None;
            self.idle = 0;
        }
        (0, None)
    }
}

/// The card's use as the layer goes by it: the system's count with what
/// was moved to the PC's memory, and past the budget while the key's time
/// runs.
pub(crate) fn charged_use(used: u64, moved: u64, budget: u64, freeing: bool) -> u64 {
    let used = used.saturating_add(moved);
    if freeing && budget != 0 { used.max(budget.saturating_add(1 << 20)) } else { used }
}

/// Bytes counted now ([`Demotion`]), and the last look's PC memory in use
/// and the layer's own there, for the summary line.
pub(crate) static MOVED: AtomicU64 = AtomicU64::new(0);
pub(crate) static SHARED: AtomicU64 = AtomicU64::new(0);
pub(crate) static LAYER_PC: AtomicU64 = AtomicU64::new(0);

/// `LARP_DEMOTION_PRESSURE` (default on).
pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool(&ON, "LARP_DEMOTION_PRESSURE", "count memory the system moved to the PC's with the card's use")
}

/// Steps `d` by one look of the system's `memory` (`Host::video_memory`)
/// and `budget` and `target` as the layer has them; called under the
/// look's lock ([`super::refresh_look`]).
pub(crate) fn look(d: &mut Demotion, memory: [u64; 4], budget: u64, target: u64) {
    let pc = crate::hostmem::now().total(crate::hostmem::Place::Pc);
    SHARED.store(memory[3], Relaxed);
    LAYER_PC.store(pc, Relaxed);
    if !enabled() {
        return;
    }
    let sample = Sample { used: memory[1], budget, target, extra: memory[3].saturating_sub(pc) };
    let (moved, event) = d.step(sample);
    MOVED.store(moved, Relaxed);
    let mb = |b: u64| b >> 20;
    match event {
        None => {}
        Some(Event::Watched { before }) => tracing::info!(
            card_mb = mb(sample.used),
            budget_mb = mb(budget),
            shared_mb = mb(memory[3]),
            layer_pc_mb = mb(pc),
            before_mb = mb(before),
            "card memory: the use passed the budget; the PC's memory the system counts for the process outside the \
             layer's pools is watched from what it was before (LARP_DEMOTION_PRESSURE)"
        ),
        Some(Event::Counted { moved }) => tracing::warn!(
            moved_mb = mb(moved),
            card_mb = mb(sample.used),
            budget_mb = mb(budget),
            shared_mb = mb(memory[3]),
            layer_pc_mb = mb(pc),
            "card memory: the system moved this much of the process to the PC's memory; counted with the card's use, \
             so the streaming pressure and the trims act until it is back"
        ),
        Some(Event::Back) => tracing::info!(
            card_mb = mb(sample.used),
            shared_mb = mb(memory[3]),
            "card memory: what the system moved to the PC's memory is back on the card; no longer counted"
        ),
        Some(Event::Kept { moved }) => tracing::warn!(
            moved_mb = mb(moved),
            card_mb = mb(sample.used),
            shared_mb = mb(memory[3]),
            "card memory: what the system moved to the PC's memory has not come back; no longer counted (a restart \
             gets it back)"
        ),
    }
}

/// How long the key's freeing holds.
pub(crate) const FREE_MEMORY_MS: u64 = 12_000;

/// Until when it holds (`crate::host::now_ms`), 0: not now; asked and not
/// yet seen by a frame.
static FREEING_UNTIL: AtomicU64 = AtomicU64::new(0);
static FREEING_ASKED: AtomicBool = AtomicBool::new(false);

/// The player asks for video memory to be freed (F12). Only atomics: safe
/// from any thread at any time; the work is the frames' ([`super::pressure_tick`]).
pub fn free_memory() {
    FREEING_UNTIL.fetch_max(crate::host::now_ms() + FREE_MEMORY_MS, Relaxed);
    FREEING_ASKED.store(true, Relaxed);
}

/// Whether the key's time runs at `now` (ms).
fn freeing_at(until: u64, now: u64) -> bool {
    until != 0 && now < until
}

/// Whether the key's time runs.
pub(crate) fn freeing() -> bool {
    freeing_at(FREEING_UNTIL.load(Relaxed), crate::host::now_ms())
}

/// The figures one line of the key's gives.
#[derive(Debug, Clone, Copy)]
struct Snapshot {
    card: u64,
    system: u64,
    shared: u64,
    layer_card: u64,
    layer_pc: u64,
}

fn snapshot() -> Option<Snapshot> {
    let m = crate::host::host()?.video_memory()?;
    let a = crate::hostmem::now();
    Some(Snapshot {
        card: m[1],
        system: m[0],
        shared: m[3],
        layer_card: a.total(crate::hostmem::Place::Card),
        layer_pc: a.total(crate::hostmem::Place::Pc),
    })
}

/// Since the key's time began: the figures then, if the system gave any.
static BEFORE: Mutex<Option<Option<Snapshot>>> = Mutex::new(None);

/// The key's start and end as a frame sees them: called once a frame
/// ([`super::pressure_tick`], which also holds the pressure at its last
/// level while [`freeing`]).
pub(crate) fn tick() {
    let mb = |b: u64| b >> 20;
    if FREEING_ASKED.swap(false, Relaxed) {
        let mut before = BEFORE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if before.is_none() {
            let now = snapshot();
            *before = Some(now);
            drop(before);
            let copies = crate::dlssfg::let_go_idle_copies();
            match now {
                Some(s) => tracing::info!(
                    card_mb = mb(s.card),
                    budget_mb = mb(super::effective_budget(s.system)),
                    system_budget_mb = mb(s.system),
                    shared_mb = mb(s.shared),
                    layer_card_mb = mb(s.layer_card),
                    layer_pc_mb = mb(s.layer_pc),
                    moved_mb = mb(MOVED.load(Relaxed)),
                    level = super::pressure_level(),
                    frame_generation_copies = copies,
                    seconds = FREE_MEMORY_MS / 1000,
                    "free video memory (F12): the card is counted as past its budget for a while; streamed textures \
                     thinned to the last level, spare heaps and pools let go"
                ),
                None => tracing::info!("free video memory (F12): the system reports no figures; the pressure still rises"),
            }
        }
        return;
    }
    let until = FREEING_UNTIL.load(Relaxed);
    if until != 0
        && !freeing_at(until, crate::host::now_ms())
        && FREEING_UNTIL.compare_exchange(until, 0, Relaxed, Relaxed).is_ok()
    {
        let before = BEFORE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take().flatten();
        if let (Some(b), Some(s)) = (before, snapshot()) {
            let less = |was: u64, now: u64| (i128::from(was) - i128::from(now)) >> 20;
            tracing::info!(
                card_mb = mb(s.card),
                budget_mb = mb(super::effective_budget(s.system)),
                shared_mb = mb(s.shared),
                layer_card_mb = mb(s.layer_card),
                layer_pc_mb = mb(s.layer_pc),
                card_freed_mb = less(b.card, s.card) as i64,
                shared_freed_mb = less(b.shared, s.shared) as i64,
                layer_card_freed_mb = less(b.layer_card, s.layer_card) as i64,
                moved_mb = mb(MOVED.load(Relaxed)),
                level = super::pressure_level(),
                "free video memory (F12) over: the card's use counts as the system's again; the pressure steps down \
                 as after any"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;
    const GIB: u64 = 1 << 30;

    fn sample(used: u64, extra: u64) -> Sample {
        let budget = 13400 * MIB;
        Sample { used, budget, target: budget - budget / 32, extra }
    }

    #[test]
    fn nothing_is_counted_without_a_look_past_the_budget() {
        let mut d = Demotion::NEW;
        // The PC's memory grows by gigabytes with the card under its budget:
        // the layer's own placements and the runtime's, not a move.
        for extra in [0, GIB, 3 * GIB] {
            assert_eq!(d.step(sample(12 * GIB, extra)), (0, None));
        }
        assert_eq!(d.step(Sample { budget: 0, ..sample(20 * GIB, 0) }), (0, None));
        assert_eq!(d, Demotion { calm: Some(3 * GIB), ..Demotion::NEW });
    }

    #[test]
    fn growth_after_the_budget_is_passed_is_counted_from_the_calm_before() {
        let mut d = Demotion::NEW;
        d.step(sample(12 * GIB, 300 * MIB));
        // Past the target, under the budget: the calm figure is not moved.
        d.step(sample(13300 * MIB, 900 * MIB));
        assert_eq!(d.step(sample(13400 * MIB, 900 * MIB)), (0, Some(Event::Watched { before: 300 * MIB })));
        // Under the least: watched, not counted.
        assert_eq!(d.step(sample(12 * GIB, 300 * MIB + DEMOTED_LEAST - 1)), (0, None));
        let moved = 2260 * MIB;
        assert_eq!(d.step(sample(12671 * MIB, 300 * MIB + moved)), (moved, Some(Event::Counted { moved })));
        assert_eq!(d.step(sample(12671 * MIB, 300 * MIB + moved)), (moved, None));
        // Still counted down to half the least, then back.
        assert_eq!(d.step(sample(12 * GIB, 300 * MIB + DEMOTED_LEAST / 2)).0, DEMOTED_LEAST / 2);
        assert_eq!(d.step(sample(12 * GIB, 300 * MIB + DEMOTED_LEAST / 2 - 1)), (0, Some(Event::Back)));
        // Watched again without a new look past the budget, from the same figure.
        assert_eq!(d.step(sample(12 * GIB, 300 * MIB + GIB)).0, GIB);
    }

    #[test]
    fn a_first_look_past_the_budget_with_no_calm_one_watches_from_itself() {
        let mut d = Demotion::NEW;
        assert_eq!(d.step(sample(14 * GIB, GIB)), (0, Some(Event::Watched { before: GIB })));
        assert_eq!(d.step(sample(12 * GIB, GIB + DEMOTED_LEAST)).0, DEMOTED_LEAST);
    }

    #[test]
    fn watching_stops_after_a_quiet_while() {
        let mut d = Demotion::NEW;
        d.step(sample(12 * GIB, 0));
        d.step(sample(14 * GIB, 0));
        for _ in 0..RELEASE_LOOKS - 1 {
            assert_eq!(d.step(sample(12 * GIB, 100 * MIB)), (0, None));
        }
        assert!(d.from.is_some());
        d.step(sample(12 * GIB, 100 * MIB));
        assert!(d.from.is_none());
        // Growth now is not counted: it is not after a look past the budget.
        assert_eq!(d.step(sample(12 * GIB, 3 * GIB)), (0, None));
    }

    #[test]
    fn counting_gives_up_when_nothing_comes_back() {
        let mut d = Demotion::NEW;
        d.step(sample(12 * GIB, 0));
        d.step(sample(14 * GIB, 0));
        let moved = 2 * GIB;
        assert_eq!(d.step(sample(12 * GIB, moved)).0, moved);
        // A fall of a step resets the wait; a smaller one does not.
        for _ in 0..GIVE_UP_LOOKS - 1 {
            assert_eq!(d.step(sample(12 * GIB, moved - GIVE_UP_STEP + 1)).0, moved - GIVE_UP_STEP + 1);
        }
        assert_eq!(d.step(sample(12 * GIB, moved - GIVE_UP_STEP)).0, moved - GIVE_UP_STEP);
        for _ in 0..GIVE_UP_LOOKS - 1 {
            assert_ne!(d.step(sample(12 * GIB, moved - GIVE_UP_STEP)).0, 0);
        }
        assert_eq!(
            d.step(sample(12 * GIB, moved - GIVE_UP_STEP)),
            (0, Some(Event::Kept { moved: moved - GIVE_UP_STEP }))
        );
        // What stayed is the new calm figure: only a further move counts.
        d.step(sample(14 * GIB, moved - GIVE_UP_STEP));
        assert_eq!(d.step(sample(12 * GIB, moved)), (0, None));
    }

    #[test]
    fn the_charged_use_adds_the_move_and_passes_the_budget_while_freeing() {
        let budget = 13400 * MIB;
        assert_eq!(charged_use(12 * GIB, 0, budget, false), 12 * GIB);
        assert_eq!(charged_use(12 * GIB, GIB, budget, false), 13 * GIB);
        assert_eq!(charged_use(12 * GIB, 0, budget, true), budget + MIB);
        assert_eq!(charged_use(15 * GIB, GIB, budget, true), 16 * GIB);
        // No budget: nothing to pass.
        assert_eq!(charged_use(12 * GIB, 0, 0, true), 12 * GIB);
        assert_eq!(charged_use(u64::MAX, GIB, budget, true), u64::MAX);
    }

    #[test]
    fn the_keys_time_ends_by_itself() {
        assert!(!freeing_at(0, 5));
        assert!(freeing_at(5 + FREE_MEMORY_MS, 5));
        assert!(freeing_at(5 + FREE_MEMORY_MS, 4 + FREE_MEMORY_MS));
        assert!(!freeing_at(5 + FREE_MEMORY_MS, 5 + FREE_MEMORY_MS));
    }
}
