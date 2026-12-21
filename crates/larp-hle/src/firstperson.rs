//! The title's first-person view, which no control of its reaches
//! (`larp_game::hooks::FirstPerson`): the settings' `first_person`, its
//! row of the menu, or F7.
//!
//! The title's own test for that view is true when its view mode is 2; its
//! camera selector then picks the first-person camera. While the option is
//! on, the mode is kept at 2 from the selector's entry ([`selecting`]),
//! which runs on the title's camera thread; switched off, the value found
//! there is put back. A short black cut, as when the title changes view.
//! The hook: `apps/larp` `hooks.rs` `first_person`.
//!
//! `first_person_vehicles` says what happens in a vehicle while the option
//! is on: first person there too (the default), or the title's own view
//! (third person). For the second the player's seat is read
//! (`crate::vehicle`) and the mode is given back while they sit anywhere
//! (driver, boat, aircraft, passenger), and taken again once they are on
//! foot. A seat has to have stood for [`SETTLE_MS`] before the view
//! follows it, so a seat the title reports for a moment (getting in or out,
//! a stumble) does not cut the picture back and forth. Where no seat can be
//! read (the vehicle module is not installed) first person stays on
//! everywhere, as without the option.
//!
//! Cutscenes and other scenes the title films with a camera director of
//! its own keep the title's view: while a director other than the gameplay
//! one is shown (`crate::vehicle::other_camera_in_play`: another dominant
//! director, or a cinematic one rendering, which includes the driving
//! cinematic camera) the mode is given back as when the option is off, at
//! once, and taken again once gameplay has been shown for [`SETTLE_MS`].
//! A scene the title films with its gameplay director (some scripted moments
//! keep it) is not told apart and stays in first person.

use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

use crate::vehicle::{self, Seat};

const FIRST_PERSON: u32 = 2;

/// How long a seat (or being on foot), or the gameplay camera after a scene,
/// has to stand before the view follows it, in milliseconds.
pub const SETTLE_MS: u64 = 300;

static ON: AtomicBool = AtomicBool::new(false);
/// `first_person_vehicles`, a [`Vehicles`].
static VEHICLES: AtomicU8 = AtomicU8::new(Vehicles::FirstPerson as u8);
/// The mode is ours, and what the title's was.
static HELD: AtomicBool = AtomicBool::new(false);
static SAVED: AtomicU32 = AtomicU32::new(0);
/// The seat as the selector last decided from ([`Seats::pack`]); written
/// only on the camera thread.
static SEATS: AtomicU64 = AtomicU64::new(0);
/// The scene as the selector last decided from ([`Scenes::pack`]); written
/// only on the camera thread.
static SCENES: AtomicU64 = AtomicU64::new(0);
/// What the selector last decided: first person is held now.
static WANTED: AtomicBool = AtomicBool::new(false);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// What the view is in a vehicle while first person is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vehicles {
    FirstPerson = 0,
    /// The title's own view (third person) in any seat.
    ThirdPerson = 1,
}

impl Vehicles {
    const fn from_u8(v: u8) -> Self {
        if v == Self::ThirdPerson as u8 { Self::ThirdPerson } else { Self::FirstPerson }
    }
}

/// The option's value (`crate::settings`).
pub fn set(on: bool) {
    ON.store(on, Ordering::Release);
    // The selector corrects it on its next run if a seat keeps first
    // person off; until then, and where the hook is missing, the option.
    WANTED.store(on, Ordering::Relaxed);
    larp_gpu::framewarp::set_first_person(on);
}

pub fn on() -> bool {
    ON.load(Ordering::Acquire)
}

/// Whether the layer holds the view mode at first person now: the option
/// on, and not given back for a seat or a scene ([`selecting`]). For the
/// crosshair (`crate::crosshair`).
pub fn held() -> bool {
    HELD.load(Ordering::Relaxed)
}

/// `first_person_vehicles`' value (`crate::settings`); takes effect at the
/// selector's next run.
pub fn set_vehicles(vehicles: Vehicles) {
    VEHICLES.store(vehicles as u8, Ordering::Release);
}

pub fn vehicles() -> Vehicles {
    Vehicles::from_u8(VEHICLES.load(Ordering::Acquire))
}

