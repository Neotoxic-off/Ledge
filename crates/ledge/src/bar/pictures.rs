//! Pictures of the bar, see [`crate::pictures`].

use std::time::Instant;

use ledge_core::switch::Switch;
use ledge_win::{
    apps::{IconSize, file_icon},
    canvas::Rect,
    windows_list,
};

use super::{
    apps::{AppsPill, Hops, Moment},
    content::Content,
    layout::{BAR_HEIGHT, RADIUS},
    live::{LivePill, Percent, Picture},
    meter::{Form, HISTORY, Meter},
    pill::Feel,
    status::Status,
    tools::{ToolSign, ToolsPill},
    traffic::TrafficPill,
};
use crate::{
    desktop::{AppKey, AppState, BarApp},
    features::PanelKind,
    pictures::{Outcome, quiet_ui, save, theme},
    ui::{Theme, sign_of},
};

const MARGIN: f32 = 12.0;

fn meters() -> [Content; 2] {
    let loads: [f64; HISTORY] = std::array::from_fn(|index| {
        let step = f64::from(u8::try_from(index).unwrap_or(0));
        0.35 + 0.25 * (step * 0.9).sin() + 0.1 * (step * 2.3).cos()
    });
    [
        Content::Meter(Meter {
            panel: PanelKind::Memory,
            name: "Memory",
            sign: '\u{EEA0}',
            load: Percent::of(0.84),
            form: Form::Ring("27.0 GB".to_owned()),
        }),
        Content::Meter(Meter {
            panel: PanelKind::Processor,
            name: "Processor",
            sign: '\u{E950}',
            load: Percent::of(0.41),
            form: Form::Trace(loads.map(Percent::of).to_vec()),
        }),
    ]
}

fn extras() -> [Content; 3] {
    let [_, Content::Meter(processor)] = meters() else {
        unreachable!("the second meter is the processor");
    };
    [
        Content::Meter(Meter {
            panel: PanelKind::Graphics,
            sign: sign_of(PanelKind::Graphics),
            ..processor.clone()
        }),
        Content::Meter(Meter {
            panel: PanelKind::Disks,
            sign: sign_of(PanelKind::Disks),
            load: Percent::of(0.77),
            form: Form::Room("888 GB free".to_owned()),
            ..processor
        }),
        Content::Traffic(TrafficPill {
            download: "888 MB/s".to_owned(),
            upload: "40 KB/s".to_owned(),
        }),
    ]
}

fn timer() -> Content {
    Content::Live(LivePill {
        panel: PanelKind::Timer,
        subject: "Timer",
        picture: Picture::Glyph('\u{E916}'),
        title: "12:40".to_owned(),
        progress: Some(Percent::of(0.6)),
        width: 112.0,
    })
}

fn tools() -> Content {
    let sign = |(panel, waiting)| ToolSign { panel, waiting };
    let tools = [
        (PanelKind::Notes, 0),
        (PanelKind::Calendar, 0),
        (PanelKind::YourDay, 0),
        (PanelKind::Timer, 0),
        (PanelKind::Calculator, 0),
        (PanelKind::Mail, 3),
        (PanelKind::Spaces, 0),
        (PanelKind::Tiling, 0),
        (PanelKind::AiUsage, 0),
    ];
    Content::Tools(ToolsPill {
        tools: tools.map(sign).to_vec(),
    })
}

fn status() -> Content {
    Content::Status(Status {
        question: None,
        language: None,
        panels: Vec::new(),
        sound_icon: '\u{E995}',
        unseen: None,
    })
}

#[test]
#[ignore = "writes pictures to look at"]
fn pictures_of_the_bar() -> Outcome {
    let now = jiff::civil::date(2026, 12, 31).at(16, 29, 0, 0);
    let [memory, processor] = meters();
    let [graphics, disk, network] = extras();
    let pills = [
        ("bar-1-memory", memory, 140.0),
        ("bar-2-processor", processor, 148.0),
        ("bar-3-timer", timer(), 112.0),
        ("bar-5-tools", tools(), 318.0),
        ("bar-6-status", status(), 80.0),
        (
            "bar-7-clock",
            Content::clock(now, PanelKind::YourDay),
            118.0,
        ),
        ("bar-8-graphics", graphics, 148.0),
        ("bar-9-disk", disk, 136.0),
        ("bar-10-network", network, 98.0),
        ("bar-11-desktop", Content::ShowDesktop, 44.0),
    ];
    for (name, content, width) in pills {
        picture(name, width, &content)?;
    }
    Ok(())
}

#[test]
#[ignore = "writes pictures to look at"]
fn picture_of_the_apps() -> Outcome {
    let programs = [
        "explorer.exe",
        "notepad.exe",
        "regedit.exe",
        "System32\\mspaint.exe",
    ];
    let windows = windows_list::list()?;
    let theme = theme();
    let size = (slots(programs.len() + 1), BAR_HEIGHT + 2.0 * MARGIN);
    save("bar-4-apps", size, |canvas| {
        let load = |(index, name): (usize, &&str)| {
            let path = std::path::Path::new("C:\\Windows").join(name);
            let icon = file_icon(&path, IconSize(48)).ok();
            BarApp {
                key: AppKey::Program(path),
                id: None,
                name: (*name).to_owned(),
                icon: icon.and_then(|icon| canvas.load(&icon).ok()),
                windows: windows.iter().take(index).map(|one| one.id).collect(),
                processes: Vec::new(),
                programs: Vec::new(),
                state: if index == 1 {
                    AppState::Focused
                } else {
                    AppState::Background
                },
                progress: None,
                badge: None,
            }
        };
        let pill = Content::Apps(AppsPill {
            launcher: Switch::On,
            apps: programs.iter().enumerate().map(load).collect(),
            readout: None,
        });
        draw(canvas, theme, size.0 - 2.0 * MARGIN, &pill)
    })
}

fn slots(count: usize) -> f32 {
    super::apps::slots_width(count) + 2.0 * MARGIN
}

fn picture(name: &str, width: f32, content: &Content) -> Outcome {
    let size = (width + 2.0 * MARGIN, BAR_HEIGHT + 2.0 * MARGIN);
    save(name, size, |canvas| draw(canvas, theme(), width, content))
}

fn draw(
    canvas: &ledge_win::canvas::Canvas<'_>,
    theme: Theme,
    width: f32,
    content: &Content,
) -> ledge_win::Result<()> {
    let hops = Hops::default();
    let moment = Moment {
        feel: Feel::default(),
        hops: &hops,
        capsule: None,
        now: Instant::now(),
    };
    canvas.shifted(MARGIN, MARGIN, |canvas| {
        let island = Rect::new(0.0, 0.0, width, BAR_HEIGHT);
        theme.draw_ground(canvas, island, RADIUS)?;
        content.draw(&mut quiet_ui(canvas, theme), width, moment)
    })
}
