//! Renders a Draky [`Pose`] as sprite frames.
//!
//! The 64 frame handles are the straight-alpha RGBA handles built once by
//! [`crate::overlay::sprite`]; an `Rgba` handle loads synchronously in the
//! renderer, so a pose change draws the new frame in the same frame (a
//! `from_bytes` handle is decoded on a worker and draws an empty frame until
//! it is ready — the blink).
//!
//! [`Pinned`] is a wrapper around a sprite element that calls
//! `renderer.load_image` for all 64 frames with the renderer of ITS window and
//! keeps the [`Allocation`]s in its widget state, so every texture of that
//! window stays pinned (the per-window image cache evicts images unused since
//! the last insertion). The uploads are spread over the first frames — the
//! current frame first — so no single frame stalls.
//!
//! The settings panes (Draky, About) use [`pose_sprite`] for their hero
//! preview; the overlay window uses the same component wrapped in [`Pinned`].

use iced_core::image::{Allocation, Handle};
use iced_core::image::Renderer as _;
use iced_core::layout::{Limits, Node};
use iced_core::mouse::{self, Cursor};
use iced_core::renderer::Style;
use iced_core::widget::tree::{State, Tag, Tree};
use iced_core::{Clipboard, Element, Event, Layout, Rectangle, Shell, Widget};
use iced::widget::{container, image};
use iced::{Background, Border, ContentFit, Padding};

use crate::app::Message;
use crate::overlay::anim::Pose;
use crate::overlay::sprite;
use crate::theme::Tokens;
use crate::widgets::El;

/// The handle for a `(row, col)` frame, clamped to the sheet.
pub fn frame_handle(frame: (u8, u8)) -> Handle {
    sprite::handle(frame.0, frame.1)
}

/// Render `pose` as a sprite of `base` logical pixels.
///
/// `sx`/`sy` stretch the frame (volume is preserved by the engine), `rot_deg`
/// rotates it, and `dx`/`dy` shift it. The frame shows at full opacity: a
/// crossfade would stack two half-transparent frames and let the background
/// through the body.
pub fn pose_sprite<'a>(pose: &Pose, base: f32) -> El<'a> {
    let width = base * pose.sx;
    let height = base * pose.sy;
    let rotation = pose.rot_deg.to_radians();

    let sprite = image(frame_handle(pose.frame))
        .width(width)
        .height(height)
        .content_fit(ContentFit::Fill)
        .rotation(rotation);

    offset(sprite.into(), pose.dx, pose.dy)
}

/// The hero-card frame shared by the Draky and About panes: the sprite centred
/// in a tinted, rounded box (`rounded-xl` with a 12% draky tint). Align, not
/// `center_x`/`center_y`, which would overwrite the fixed box with `Fill`.
pub fn hero_frame<'a>(
    tokens: &'a Tokens,
    pose: &Pose,
    sprite_size: f32,
    box_size: f32,
) -> El<'a> {
    // The sprite is wrapped in `Pinned` so this window's image cache keeps all
    // 64 frames pinned (the preview animates through them).
    let sprite = Pinned::new(pose_sprite(pose, sprite_size), pose.frame);
    container(sprite)
        .width(box_size)
        .height(box_size)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| iced::widget::container::Style {
            background: Some(Background::Color(
                tokens.palette.tint(tokens.palette.draky, 0.12),
            )),
            border: Border {
                radius: 14.0.into(),
                ..Border::default()
            },
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// A Lottie frame for the hero card (step 8-3): the rendered frame centred in
/// the same tinted, rounded box as the sprite hero frame.
pub fn lottie_hero_frame<'a>(
    tokens: &'a Tokens,
    frame: &(Vec<u8>, u32, u32),
    sprite_size: f32,
    box_size: f32,
) -> El<'a> {
    let (bytes, w, h) = frame;
    let handle = iced::widget::image::Handle::from_rgba(*w, *h, bytes.clone());
    let img = image(handle)
        .width(sprite_size)
        .height(sprite_size)
        .content_fit(ContentFit::Fill);
    container(img)
        .width(box_size)
        .height(box_size)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| iced::widget::container::Style {
            background: Some(Background::Color(
                tokens.palette.tint(tokens.palette.draky, 0.12),
            )),
            border: Border {
                radius: 14.0.into(),
                ..Border::default()
            },
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// Shift a sprite by `(dx, dy)` px.
///
/// The parent centres the returned container, so asymmetric padding moves the
/// sprite's centre by `(dx, dy)` without resizing the layout slot. The offset
/// is applied at full precision: a half-pixel threshold made `dx` jump when
/// the breathing crossed it.
fn offset<'a>(sprite: El<'a>, dx: f32, dy: f32) -> El<'a> {
    container(sprite)
        .padding(Padding {
            top: dy.max(0.0) * 2.0,
            bottom: (-dy).max(0.0) * 2.0,
            left: dx.max(0.0) * 2.0,
            right: (-dx).max(0.0) * 2.0,
        })
        .into()
}