/// What the selector learns of the player's seat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Seen {
    /// No seat can be read (the vehicle module is not installed), or none
    /// was asked for.
    Unknown,
    /// Out of play (menus, the map, pause, loading): the read says
    /// nothing, the last seat stands.
    Away,
    OnFoot,
    InVehicle,
}

/// The seat the view follows, with what was read last and since when.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seats {
    /// A seat has been read since the last [`Seen::Unknown`]; before that
    /// the player counts as on foot.
    primed: bool,
    /// The seat the view follows: in a vehicle.
    seated: bool,
    /// The last read, and when it last changed (ms).
    read: bool,
    since: u64,
}

impl Seats {
    const fn pack(self) -> u64 {
        (self.since << 3) | ((self.read as u64) << 2) | ((self.seated as u64) << 1) | self.primed as u64
    }

    const fn unpack(v: u64) -> Self {
        Self { primed: v & 1 != 0, seated: v & 2 != 0, read: v & 4 != 0, since: v >> 3 }
    }

    /// After `seen` at `now` (ms). The first read after an unknown stretch
    /// counts at once: switching the option on, or the vehicles row to
    /// third person, while seated gives no first-person moment.
    fn saw(self, seen: Seen, now: u64) -> Self {
        let read = match seen {
            Seen::Unknown => return Self::default(),
            Seen::Away => return self,
            Seen::OnFoot => false,
            Seen::InVehicle => true,
        };
        if !self.primed {
            return Self { primed: true, seated: read, read, since: now };
        }
        let since = if read != self.read { now } else { self.since };
        let settled = now.saturating_sub(since) >= SETTLE_MS;
        Self { primed: true, seated: if settled { read } else { self.seated }, read, since }
    }
}

/// What the selector learns of the title's camera directors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scene {
    /// The directors cannot be read (the vehicle module is not installed),
    /// or the option is off.
    Unknown,
    /// Out of play (menus, the map, pause, loading): the last read stands.
    Away,
    /// The gameplay director alone is shown.
    Gameplay,
    /// Another director is shown: a cutscene, a scripted camera, the
    /// cinematic camera.
    Other,
}

/// Whether a scene keeps the title's view, with the last read and since
/// when.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scenes {
    /// Another director is shown, or was less than [`SETTLE_MS`] ago.
    shown: bool,
    /// The last read (another director), and when it last changed (ms).
    read: bool,
    since: u64,
}

impl Scenes {
    const fn pack(self) -> u64 {
        (self.since << 2) | ((self.read as u64) << 1) | self.shown as u64
    }

    const fn unpack(v: u64) -> Self {
        Self { shown: v & 1 != 0, read: v & 2 != 0, since: v >> 2 }
    }

    /// After `scene` at `now` (ms). A scene counts at once, so no frame of
    /// it is forced into first person; gameplay only once it has stood.
    fn saw(self, scene: Scene, now: u64) -> Self {
        let read = match scene {
            Scene::Unknown => return Self::default(),
            Scene::Away => return self,
            Scene::Gameplay => false,
            Scene::Other => true,
        };
        let since = if read != self.read { now } else { self.since };
        let shown = read || (self.shown && now.saturating_sub(since) < SETTLE_MS);
        Self { shown, read, since }
    }
}

/// What the selector keeps between its runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub seats: Seats,
    pub scenes: Scenes,
}

/// Whether first person is held now, and the state to keep: the option
/// `on`, the vehicles row, what was learned of the seat and of the camera
/// directors, and when.
pub fn decide(on: bool, vehicles: Vehicles, seen: Seen, scene: Scene, state: State, now: u64) -> (State, bool) {
    let state = State { seats: state.seats.saw(seen, now), scenes: state.scenes.saw(scene, now) };
    let seat_allows = match (vehicles, seen) {
        (Vehicles::FirstPerson, _) | (_, Seen::Unknown) => true,
        (Vehicles::ThirdPerson, _) => !state.seats.seated,
    };
    (state, on && seat_allows && !state.scenes.shown)
}

