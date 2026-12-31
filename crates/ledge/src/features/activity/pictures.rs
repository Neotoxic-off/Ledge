//! Pictures of the panel, see [`crate::pictures`].

use std::{path::PathBuf, time::Instant};

use super::{
    Findings, Part, Program,
    view::{Load, Question, Shown, size},
};
use crate::{
    bar::Percent,
    pictures::{Outcome, quiet_ui, save, theme},
};

fn program(name: &str, (share, memory): (u64, u64), can_end: bool) -> Program {
    Program {
        path: PathBuf::from(format!(r"D:\none\{name}.exe")),
        name: name.to_owned(),
        processes: 3,
        share,
        memory: memory << 20,
        can_end,
        has_icon: name.len().is_multiple_of(2),
    }
}

fn shown(asked: Option<&str>) -> Shown {
    let programs = vec![
        program("Harbour Browser", (184, 3120), true),
        program("Lighthouse Studio", (96, 1890), true),
        program("Window manager", (41, 240), false),
        program("A program with a name far too long", (22, 860), true),
        program("Attic Music", (8, 410), true),
        program("Bakery", (0, 95), true),
    ];
    Shown {
        asked: asked.map(|name| Question {
            program: PathBuf::from(format!(r"D:\none\{name}.exe")),
            since: Instant::now(),
        }),
        refused: Some(PathBuf::from(r"D:\none\Attic Music.exe")),
        findings: Findings {
            programs,
            processes: 287,
        },
    }
}

#[test]
#[ignore = "writes pictures to look at"]
fn pictures_of_the_panel() -> Outcome {
    let wave = |step: u8| Percent::of(0.4 + 0.3 * (f64::from(step) * 0.7).sin());
    let history: Vec<Percent> = (0..18).map(wave).collect();
    let cases = [
        (
            "activity-processor",
            Part::Processor,
            "Up for 10 h 17 min".to_owned(),
            None,
        ),
        (
            "activity-memory",
            Part::Memory,
            "27.5 GB of 63.9 GB".to_owned(),
            Some("Lighthouse Studio"),
        ),
    ];
    for (name, part, detail, asked) in cases {
        let load = Load {
            history: history.clone(),
            detail,
        };
        let area = size().area();
        save(name, (area.width, area.height), |canvas| {
            theme().draw_ground(canvas, area, 0.0)?;
            let mut ui = quiet_ui(canvas, theme());
            shown(asked).draw(&mut ui, (part, &load), &|frame, _, place| {
                frame.icon('\u{ECAA}', place)
            })
        })?;
    }
    Ok(())
}
