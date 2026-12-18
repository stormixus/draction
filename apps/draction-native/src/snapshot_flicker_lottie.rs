//! The Lottie flicker check — `DRACTION_SNAPSHOT_ONLY=flicker-lottie`.
//!
//! The extension of 8-1's flicker check to the Draky Lottie display. It opens a
//! dedicated window (not the first opened) holding a [`LottieWidget`] with the
//! shared test animation, lets the widget's own clock run, and screenshots the
//! window repeatedly. A capture fails (exit 1) when it holds fewer opaque
//! pixels than [`MIN_OPAQUE`] — that is the blink this catches: a frame that
//! was not uploaded in time draws empty. The widget uses straight-alpha
//! `from_rgba` handles, which upload synchronously (8-1), so every capture
//! passes.
//!
//! Unlike the sprite check, the widget drives its own clock, so the captures
//! are not tied to specific frames; the check verifies the property that
//! matters — every capture holds content, i.e. no frame is ever blank.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use iced::window::Screenshot;

use crate::app::{App, Message};
use crate::overlay::lottie::dotlottie::DotLottiePlayer;
use crate::overlay::lottie::testdata::TEST_LOTTIE;
use crate::overlay::lottie::widget::LottieWidget;
use crate::overlay::lottie::DrakyPlayer;

/// The flicker window's logical size.
pub const WINDOW: f32 = 300.0;
/// The sprite's logical size inside the window.
pub const SPRITE: f32 = 240.0;
/// The scale factor the widget renders at (480 physical px for the 240 px box).
pub const SCALE: f32 = 2.0;
/// The widget's clock step (~30 fps).
pub const TICK: Duration = Duration::from_millis(33);
/// How long after the window opens (and between captures) before a screenshot:
/// long enough for the widget to render and animate a few frames.
pub const SETTLE: Duration = Duration::from_millis(80);
/// How many captures the run takes before it passes.
pub const CAPTURES: usize = 12;
/// A capture passes when it holds at least this many opaque pixels. The test
/// animation's square is on screen in every frame, so a rendered capture is
/// hundreds of pixels and a blank one is zero.
pub const MIN_OPAQUE: usize = 50;

/// The Lottie flicker run's state.
pub struct Run {
    /// The dedicated window.
    pub window: Option<iced::window::Id>,
    /// The player shared with the widget.
    pub player: Rc<RefCell<DotLottiePlayer>>,
    /// How many captures have passed.
    pub captures: usize,
}

/// Open the flicker window with the test animation loaded and start capturing.
pub fn start(state: &mut App) -> iced::Task<Message> {
    let player = Rc::new(RefCell::new(DotLottiePlayer::new()));
    player
        .borrow_mut()
        .load(TEST_LOTTIE.as_bytes())
        .expect("the test Lottie loads");
    let (id, opened) = iced::window::open(iced::window::Settings {
        size: iced::Size::new(WINDOW, WINDOW),
        ..iced::window::Settings::default()
    });
    if let Some(run) = state.snapshot.as_mut() {
        run.flicker_lottie = Some(Run {
            window: Some(id),
            player,
            captures: 0,
        });
    }
    opened.map(|_| Message::SnapshotFlickerLottieOpened)
}

/// The flicker window's content: the self-driving Lottie widget.
pub fn view(state: &App) -> crate::widgets::El<'_> {
    match state
        .snapshot
        .as_ref()
        .and_then(|run| run.flicker_lottie.as_ref())
    {
        Some(run) => LottieWidget::new(&run.player, SPRITE, WINDOW, SCALE, TICK).into(),
        None => iced::widget::text("loading").into(),
    }
}

/// The window finished opening: settle, then capture.
pub fn opened(_state: &mut App) -> iced::Task<Message> {
    settle()
}

/// A capture arrived: check it, then settle and capture again.
pub fn shot(state: &mut App, screenshot: &Screenshot) -> iced::Task<Message> {
    let Some(run) = state.snapshot.as_ref().and_then(|r| r.flicker_lottie.as_ref()) else {
        return iced::Task::none();
    };
    let opaque = count_opaque(screenshot);
    if opaque < MIN_OPAQUE {
        eprintln!(
            "flicker-lottie: capture {} drew {} opaque pixels, expected >= {} — the frame was blank",
            run.captures, opaque, MIN_OPAQUE
        );
        std::process::exit(1);
    }
    let Some(run) = state
        .snapshot
        .as_mut()
        .and_then(|r| r.flicker_lottie.as_mut())
    else {
        return iced::Task::none();
    };
    run.captures += 1;
    if run.captures >= CAPTURES {
        println!("flicker-lottie: all {CAPTURES} captures drew content");
        std::process::exit(0);
    }
    settle()
}

/// Wait [`SETTLE`] then capture the flicker window.
pub fn settle() -> iced::Task<Message> {
    iced::Task::perform(
        async move {
            tokio::time::sleep(SETTLE).await;
        },
        |_| Message::SnapshotFlickerLottieCapture,
    )
}

/// The opaque (alpha > 0) pixel count of a screenshot.
fn count_opaque(screenshot: &Screenshot) -> usize {
    screenshot
        .rgba
        .chunks(4)
        .filter(|pixel| pixel[3] > 0)
        .count()
}