/// The seat, read only when the vehicles row asks for it.
fn look(on: bool, vehicles: Vehicles) -> Seen {
    if !on || vehicles == Vehicles::FirstPerson || !vehicle::seat_known() {
        return Seen::Unknown;
    }
    match vehicle::seat_in_play() {
        None => Seen::Away,
        Some(Seat::None) => Seen::OnFoot,
        Some(_) => Seen::InVehicle,
    }
}

/// The camera directors, read only while the option is on.
fn look_scene(on: bool) -> Scene {
    if !on || !vehicle::seat_known() {
        return Scene::Unknown;
    }
    match vehicle::other_camera_in_play() {
        None => Scene::Away,
        Some(false) => Scene::Gameplay,
        Some(true) => Scene::Other,
    }
}

fn now_ms() -> u64 {
    START.elapsed().as_millis() as u64
}

/// What one run of the selector decided from, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Run {
    on: bool,
    held: bool,
    seen: Seen,
    scene: Scene,
    /// Why not held: `off`, `scene` or `seat`; `held` when it is.
    why: &'static str,
}

/// Whether first person is to be held at this run of the selector.
fn holding() -> Run {
    let (on, vehicles) = (on(), vehicles());
    let (seen, scene) = (look(on, vehicles), look_scene(on));
    let state = State {
        seats: Seats::unpack(SEATS.load(Ordering::Relaxed)),
        scenes: Scenes::unpack(SCENES.load(Ordering::Relaxed)),
    };
    let (state, held) = decide(on, vehicles, seen, scene, state, now_ms());
    SEATS.store(state.seats.pack(), Ordering::Relaxed);
    SCENES.store(state.scenes.pack(), Ordering::Relaxed);
    // Frame Warp's motion profile follows the view actually shown.
    if WANTED.swap(held, Ordering::Relaxed) != held {
        larp_gpu::framewarp::set_first_person(held);
    }
    let why = match () {
        _ if held => "held",
        _ if !on => "off",
        _ if state.scenes.shown => "scene",
        _ => "seat",
    };
    Run { on, held, seen, scene, why }
}

/// `LARP_FIRST_PERSON_TRACE=1`: a `first person:` line at info level each
/// time what the selector sees changes while the option is on (and once
/// as it goes off), to tell what the title's scenes look like from here:
/// the camera directors, the view mode the title left at the selector's
/// entry, what was decided and why, the seat and the input contexts. At
/// most [`TRACE_PER_SECOND`] lines a second (a change held back is logged
/// at the next run allowed) and [`TRACE_LINES`] in all. Off by default;
/// when on, its log lines are formatted on the camera thread.
mod trace {
    use super::*;
    use std::hash::{DefaultHasher, Hash, Hasher};

    pub const TRACE_PER_SECOND: u32 = 4;
    pub const TRACE_LINES: u32 = 4000;

    /// 0 not read yet, 1 off, 2 on.
    static SWITCH: AtomicU8 = AtomicU8::new(0);
    static LAST: AtomicU64 = AtomicU64::new(0);
    static WAS_ON: AtomicBool = AtomicBool::new(false);
    static SECOND: AtomicU64 = AtomicU64::new(0);
    static IN_SECOND: AtomicU32 = AtomicU32::new(0);
    static LINES: AtomicU32 = AtomicU32::new(0);

    fn wanted() -> bool {
        match SWITCH.load(Ordering::Relaxed) {
            1 => false,
            2 => true,
            _ => {
                let on = std::env::var_os("LARP_FIRST_PERSON_TRACE").is_some_and(|v| v == "1");
                SWITCH.store(if on { 2 } else { 1 }, Ordering::Relaxed);
                if on {
                    tracing::info!("first person: trace on (LARP_FIRST_PERSON_TRACE=1)");
                }
                on
            }
        }
    }