/// How many frame uploads one widget update performs after the first.
///
/// A 512x512 RGBA upload is a few milliseconds; batching keeps the first
/// frames smooth while the whole sheet is pinned within a handful of updates.
const UPLOAD_BATCH: usize = 8;

/// The wrapper's widget state: the pinned allocations and the upload cursor.
struct PinState {
    allocations: Vec<Option<Allocation>>,
    cursor: usize,
}

/// A wrapper that pins every sprite frame of its window in GPU memory.
///
/// The iced image cache is per window and evicts images unused since the last
/// insertion, so a pose change to a frame that was not drawn recently drew an
/// empty frame. Holding an [`Allocation`] for a handle keeps its texture
/// alive; this wrapper loads all 64 frames with the renderer of the window it
/// lives in and keeps the allocations in its widget state.
pub struct Pinned<'a> {
    content: El<'a>,
    /// The frame to upload first, so the sprite is visible immediately.
    first: (u8, u8),
}

impl<'a> Pinned<'a> {
    /// Wrap `content` (a sprite element), uploading `first` before the rest.
    pub fn new(content: El<'a>, first: (u8, u8)) -> Self {
        Self { content, first }
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Pinned<'_> {
    fn size(&self) -> iced_core::Size<iced_core::Length> {
        self.content.as_widget().size()
    }

    fn tag(&self) -> Tag {
        Tag::of::<PinState>()
    }

    fn state(&self) -> State {
        State::new(PinState {
            allocations: vec![None; 64],
            cursor: 0,
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.content]);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &Limits) -> Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &Style,
        layout: Layout<'_>,
        cursor: Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<PinState>();
        if state.allocations.iter().any(|slot| slot.is_none()) {
            // The current frame first, so the sprite is visible at once, then
            // the rest in batches so no single update stalls.
            let first = usize::from(self.first.0) * 8 + usize::from(self.first.1);
            upload(renderer, state, first);
            let start = state.cursor;
            while state.cursor < state.allocations.len()
                && state.cursor.saturating_sub(start) < UPLOAD_BATCH
            {
                let before = state.cursor;
                upload(renderer, state, state.cursor);
                if state.cursor == before {
                    break;
                }
            }
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }
}

/// Load the allocation for frame `index` if it is not pinned yet.
fn upload(renderer: &iced::Renderer, state: &mut PinState, index: usize) {
    if index >= state.allocations.len() || state.allocations[index].is_some() {
        return;
    }
    // A frame that fails to load is skipped; the cursor moves on so a single
    // bad frame cannot stall the rest.
    if let Ok(allocation) = renderer.load_image(&sprite::handles()[index]) {
        state.allocations[index] = Some(allocation);
    }
    state.cursor = state.cursor.max(index + 1);
}

impl<'a> From<Pinned<'a>> for El<'a> {
    fn from(widget: Pinned<'a>) -> Self {
        Element::new(widget)
    }
}