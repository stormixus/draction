//! The overlay window's sprite widget: it drives the animation clock and
//! draws the sprite, so the idle tick never goes through an application
//! message (which would rebuild every window, main included).
//!
//! On each `RedrawRequested` it advances the shared [`Overlay`] (animation and
//! drop behavior), stores the resulting [`Pose`] in its widget state, asks for
//! the next redraw at the overlay's tick interval via
//! `shell.request_redraw_at`, and publishes a refresh message only when a
//! view-affecting behavior transition happened (the outcome toast appearing or
//! expiring, the drop phase changing) — those are rare, so the main window is
//! rebuilt on them but not on every animation frame.
//!
//! It also pins every sprite frame of its window (see
//! [`crate::widgets::draction_sprite::Pinned`]) so no pose change draws an
//! empty frame, and draws the sprite bottom-anchored with the pose's squash,
//! rotation and offset.

use std::cell::RefCell;
use std::rc::Rc;

use iced_core::image::{Allocation, Renderer as _};
use iced_core::layout::{Limits, Node};
use iced_core::mouse::Cursor;
use iced_core::renderer::Style;
use iced_core::widget::tree::{State, Tag, Tree};
use iced_core::{
    Clipboard, ContentFit, Event, Layout, Point, Rectangle, Rotation, Radians, Shell, Size,
    Vector, Widget,
};
use iced::widget::image::{self, FilterMethod};

use crate::app::Message;
use crate::overlay::anim::Pose;
use crate::overlay::Overlay;
use crate::widgets::El;

/// How many frame uploads one update performs after the first.
const UPLOAD_BATCH: usize = 8;

/// The widget state: the last pose, the pinned allocations and the cursor.
struct SpriteState {
    pose: Pose,
    allocations: Vec<Option<Allocation>>,
    cursor: usize,
}

/// The overlay's sprite: animation clock, texture pinning and drawing.
pub struct SpriteWidget {
    overlay: Rc<RefCell<Overlay>>,
    /// The sprite base size in logical pixels.
    base: f32,
    /// The window size in logical pixels.
    window: f32,
    /// `reduce_motion`: a static key frame, no clock, no redraws.
    reduce_motion: bool,
    /// The pose the widget starts from (the overlay's current pose).
    initial_pose: Pose,
}

impl SpriteWidget {
    /// A widget for the overlay window of `overlay`, sprite `base` px in a
    /// `window` px box.
    pub fn new(
        overlay: &Rc<RefCell<Overlay>>,
        base: f32,
        window: f32,
        reduce_motion: bool,
    ) -> Self {
        Self {
            overlay: overlay.clone(),
            base,
            window,
            reduce_motion,
            initial_pose: overlay.borrow().display_pose(reduce_motion),
        }
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for SpriteWidget {
    fn size(&self) -> Size<iced_core::Length> {
        Size::new(
            iced_core::Length::Fixed(self.window),
            iced_core::Length::Fixed(self.window),
        )
    }

    fn tag(&self) -> Tag {
        Tag::of::<SpriteState>()
    }

    fn state(&self) -> State {
        State::new(SpriteState {
            pose: self.initial_pose,
            allocations: vec![None; 64],
            cursor: 0,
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
        let state = tree.state.downcast_mut::<SpriteState>();
        // Pin the frames of this window: the current frame first, then the
        // rest in batches so no single update stalls.
        let first = usize::from(state.pose.frame.0) * 8 + usize::from(state.pose.frame.1);
        pin_frames(renderer, state, first);
        if self.reduce_motion {
            return;
        }
        let now = match event {
            Event::Window(iced::window::Event::RedrawRequested(now)) => *now,
            _ => return,
        };

        // Advance the animation and the drop behavior on this window's clock.
        let (toast_before, phase_before) = {
            let overlay = self.overlay.borrow();
            (overlay.toast.is_some(), overlay.flow.phase())
        };
        self.overlay.borrow_mut().tick();
        self.overlay.borrow_mut().check_sleep();
        let pose = self.overlay.borrow().display_pose(false);
        let interval = self.overlay.borrow().tick_interval();
        state.pose = pose;

        // A view-affecting behavior transition (toast shown/expired, phase
        // changed) needs the view rebuilt; the animation itself does not.
        let (toast_after, phase_after) = {
            let overlay = self.overlay.borrow();
            (overlay.toast.is_some(), overlay.flow.phase())
        };
        if toast_before != toast_after || phase_before != phase_after {
            shell.publish(Message::OverlayViewRefresh);
        }

        shell.request_redraw_at(now + interval);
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
        let state = tree.state.downcast_ref::<SpriteState>();
        let pose = state.pose;
        let width = self.base * pose.sx;
        let height = self.base * pose.sy;
        let rotation = pose.rot_deg.to_radians();
        let rotated_w = width * rotation.cos().abs() + height * rotation.sin().abs();
        let rotated_h = width * rotation.sin().abs() + height * rotation.cos().abs();
        // Bottom-anchored: the feet stay planted, `dy` lifts the sprite.
        let center_x = self.window / 2.0 + pose.dx;
        let center_y = self.window - rotated_h / 2.0 + pose.dy;
        let bounds = Rectangle::new(
            Point::new(center_x - rotated_w / 2.0, center_y - rotated_h / 2.0),
            Size::new(rotated_w, rotated_h),
        );
        let node = Node::new(Size::new(rotated_w, rotated_h));
        let sprite_layout = Layout::with_offset(Vector::new(bounds.x, bounds.y), &node);
        image::draw(
            renderer,
            sprite_layout,
            &crate::overlay::sprite::handle(pose.frame.0, pose.frame.1),
            None,
            0.0.into(),
            ContentFit::Fill,
            FilterMethod::Linear,
            Rotation::Floating(Radians(rotation)),
            1.0,
            1.0,
        );
    }
}

/// Load the allocations for all 64 frames: `first` before the rest, then the
/// remainder in batches so no single update stalls.
fn pin_frames(renderer: &iced::Renderer, state: &mut SpriteState, first: usize) {
    if state.allocations.iter().all(|slot| slot.is_some()) {
        return;
    }
    if let Ok(allocation) = renderer.load_image(&crate::overlay::sprite::handles()[first]) {
        state.allocations[first] = Some(allocation);
    }
    state.cursor = state.cursor.max(first + 1);
    let start = state.cursor;
    while state.cursor < state.allocations.len()
        && state.cursor.saturating_sub(start) < UPLOAD_BATCH
    {
        let index = state.cursor;
        if let Ok(allocation) =
            renderer.load_image(&crate::overlay::sprite::handles()[index])
        {
            state.allocations[index] = Some(allocation);
        }
        state.cursor += 1;
    }
}

impl<'a> From<SpriteWidget> for El<'a> {
    fn from(widget: SpriteWidget) -> Self {
        El::new(widget)
    }
}