    /// After a run of the selector: `mode` as the title left it at entry,
    /// `rewritten` the title changed it while we held it.
    pub fn note(run: Run, mode: u32, rewritten: bool) {
        if !wanted() || !(run.on || WAS_ON.swap(false, Ordering::Relaxed)) {
            return;
        }
        WAS_ON.store(run.on, Ordering::Relaxed);
        let seat = vehicle::seat_in_play();
        let directors = vehicle::directors();
        let in_world = vehicle::in_world();
        let look_locked = crate::mouselook::look_locked_by_block();
        let look_idle = crate::mouselook::camera_locked_for_minigame();
        let stick = crate::native_actions::right_stick_context(|| seat.unwrap_or_default());
        let trigger = crate::native_actions::trigger_context();
        let mut h = DefaultHasher::new();
        (run, mode, rewritten, seat, directors, in_world, look_locked, look_idle).hash(&mut h);
        (stick as u8, trigger as u8).hash(&mut h);
        let key = h.finish();
        if LAST.load(Ordering::Relaxed) == key {
            return;
        }
        let second = now_ms() / 1000;
        if SECOND.swap(second, Ordering::Relaxed) != second {
            IN_SECOND.store(0, Ordering::Relaxed);
        }
        if IN_SECOND.fetch_add(1, Ordering::Relaxed) >= TRACE_PER_SECOND {
            return;
        }
        let lines = LINES.fetch_add(1, Ordering::Relaxed);
        if lines >= TRACE_LINES {
            if lines == TRACE_LINES {
                tracing::info!("first person: trace stops here ({TRACE_LINES} lines)");
            }
            return;
        }
        LAST.store(key, Ordering::Relaxed);
        let d = directors.unwrap_or_default();
        tracing::info!(
            "first person: {} why={} mode_at_entry={mode} title_rewrote={rewritten} seat={seat:?} scene={:?} \
             in_world={in_world} dominant={} other_vtable={:#x} render=[{},{},{}] paused=[{},{},{}] \
             directors={} cameras={} class={:08x} look_locked={look_locked} look_idle={look_idle} \
             stick={stick:?} trigger={trigger:?}",
            if run.held { "held" } else { "released" },
            run.why,
            run.scene,
            if directors.is_some() { d.dominant } else { "unhooked" },
            d.other_vtable,
            d.render[0], d.render[1], d.render[2],
            u8::from(d.paused[0]), u8::from(d.paused[1]), u8::from(d.paused[2]),
            d.directors,
            d.cameras,
            d.class,
        );
    }
}

