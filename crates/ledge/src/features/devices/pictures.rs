//! Pictures of the panels, see [`crate::pictures`].

use ledge_win::{
    drives::{DriveLetter, FixedDrive},
    traffic::Link,
};

use super::{Device, Known, Speeds};
use crate::{
    bar::Percent,
    pictures::{Outcome, quiet_ui, save, theme},
};

const fn drive(letter: DriveLetter, (used, total): (u64, u64)) -> FixedDrive {
    FixedDrive {
        letter,
        free: (total - used) << 30,
        total: total << 30,
        is_system: letter.0 == 'C',
    }
}

fn known() -> Known {
    let wave = |step: u8| Percent::of(0.4 + 0.3 * (f64::from(step) * 0.7).sin());
    let speeds = |step: u64| Speeds {
        download: (step * 7 % 11) * 91_000_000,
        upload: (step * 5 % 7) * 6_000,
    };
    Known {
        card: "Harbour Graphics RTX 4070 Ti SUPER".to_owned(),
        graphics: (0..18).map(wave).collect(),
        drives: vec![
            drive(DriveLetter('C'), (719, 931)),
            drive(DriveLetter('D'), (1600, 1863)),
            drive(DriveLetter('E'), (460, 465)),
        ],
        link: Some(Link::WiFi),
        speeds: (0..24).map(speeds).collect(),
    }
}

#[test]
#[ignore = "writes pictures to look at"]
fn pictures_of_the_panels() -> Outcome {
    let known = known();
    let cases = [
        ("devices-graphics", Device::Graphics),
        ("devices-disks", Device::Disks),
        ("devices-network", Device::Network),
    ];
    for (name, device) in cases {
        let area = known.size(device).area();
        save(name, (area.width, area.height), |canvas| {
            theme().draw_ground(canvas, area, 0.0)?;
            known.draw(&mut quiet_ui(canvas, theme()), device)
        })?;
    }
    Ok(())
}
