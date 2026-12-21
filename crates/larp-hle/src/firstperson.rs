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

use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

use crate::vehicle::{self, Seat};

const FIRST_PERSON: u32 = 2;

/// How long a seat (or being on foot) has to stand before the view
/// follows it, in milliseconds.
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

/// `first_person_vehicles`' value (`crate::settings`); takes effect at the
/// selector's next run.
pub fn set_vehicles(vehicles: Vehicles) {
    VEHICLES.store(vehicles as u8, Ordering::Release);
}

pub fn vehicles() -> Vehicles {
    Vehicles::from_u8(VEHICLES.load(Ordering::Acquire))
}

/// What the selector learns of the player's seat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// Whether first person is held now, and the seat state to keep: the
/// option `on`, the vehicles row, what was learned of the seat and when.
pub fn decide(on: bool, vehicles: Vehicles, seen: Seen, seats: Seats, now: u64) -> (Seats, bool) {
    let seats = seats.saw(seen, now);
    let held = on
        && match (vehicles, seen) {
            (Vehicles::FirstPerson, _) | (_, Seen::Unknown) => true,
            (Vehicles::ThirdPerson, _) => !seats.seated,
        };
    (seats, held)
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

fn now_ms() -> u64 {
    START.elapsed().as_millis() as u64
}

/// Whether first person is to be held at this run of the selector.
fn holding() -> bool {
    let (on, vehicles) = (on(), vehicles());
    let seen = look(on, vehicles);
    let (seats, held) = decide(on, vehicles, seen, Seats::unpack(SEATS.load(Ordering::Relaxed)), now_ms());
    SEATS.store(seats.pack(), Ordering::Relaxed);
    // Frame Warp's motion profile follows the view actually shown.
    if WANTED.swap(held, Ordering::Relaxed) != held {
        larp_gpu::framewarp::set_first_person(held);
    }
    held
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
    if holding() {
        if now != FIRST_PERSON {
            if !HELD.swap(true, Ordering::Relaxed) {
                SAVED.store(now, Ordering::Relaxed);
            }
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

    /// Runs [`decide`] over `(seen, ms)` steps with the option on and
    /// third person in vehicles, giving what was held after each.
    fn run(steps: &[(Seen, u64)]) -> Vec<bool> {
        let mut seats = Seats::default();
        steps
            .iter()
            .map(|&(seen, now)| {
                let (next, held) = decide(true, Vehicles::ThirdPerson, seen, seats, now);
                seats = next;
                held
            })
            .collect()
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
        let (seats, _) = decide(true, Vehicles::ThirdPerson, Seen::OnFoot, Seats::default(), 1000);
        for vehicles in [Vehicles::FirstPerson, Vehicles::ThirdPerson] {
            for seen in [Seen::Unknown, Seen::Away, Seen::OnFoot, Seen::InVehicle] {
                assert!(!decide(false, vehicles, seen, seats, 1001).1, "{vehicles:?} {seen:?}");
            }
        }
    }

    #[test]
    fn first_person_vehicles_first_person_mode_holds_everywhere() {
        let mut seats = Seats::default();
        for (i, seen) in [Seen::OnFoot, Seen::InVehicle, Seen::Away, Seen::Unknown].into_iter().enumerate() {
            let (next, held) = decide(true, Vehicles::FirstPerson, seen, seats, 1000 * i as u64);
            seats = next;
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
    }
}
