//! The Lottie flicker check — `DRACTION_SNAPSHOT_ONLY=flicker-lottie`.
//!
//! The extension of 8-1's flicker check to the Draky Lottie display, widened
//! in 9-1 to walk **every state**. It opens a dedicated window (not the first
//! opened) holding a [`FlickerWidget`] over the real built-in Draky Lottie,
//! drives the [`ClipPlayer`] through all eight animation states, and screenshots
//! the frame drawn for each. A capture fails (exit 1) when it holds fewer
//! opaque pixels than [`MIN_OPAQUE`] — that is the blink this catches: a frame
//! that was not uploaded in time draws empty.
//!
//! The widget uses straight-alpha `from_rgba` handles, which upload
//! synchronously (8-1), so every capture passes. Unlike the sprite check, the
//! frames come from the Lottie runtime, so the check also proves each state's
//! clip renders content (a missing or blank clip would fail here).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use iced::window::Screenshot;
use iced_core::image::{Allocation, Renderer as _};
use iced_core::layout::{Limits, Node};
use iced_core::mouse::Cursor;
use iced_core::renderer::Style;
use iced_core::widget::tree::{State, Tag, Tree};
use iced_core::{
    Clipboard, ContentFit, Event, Layout, Point, Rectangle, Radians, Rotation, Shell, Size, Vector,
    Widget,
};
use iced::widget::image::{self, FilterMethod};

use crate::app::{App, Message};
use crate::overlay::anim::State as AnimState;
use crate::overlay::lottie::anim::ClipPlayer;
use crate::overlay::lottie::dotlottie::DotLottiePlayer;
use crate::overlay::lottie::load_and_validate;
use crate::overlay::lottie::BUILTIN_LOTTIE;
use crate::widgets::El;

/// The flicker window's logical size.
pub const WINDOW: f32 = 300.0;
/// The sprite's logical size inside the window.
pub const SPRITE: f32 = 240.0;
/// The scale factor the widget renders at (480 physical px for the 240 px box).
pub const SCALE: f32 = 2.0;
/// The widget's clock step (~30 fps); it only re-uploads the current frame.
pub const TICK: Duration = Duration::from_millis(33);
/// How long after a state change before a screenshot: long enough for the
/// widget to render the new frame and the crossfade to finish.
pub const SETTLE: Duration = Duration::from_millis(120);
/// How far into a state the player is ticked before its frame is captured.
const POSE_STEP: Duration = Duration::from_millis(300);
/// A capture passes when it holds at least this many opaque pixels. The
/// dragon covers the middle of every clip, so a rendered capture is hundreds
/// of pixels and a blank one is zero.
pub const MIN_OPAQUE: usize = 50;

/// The eight animation states the check walks, in order.
const STATES: [AnimState; 8] = [
    AnimState::Idle,
    AnimState::Hover,
    AnimState::Eating,
    AnimState::Success,
    AnimState::Fail,
    AnimState::TooBig,
    AnimState::Sleep,
    AnimState::Wave,
];

/// The Lottie flicker run's state.
pub struct Run {
    /// The dedicated window.
    pub window: Option<iced::window::Id>,
    /// The player shared with the widget.
    pub player: Rc<RefCell<ClipPlayer>>,
    /// How many states have been captured.
    pub captures: usize,
}

/// A widget that draws the [`ClipPlayer`]'s current frame, bottom-anchored.
/// It does not advance the clock — the check drives the player through the
/// states — it only re-uploads the current frame on each redraw.
struct FlickerWidget {
    player: Rc<RefCell<ClipPlayer>>,
    base: f32,
    window: f32,
    scale: f32,
}

/// The widget state: the current frame's handle and its pin.
struct FlickerState {
    handle: Option<image::Handle>,
    allocation: Option<Allocation>,
}

impl Widget<Message, iced::Theme, iced::Renderer> for FlickerWidget {
    fn size(&self) -> Size<iced_core::Length> {
        Size::new(
            iced_core::Length::Fixed(self.window),
            iced_core::Length::Fixed(self.window),
        )
    }

    fn tag(&self) -> Tag {
        Tag::of::<FlickerState>()
    }

