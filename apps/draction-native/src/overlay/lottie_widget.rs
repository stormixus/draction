//! The overlay window's Lottie widget (step 8-3).
//!
//! The Smooth-style counterpart of [`crate::overlay::sprite_widget::SpriteWidget`]:
//! it drives the shared [`Overlay`] clock on each `RedrawRequested` (so the idle
//! tick never goes through an application message), then renders the
//! marker-driven [`ClipPlayer`](crate::overlay::lottie::anim::ClipPlayer) frame
//! at the sprite's physical pixel size and draws it bottom-anchored, exactly
//! where the sprite frame would go. The glow, sleep float, progress ring and
//! toast layers are drawn by the overlay view on top, unchanged.
//!
//! Like the sprite widget it publishes [`Message::OverlayViewRefresh`] only when
//! a view-affecting behavior transition happens (toast shown/expired, drop
//! phase changed), not on every animation frame.

use std::cell::RefCell;
use std::rc::Rc;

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

use crate::app::Message;
use crate::overlay::Overlay;
use crate::widgets::El;

/// The overlay's Lottie display: clock, frame upload and drawing.
pub struct LottieWidget {
    overlay: Rc<RefCell<Overlay>>,
    /// The sprite base size in logical pixels.
    base: f32,
    /// The window size in logical pixels.
    window: f32,
    /// The display scale factor; frames render at `base * scale` physical px.
    scale: f32,
    /// `reduce_motion`: a still frame per state, no clock, no redraws.
    reduce_motion: bool,
}

/// The widget state: the current frame's handle and its pin.
struct LottieState {
    handle: Option<image::Handle>,
    /// Keeps the on-screen frame in the per-window image cache.
    allocation: Option<Allocation>,
    /// The whole-frame transform (hover anticipation) the last frame was drawn
    /// with, `(sx, sy)`.
    transform: (f32, f32),
    /// The player state the still frame was rendered for (`reduce_motion`).
    last_state: Option<crate::overlay::anim::State>,
}

impl LottieWidget {
    /// A widget for the overlay window of `overlay`, sprite `base` px in a
    /// `window` px box at `scale` physical pixels per logical pixel.
    pub fn new(
        overlay: &Rc<RefCell<Overlay>>,
        base: f32,
        window: f32,
        scale: f32,
        reduce_motion: bool,
    ) -> Self {
        Self {
            overlay: overlay.clone(),
            base,
            window,
            scale,
            reduce_motion,
        }
    }

    /// Render the current Lottie frame and upload it, returning the new handle.
    fn render_frame(&self, state: &mut LottieState, renderer: &iced::Renderer) -> Option<()> {
        let phys = ((self.base * self.scale).round() as u32).max(1);
        let frame = {
            let mut overlay = self.overlay.borrow_mut();
            let player = overlay.lottie.as_mut()?;
            player.render(phys, phys).ok()?.to_vec()
        };
        let handle = image::Handle::from_rgba(phys, phys, frame);
        // An Rgba handle loads synchronously: the frame is on screen this frame.
        let allocation = renderer.load_image(&handle).ok()?;
        state.handle = Some(handle);
        state.allocation = Some(allocation);
        Some(())
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for LottieWidget {
    fn size(&self) -> Size<iced_core::Length> {
        Size::new(
            iced_core::Length::Fixed(self.window),
            iced_core::Length::Fixed(self.window),
        )
    }

    fn tag(&self) -> Tag {
        Tag::of::<LottieState>()
    }

    fn state(&self) -> State {
        State::new(LottieState {
            handle: None,
            allocation: None,
            transform: (1.0, 1.0),
            last_state: None,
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
        let state = tree.state.downcast_mut::<LottieState>();
        let redraw = match event {
            Event::Window(iced::window::Event::RedrawRequested(now)) => Some(*now),
            _ => None,
        };

        if self.reduce_motion {
            // Still frame: sync the player's state with the animator and
            // re-render only when it changed. No clock, no periodic redraw —
            // the state changes arrive as window messages, which rebuild the
            // view and reach this `update`.
            let changed = {
                let mut overlay = self.overlay.borrow_mut();
                overlay.sync_lottie_state();
                let current = overlay.lottie.as_ref().map(|p| p.state());
                current != state.last_state || state.handle.is_none()
            };
            if changed {
                self.render_frame(state, renderer);
                state.last_state = {
                    self.overlay.borrow().lottie.as_ref().map(|p| p.state())
                };
            }
            return;
        }

        // The first frame is rendered on any event so the initial draw is not
        // empty; later frames only on redraws.
        if redraw.is_none() && state.handle.is_some() {
            return;
        }

        if let Some(now) = redraw {
            // Advance the animation and the drop behavior on this window's clock.
            let (toast_before, phase_before) = {
                let overlay = self.overlay.borrow();
                (overlay.toast.is_some(), overlay.flow.phase())
            };
            self.overlay.borrow_mut().tick();
            self.overlay.borrow_mut().check_sleep();
            let (toast_after, phase_after) = {
                let overlay = self.overlay.borrow();
                (overlay.toast.is_some(), overlay.flow.phase())
            };
            if toast_before != toast_after || phase_before != phase_after {
                shell.publish(Message::OverlayViewRefresh);
            }
            let interval = self.overlay.borrow().tick_interval();
            shell.request_redraw_at(now + interval);
        }

        // The hover anticipation transform, read once per frame for `draw`.
        state.transform = self
            .overlay
            .borrow()
            .lottie
            .as_ref()
            .map(|p| p.transform())
            .unwrap_or((1.0, 1.0));
        self.render_frame(state, renderer);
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
        let state = tree.state.downcast_ref::<LottieState>();
        let Some(handle) = state.handle.as_ref() else {
            return;
        };
        // Bottom-anchored and centred, like the overlay sprite. The hover
        // anticipation scales the frame about the feet (`sy`), so the bottom
        // stays planted while the body crouches and rebounds.
        let (sx, sy) = state.transform;
        let width = self.base * sx;
        let height = self.base * sy;
        let center_x = self.window / 2.0;
        let center_y = self.window - height / 2.0;
        let bounds = Rectangle::new(
            Point::new(center_x - width / 2.0, center_y - height / 2.0),
            Size::new(width, height),
        );
        let node = Node::new(Size::new(width, height));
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

impl<'a> From<LottieWidget> for El<'a> {
    fn from(widget: LottieWidget) -> Self {
        El::new(widget)
    }
}
