//! Tests of the spaces and the session.

use jiff::civil::date;
use proptest::prelude::*;

use super::*;
use crate::geometry::Rect;
use crate::identity::{MonitorId, WindowHandle};
use crate::testing::TestResult;

const SCREEN: Rect = Rect::new(-1080, -418, 1080, 1920);

fn placement(window: Rect) -> Placement {
    let monitor = MonitorId("left".into());
    Placement::new(monitor, WindowState::Normal, window, SCREEN)
}

fn app(id: &str, title: &str) -> SavedWindow {
    SavedWindow {
        target: Target::App {
            id: AppId(id.into()),
            arguments: Vec::new(),
        },
        title: title.into(),
        placement: placement(SCREEN),
    }
}

fn open(handle: isize, id: &str, title: &str) -> OpenWindow {
    OpenWindow {
        handle: WindowHandle(handle),
        app: AppId(id.into()),
        title: title.into(),
    }
}

#[test]
fn placement_scales_with_the_screen() {
    let half = placement(Rect::new(-540, -418, 540, 960));
    let scaled = half.rect(Rect::new(0, 0, 2000, 1000));
    assert_eq!(scaled, Rect::new(1000, 0, 1000, 500));
}

#[test]
fn placement_keeps_the_title_bar_reachable() {
    let beyond_corner = placement(Rect::new(9000, -9000, 500, 400)).rect(SCREEN);
    assert_eq!((beyond_corner.x, beyond_corner.y), (-80, -418));
    let opposite = placement(Rect::new(-9000, 9000, 500, 400)).rect(SCREEN);
    assert_eq!((opposite.x, opposite.y), (-1500, 1422));
}

#[test]
fn plan_reuses_each_open_window_once() -> TestResult {
    let url = WebLink::parse("https://a.com")?;
    let page = SavedWindow {
        target: Target::WebPage { url },
        ..app("", "News")
    };
    let saved = [
        app("C:\\Code.exe", "one"),
        app("C:\\Code.exe", "two"),
        app("C:\\Code.exe", "three"),
        page.clone(),
        page,
        app("C:\\Mail.exe", ""),
    ];
    let open = [
        open(1, "c:\\code.exe", "two"),
        open(2, "c:\\code.exe", "other"),
        open(3, "chrome.exe", "News"),
    ];
    let expected = [
        WindowAction::Reuse(WindowHandle(2)),
        WindowAction::Reuse(WindowHandle(1)),
        WindowAction::Launch,
        WindowAction::Reuse(WindowHandle(3)),
        WindowAction::Launch,
        WindowAction::Launch,
    ];
    assert_eq!(plan(&saved, &open), expected);
    Ok(())
}

#[test]
fn session_is_offered_after_the_next_sign_in() {
    let mut session = Session {
        saved_at: date(2026, 12, 30).at(23, 0, 0, 0),
        sign_in: SignIn(1),
        windows: vec![app("a", "b")],
    };
    assert!(!session.can_be_offered(SignIn(1)));
    assert!(session.can_be_offered(SignIn(2)));
    session.windows.clear();
    assert!(!session.can_be_offered(SignIn(2)));
}

#[test]
fn space_survives_json() -> TestResult {
    let space = Space {
        name: "Work".into(),
        number: Some(SpaceNumber::try_from(1)?),
        windows: vec![app("a", "b")],
        notifications: SpaceNotifications::Hold,
    };
    let text = serde_json::to_string(&space)?;
    assert_eq!(serde_json::from_str::<Space>(&text)?, space);
    for number in [0, 10] {
        assert_eq!(SpaceNumber::try_from(number), Err(InvalidSpaceNumber));
    }
    Ok(())
}

proptest! {
    #[test]
    fn placement_is_exact_on_the_same_screen(
        x in 0..900,
        y in 0..1800,
        width in 100..1080,
        height in 100..1920,
    ) {
        let window = Rect::new(SCREEN.x + x, SCREEN.y + y, width, height);
        prop_assert_eq!(placement(window).rect(SCREEN), window);
    }

    #[test]
    fn placement_never_panics(window in any::<[i32; 4]>(), area in any::<[i32; 4]>()) {
        let rect = |[x, y, width, height]: [i32; 4]| Rect::new(x, y, width, height);
        let monitor = MonitorId(String::new());
        let placement = Placement::new(monitor, WindowState::Normal, rect(window), rect(area));
        let restored = placement.rect(rect(area));
        prop_assert!(restored.width > 0 && restored.height > 0);
    }
}