    fn state(&self) -> State {
        State::new(FlickerState {
            handle: None,
            allocation: None,
        })
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, _limits: &Limits) -> Node {
        Node::new(Size::new(self.window, self.window))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: Cursor,
        renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<FlickerState>();
        let redraw = matches!(
            event,
            Event::Window(iced::window::Event::RedrawRequested(_))
        );
        // The first frame is rendered on any event; later frames on redraws.
        if !redraw && state.handle.is_some() {
            return;
        }
        if let Event::Window(iced::window::Event::RedrawRequested(now)) = event {
            shell.request_redraw_at(*now + TICK);
        }
        let phys = ((self.base * self.scale).round() as u32).max(1);
        let frame = {
            let mut player = self.player.borrow_mut();
            match player.render(phys, phys) {
                Ok(bytes) => bytes.to_vec(),
                Err(_) => return,
            }
        };
        let handle = image::Handle::from_rgba(phys, phys, frame);
        if let Ok(allocation) = renderer.load_image(&handle) {
            state.handle = Some(handle);
            state.allocation = Some(allocation);
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &Style,
        _layout: Layout<'_>,
        _cursor: Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<FlickerState>();
        let Some(handle) = state.handle.as_ref() else {
            return;
        };
        let center_x = self.window / 2.0;
        let center_y = self.window - self.base / 2.0;
        let bounds = Rectangle::new(
            Point::new(center_x - self.base / 2.0, center_y - self.base / 2.0),
            Size::new(self.base, self.base),
        );
        let node = Node::new(Size::new(self.base, self.base));
        let sprite_layout = Layout::with_offset(Vector::new(bounds.x, bounds.y), &node);
        image::draw(
            renderer,
            sprite_layout,
            handle,
            None,
            0.0.into(),
            ContentFit::Fill,
            FilterMethod::Linear,
            Rotation::Floating(Radians(0.0)),
            1.0,
            1.0,
        );
    }
}

impl<'a> From<FlickerWidget> for El<'a> {
    fn from(widget: FlickerWidget) -> Self {
        El::new(widget)
    }
}

/// Open the flicker window with the real Draky loaded and start capturing.
pub fn start(state: &mut App) -> iced::Task<Message> {
    let mut player = DotLottiePlayer::new();
    load_and_validate(&mut player, BUILTIN_LOTTIE).expect("the built-in Draky Lottie loads");
    let clip = ClipPlayer::new(player, false, 0x0044_5241_4B59);
    let player = Rc::new(RefCell::new(clip));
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

/// The flicker window's content: the widget over the shared player.
pub fn view(state: &App) -> crate::widgets::El<'_> {
    match state
        .snapshot
        .as_ref()
        .and_then(|run| run.flicker_lottie.as_ref())
    {
        Some(run) => FlickerWidget {
            player: run.player.clone(),
            base: SPRITE,
            window: WINDOW,
            scale: SCALE,
        }
        .into(),
        None => iced::widget::text("loading").into(),
    }
}

/// Drive the player to a representative pose of `state`: ask for it, then tick
/// past the crossfade and the one-shot intro so the captured frame is the
/// state's own motion, not a transition.
fn advance_to(player: &Rc<RefCell<ClipPlayer>>, state: AnimState) {
    let step = 1.0 / 60.0;
    let ticks = (POSE_STEP.as_secs_f32() / step).round() as usize;
    let mut player = player.borrow_mut();
    player.set_state(state);
    for _ in 0..ticks {
        player.tick(step);
    }
}

/// The window finished opening: capture the first state.
pub fn opened(state: &mut App) -> iced::Task<Message> {
    if let Some(run) = state.snapshot.as_ref().and_then(|r| r.flicker_lottie.as_ref()) {
        advance_to(&run.player, STATES[0]);
    }
    settle()
}

/// A capture arrived: check it, then advance to the next state.
pub fn shot(state: &mut App, screenshot: &Screenshot) -> iced::Task<Message> {
    let Some(run) = state.snapshot.as_ref().and_then(|r| r.flicker_lottie.as_ref()) else {
        return iced::Task::none();
    };
    let captured = STATES[run.captures.min(STATES.len() - 1)];
    let opaque = count_opaque(screenshot);
    if opaque < MIN_OPAQUE {
        eprintln!(
            "flicker-lottie: state {captured:?} drew {} opaque pixels, expected >= {} — the frame was blank",
            opaque, MIN_OPAQUE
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
    if run.captures >= STATES.len() {
        println!("flicker-lottie: all {} states drew content", STATES.len());
        std::process::exit(0);
    }
    advance_to(&run.player, STATES[run.captures]);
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