/// At the entry of the title's camera selector: the view mode at `mode`
/// is made first person while it is to be held ([`decide`]), and the
/// title's own again once it is not.
///
/// # Safety
/// `mode` is the title's view mode, readable and writable, on the thread
/// that selects the camera.
pub unsafe fn selecting(mode: *mut u32) {
    // SAFETY: the caller's view mode.
    let now = unsafe { mode.read_unaligned() };
    let rewritten = HELD.load(Ordering::Relaxed) && now != FIRST_PERSON;
    let run = holding();
    trace::note(run, now, rewritten);
    if run.held {
        if now != FIRST_PERSON {
            // Held or not, a mode other than 2 here is the title's latest
            // own (it wrote it since our last write), the one to give back.
            HELD.store(true, Ordering::Relaxed);
            SAVED.store(now, Ordering::Relaxed);
            // SAFETY: as above.
            unsafe { mode.write_unaligned(FIRST_PERSON) };
        }
    } else if HELD.swap(false, Ordering::Relaxed) {
        // SAFETY: as above.
        unsafe { mode.write_unaligned(SAVED.load(Ordering::Relaxed)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_first_person_and_gives_the_titles_mode_back() {
        let mut mode = 1u32;
        // SAFETY: a u32 of the test's own.
        let mut select = || unsafe {
            selecting(&mut mode);
            mode
        };
        assert_eq!(select(), 1);
        set(true);
        assert_eq!(select(), FIRST_PERSON);
        // Held: a second look does not take 2 for the title's mode.
        assert_eq!(select(), FIRST_PERSON);
        set(false);
        assert_eq!(select(), 1);
        assert_eq!(select(), 1);
    }

    /// Runs [`decide`] over `(seen, scene, ms)` steps with the option on
    /// and `vehicles`, giving what was held after each.
    fn run_scenes(vehicles: Vehicles, steps: &[(Seen, Scene, u64)]) -> Vec<bool> {
        let mut state = State::default();
        steps
            .iter()
            .map(|&(seen, scene, now)| {
                let (next, held) = decide(true, vehicles, seen, scene, state, now);
                state = next;
                held
            })
            .collect()
    }

    /// [`run_scenes`] in gameplay with third person in vehicles.
    fn run(steps: &[(Seen, u64)]) -> Vec<bool> {
        let steps: Vec<_> = steps.iter().map(|&(seen, now)| (seen, Scene::Gameplay, now)).collect();
        run_scenes(Vehicles::ThirdPerson, &steps)
    }

    #[test]
    fn first_person_vehicles_on_foot_is_held() {
        use Seen::*;
        assert_eq!(run(&[(OnFoot, 1000), (OnFoot, 5000)]), [true, true]);
    }

    #[test]
    fn first_person_vehicles_entering_releases_only_after_the_seat_settles() {
        use Seen::*;
        let t = 1000;
        let held = run(&[
            (OnFoot, t),
            (InVehicle, t + 10),
            (InVehicle, t + 10 + SETTLE_MS - 1),
            (InVehicle, t + 10 + SETTLE_MS),
            (InVehicle, t + 5000),
        ]);
        assert_eq!(held, [true, true, true, false, false]);
    }

    #[test]
    fn first_person_vehicles_leaving_holds_again_after_the_settle() {
        use Seen::*;
        let held = run(&[
            (InVehicle, 1000),
            (OnFoot, 2000),
            (OnFoot, 2000 + SETTLE_MS - 1),
            (OnFoot, 2000 + SETTLE_MS),
        ]);
        assert_eq!(held, [false, false, false, true]);
    }

    #[test]
    fn first_person_vehicles_a_brief_seat_does_not_flap() {
        use Seen::*;
        // In a seat for less than the settle, twice: the view stays.
        let held = run(&[
            (OnFoot, 1000),
            (InVehicle, 1100),
            (OnFoot, 1200),
            (InVehicle, 1300),
            (OnFoot, 1400),
            (OnFoot, 1400 + SETTLE_MS),
        ]);
        assert!(held.iter().all(|&h| h), "{held:?}");
    }

    #[test]
    fn first_person_vehicles_out_of_play_keeps_the_last_seat() {
        use Seen::*;
        // Paused in a car: out of play reads nothing, so no cut while the
        // menu is open nor when play goes on.
        let held = run(&[(InVehicle, 1000), (Away, 2000), (Away, 9000), (InVehicle, 9001)]);
        assert_eq!(held, [false, false, false, false]);
        // Unprimed (loading) counts as on foot.
        assert_eq!(run(&[(Away, 0), (InVehicle, 10)]), [true, false]);
    }

    #[test]
    fn first_person_vehicles_option_off_releases_at_once() {
        let (state, _) = decide(true, Vehicles::ThirdPerson, Seen::OnFoot, Scene::Gameplay, State::default(), 1000);
        for vehicles in [Vehicles::FirstPerson, Vehicles::ThirdPerson] {
            for seen in [Seen::Unknown, Seen::Away, Seen::OnFoot, Seen::InVehicle] {
                for scene in [Scene::Unknown, Scene::Away, Scene::Gameplay, Scene::Other] {
                    let held = decide(false, vehicles, seen, scene, state, 1001).1;
                    assert!(!held, "{vehicles:?} {seen:?} {scene:?}");
                }
            }
        }
    }

    #[test]
    fn first_person_vehicles_first_person_mode_holds_everywhere() {
        let mut state = State::default();
        for (i, seen) in [Seen::OnFoot, Seen::InVehicle, Seen::Away, Seen::Unknown].into_iter().enumerate() {
            let (next, held) = decide(true, Vehicles::FirstPerson, seen, Scene::Gameplay, state, 1000 * i as u64);
            state = next;
            assert!(held, "{seen:?}");
        }
    }

    #[test]
    fn first_person_vehicles_unknown_seat_is_held() {
        use Seen::*;
        assert_eq!(run(&[(Unknown, 0), (Unknown, 5000)]), [true, true]);
        // And it forgets the seat: the next read counts at once.
        assert_eq!(run(&[(InVehicle, 0), (Unknown, 1000), (OnFoot, 1001)]), [false, true, true]);
    }

    #[test]
    fn first_person_vehicles_seats_pack_round_trips() {
        let s = Seats { primed: true, seated: false, read: true, since: 123_456_789 };
        assert_eq!(Seats::unpack(s.pack()), s);
        assert_eq!(Seats::unpack(0), Seats::default());
        let s = Scenes { shown: true, read: false, since: 987_654_321 };
        assert_eq!(Scenes::unpack(s.pack()), s);
        assert_eq!(Scenes::unpack(0), Scenes::default());
    }

    #[test]
    fn first_person_scene_on_foot_releases_at_once() {
        use {Scene::*, Seen::*};
        for vehicles in [Vehicles::FirstPerson, Vehicles::ThirdPerson] {
            let held = run_scenes(vehicles, &[(OnFoot, Gameplay, 1000), (OnFoot, Other, 1001), (OnFoot, Other, 9000)]);
            assert_eq!(held, [true, false, false], "{vehicles:?}");
        }
    }

    #[test]
    fn first_person_scene_end_holds_again_after_the_settle() {
        use {Scene::*, Seen::*};
        let held = run_scenes(Vehicles::FirstPerson, &[
            (OnFoot, Other, 1000),
            (OnFoot, Gameplay, 5000),
            (OnFoot, Gameplay, 5000 + SETTLE_MS - 1),
            (OnFoot, Gameplay, 5000 + SETTLE_MS),
        ]);
        assert_eq!(held, [false, false, false, true]);
        // Gameplay for a moment inside a scene (a cut between its cameras)
        // keeps it released.
        let held = run_scenes(Vehicles::FirstPerson, &[
            (OnFoot, Other, 1000),
            (OnFoot, Gameplay, 1100),
            (OnFoot, Other, 1200),
            (OnFoot, Gameplay, 2000),
            (OnFoot, Gameplay, 2000 + SETTLE_MS),
        ]);
        assert_eq!(held, [false, false, false, false, true]);
    }

    #[test]
    fn first_person_scene_in_a_vehicle_keeps_the_titles_view() {
        use {Scene::*, Seen::*};
        // First person in vehicles: the driving cinematic camera or a scene
        // in a car releases, and gameplay in the car holds again.
        let held = run_scenes(Vehicles::FirstPerson, &[
            (InVehicle, Gameplay, 1000),
            (InVehicle, Other, 2000),
            (InVehicle, Gameplay, 3000),
            (InVehicle, Gameplay, 3000 + SETTLE_MS),
        ]);
        assert_eq!(held, [true, false, false, true]);
        // Third person in vehicles: released throughout, and the scene's end
        // on foot waits both settles.
        let held = run_scenes(Vehicles::ThirdPerson, &[
            (InVehicle, Gameplay, 1000),
            (InVehicle, Other, 2000),
            (OnFoot, Other, 3000),
            (OnFoot, Gameplay, 4000),
            (OnFoot, Gameplay, 4000 + SETTLE_MS),
        ]);
        assert_eq!(held, [false, false, false, false, true]);
    }

    #[test]
    fn first_person_scene_out_of_play_keeps_the_last_read() {
        use {Scene::*, Seen::*};
        // Paused during a scene, and paused in gameplay: no change either way.
        let held = run_scenes(Vehicles::FirstPerson, &[
            (OnFoot, Other, 1000),
            (Seen::Away, Scene::Away, 2000),
            (OnFoot, Other, 9000),
            (OnFoot, Gameplay, 9500),
            (OnFoot, Gameplay, 9500 + SETTLE_MS),
            (Seen::Away, Scene::Away, 20_000),
        ]);
        assert_eq!(held, [false, false, false, false, true, true]);
    }

    #[test]
    fn first_person_scene_unknown_is_held() {
        use {Scene::*, Seen::*};
        // No director can be read: first person as before.
        assert_eq!(run_scenes(Vehicles::FirstPerson, &[(OnFoot, Scene::Unknown, 0), (InVehicle, Scene::Unknown, 5000)]), [true, true]);
        // And a scene read before is forgotten.
        assert_eq!(run_scenes(Vehicles::FirstPerson, &[(OnFoot, Other, 0), (OnFoot, Scene::Unknown, 10)]), [false, true]);
    }
}
