//! The overlay's Lottie display widget (step 8-2).
//!
//! This is the image-path display: on each `RedrawRequested` it advances the
//! animation clock, renders the frame at the sprite's **physical** pixel size
//! (`base * scale`) through the [`DrakyPlayer`], wraps the straight-alpha RGBA
//! bytes in a [`image::Handle::from_rgba`] and loads it with the window's
//! renderer. An `Rgba` handle uploads synchronously (8-1), so the new frame is
//! drawn in the same frame instead of an empty one — that is what stops the
//! blink. The [`Allocation`] is kept in the widget state so the per-window image
//! cache cannot evict the frame that is on screen; the previous frame's
//! allocation is dropped on the next render, so the cache stays at ~2 entries
//! instead of growing one handle per frame.
//!
//! The widget drives its own clock (like [`crate::overlay::sprite_widget::SpriteWidget`])
//! so the animation never goes through an application message, which would
//! rebuild every window. Step 8-3 swaps the sprite for this widget in the
//! overlay view and feeds it the real animation clock.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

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
use crate::overlay::lottie::dotlottie::DotLottiePlayer;
use crate::overlay::lottie::DrakyPlayer;
use crate::widgets::El;

/// The overlay's Lottie: animation clock, texture upload and drawing.
pub struct LottieWidget {
    player: Rc<RefCell<DotLottiePlayer>>,
    /// The sprite's logical size in the window.
    base: f32,
    /// The window's logical size.
    window: f32,
    /// The display's scale factor; the frame is rendered at `base * scale`
    /// physical pixels so it is not upscaled by the renderer.
    scale: f32,
    /// The clock step between frames.
    tick: Duration,
}

/// The widget state: the current frame's handle, its pin and the clock.
struct LottieState {
    handle: Option<image::Handle>,
    /// Keeps the on-screen frame in the per-window image cache.
    allocation: Option<Allocation>,
    /// Seconds since the animation started (loops over the duration).
    elapsed: f32,
}

impl LottieWidget {
    /// A widget for the overlay window of `base` px in a `window` px box,
    /// rendering `player` at `scale` physical pixels per logical pixel.
    pub fn new(
        player: &Rc<RefCell<DotLottiePlayer>>,
        base: f32,
        window: f32,
        scale: f32,
        tick: Duration,
    ) -> Self {
        Self {
            player: player.clone(),
            base,
            window,
            scale,
            tick,
        }
    }

    /// Renders the current frame and uploads it, returning the new handle.
    /// Returns `None` when the player has no animation or the render fails;
    /// the caller keeps the previous frame in that case.
    fn render_frame(
        &self,
        state: &mut LottieState,
        renderer: &iced::Renderer,
    ) -> Option<()> {
        let phys = ((self.base * self.scale).round() as u32).max(1);
        let time = {
            let player = self.player.borrow();
            let duration = player.duration();
            if duration <= 0.0 {
                return None;
            }
            state.elapsed.rem_euclid(duration)
        };
        let bytes = {
            let mut player = self.player.borrow_mut();
            match player.render(time, phys, phys) {
                Ok(bytes) => bytes.to_vec(),
                Err(_) => return None,
            }
        };
        let handle = image::Handle::from_rgba(phys, phys, bytes);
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
            elapsed: 0.0,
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
        // The first frame is rendered on any event so the initial draw is not
        // empty; later frames only on redraws.
        if redraw.is_none() && state.handle.is_some() {
            return;
        }
        if let Some(now) = redraw {
            state.elapsed += self.tick.as_secs_f32();
            shell.request_redraw_at(now + self.tick);
        }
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
        // Bottom-anchored and centred, like the overlay sprite.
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

impl<'a> From<LottieWidget> for El<'a> {
    fn from(widget: LottieWidget) -> Self {
        El::new(widget)
    }
}