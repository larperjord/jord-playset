//! `LARP_SLOWDOWN_TEST=<steps>` (off unless set; tests only): sets off, at
//! given times, what came before the frame rates that stayed low until a
//! restart, each on its own. Seconds count from the title's world being drawn:
//! `60 mode quality, 70 mode native, 120 fill 700 5` changes an F10 choice
//! (each upscaler mode change remakes the renderer) and puts the card's
//! memory 700 MB past the system's budget for 5 seconds.

use std::time::{Duration, Instant};

use super::change;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Act {
    /// The F10 row `key` to `value`.
    Set { key: &'static str, value: String },
    /// Megabytes past the system's budget, for so many seconds; `first`
    /// (`grab`) pushes the title's own memory out instead of the fill.
    /// A third number leaves so many megabytes free and keeps the rest.
    Fill { over_mb: u64, secs: u64, first: bool, leave_mb: Option<u64> },
}

fn parse(text: &str) -> Option<Vec<(u64, Act)>> {
    text.split(',').map(str::trim).filter(|s| !s.is_empty()).map(|step| {
        let mut words = step.splitn(3, ' ');
        let at = words.next()?.parse().ok()?;
        let act = match (words.next()?, words.next()?) {
            ("mode", value) => Act::Set { key: "upscaler_mode", value: value.to_owned() },
            ("blur", value) => Act::Set { key: "motion_blur", value: value.to_owned() },
            ("fg", value) => Act::Set { key: "frame_generation", value: value.to_owned() },
            (kind @ ("fill" | "grab"), rest) => {
                let (over, secs) = rest.split_once(' ')?;
                let (secs, leave) = secs.split_once(' ').map_or((secs, None), |(s, l)| (s, Some(l)));
                let leave_mb = leave.map(str::parse).transpose().ok()?;
                Act::Fill { over_mb: over.parse().ok()?, secs: secs.parse().ok()?, first: kind == "grab", leave_mb }
            }
            _ => return None,
        };
        Some((at, act))
    }).collect()
}

fn run(act: &Act) {
    match act {
        Act::Set { key, value } => {
            let mut state = crate::settings::state();
            let Some(s) = state.as_mut() else { return };
            let found = s.opts.iter().position(|o| o.def.key == *key)
                .and_then(|o| s.opts[o].def.choices.iter().position(|c| c.text == value).map(|i| (o, i)));
            tracing::info!(key, value, found = found.is_some(), "slowdown test: F10 choice");
            if let Some((o, i)) = found {
                change::change(s, o, Some(i));
            }
        }
        Act::Fill { over_mb, secs, first, leave_mb } => {
            larp_gpu::cardmem::test_fill(over_mb << 20, Duration::from_secs(*secs), *first, leave_mb.map(|m| m << 20));
        }
    }
}

pub(in crate::settings) fn start() {
    let Ok(text) = std::env::var("LARP_SLOWDOWN_TEST") else { return };
    let Some(steps) = parse(&text) else {
        tracing::warn!(text, "slowdown test: not understood, nothing runs");
        return;
    };
    let body = move || {
        while !crate::settings::world_drawn() {
            std::thread::sleep(Duration::from_millis(500));
        }
        let from = Instant::now();
        tracing::info!(steps = steps.len(), "slowdown test: the world is drawn, the clock runs");
        for (at, act) in &steps {
            std::thread::sleep((from + Duration::from_secs(*at)).saturating_duration_since(Instant::now()));
            run(act);
        }
        tracing::info!("slowdown test: last step done");
    };
    let _ = std::thread::Builder::new().name("slowdown test".into()).spawn(body);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_read_whole_or_not_at_all() {
        let set = |key, value: &str| Act::Set { key, value: value.into() };
        assert_eq!(
            parse("60 mode ultra quality, 70 mode native,120 fill 700 5,130 grab 9 1 400"),
            Some(vec![
                (60, set("upscaler_mode", "ultra quality")),
                (70, set("upscaler_mode", "native")),
                (120, Act::Fill { over_mb: 700, secs: 5, first: false, leave_mb: None }),
                (130, Act::Fill { over_mb: 9, secs: 1, first: true, leave_mb: Some(400) }),
            ])
        );
        for bad in ["x mode native", "60 mode", "60 fill 700", "60 other 1", "60 mode native, 70"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
