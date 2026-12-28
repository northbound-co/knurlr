//! The Northbound look for desktop apps: dark raised decks, recessed wells, glowing sunset colors.
//! Colors and type come from Loop Roll. Knobs stay in the audio plugins: here you type, pick and slide. Nothing in here knows about Knurlr.

use gpui_kit::{prelude::*, *};
use image::{Frame, RgbaImage};
use std::{borrow::Cow, sync::Arc};

pub const BG_TOP: u32 = 0x121314;
pub const BG_BOTTOM: u32 = 0x0B0C0D;
pub const SCREEN: u32 = 0x060607;
pub const DECK_TOP: u32 = 0x18191B;
pub const DECK_BOTTOM: u32 = 0x121314;
pub const CAP_HIGH: u32 = 0x36373B;
pub const CAP_LOW: u32 = 0x121314;
pub const TRACK: u32 = 0x0B0C0D;
pub const SEGMENT_TOP: u32 = 0x323337;
pub const SEGMENT_BOTTOM: u32 = 0x26272A;
pub const TEXT: u32 = 0xE7E7EA;
pub const MUTED: u32 = 0x9A9BA2;
pub const DIM: u32 = 0x74757C;
pub const AMBER: u32 = 0xFFB23E;
pub const ORANGE: u32 = 0xFF6A2B;
pub const PINK: u32 = 0xFF4FB8;
pub const VIOLET: u32 = 0x7B4DFF;
pub const MINT: u32 = 0x2FBFA3;
/// Halfway from orange to pink. For when something's wrong.
pub const CORAL: u32 = 0xFF5C71;

/// Labels, buttons and sentences.
pub const SANS: &str = "Space Grotesk";
/// Numbers and readouts.
pub const READOUT: &str = "Bebas Neue";

pub fn load_fonts(cx: &App) -> anyhow::Result<()> {
    cx.text_system().add_fonts(vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/SpaceGrotesk-Medium.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/SpaceGrotesk-Bold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/BebasNeue-Regular.ttf").as_slice()),
    ])
}

fn see_through(color: u32, alpha: f32) -> Hsla {
    Hsla::from(rgb(color)).opacity(alpha)
}

fn shadow(down: f32, blur: f32, alpha: f32, inset: bool) -> BoxShadow {
    BoxShadow {
        color: see_through(0x000000, alpha),
        offset: point(px(0.), px(down)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset,
    }
}

/// Spaced out capitals.
pub fn tracked(text: &str, size: f32, gap: f32) -> Div {
    div()
        .flex()
        .flex_none()
        .font_family(SANS)
        .text_size(px(size))
        .line_height(relative(1.3))
        .children(text.to_uppercase().split(' ').map(|word| {
            div().flex().gap(px(gap)).pr(px(size * 0.45)).children(
                word.chars()
                    .map(|letter| letter.to_string())
                    .collect::<Vec<_>>(),
            )
        }))
}

pub fn label(text: &str) -> Div {
    tracked(text, 10.5, 1.3).text_color(rgb(MUTED))
}

pub fn readout(text: impl Into<SharedString>, size: f32) -> Div {
    div()
        .font_family(READOUT)
        .text_size(px(size))
        .line_height(relative(1.15))
        .child(SharedString::from(text.into().to_uppercase()))
}

/// A raised panel.
pub fn deck() -> Div {
    div()
        .rounded(px(16.))
        .bg(linear_gradient(
            180.,
            linear_color_stop(rgb(DECK_TOP), 0.),
            linear_color_stop(rgb(DECK_BOTTOM), 1.),
        ))
        .border_t_1()
        .border_color(see_through(0xFFFFFF, 0.05))
        .shadow(vec![shadow(10., 24., 0.5, false)])
}

/// The recessed screen that shows what you're working on.
pub fn screen() -> Div {
    div()
        .rounded(px(14.))
        .bg(rgb(SCREEN))
        .shadow(vec![shadow(2., 8., 0.8, true)])
}

/// A row of options where one is always on.
pub fn segmented(
    id: impl Into<SharedString>,
    options: &[SharedString],
    chosen: usize,
    text: f32,
    pick: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    let id = id.into();
    let pick = Arc::new(pick);
    div()
        .flex()
        .w_full()
        .h(px(36.))
        .p(px(3.))
        .rounded(px(9.))
        .bg(rgb(TRACK))
        .shadow(vec![shadow(1., 5., 0.55, true)])
        .font_family(SANS)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(text))
        .children(options.iter().enumerate().map(|(index, option)| {
            let pick = pick.clone();
            div()
                .id(SharedString::from(format!("{id}-{index}")))
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(7.))
                .cursor_pointer()
                .map(|cell| {
                    if index == chosen {
                        cell.text_color(rgb(TEXT))
                            .bg(linear_gradient(
                                180.,
                                linear_color_stop(rgb(SEGMENT_TOP), 0.),
                                linear_color_stop(rgb(SEGMENT_BOTTOM), 1.),
                            ))
                            .shadow(vec![shadow(2., 4., 0.55, false)])
                    } else {
                        cell.text_color(rgb(MUTED))
                            .hover(|cell| cell.text_color(rgb(TEXT)))
                    }
                })
                .on_click(move |_, window, cx| pick(index, window, cx))
                .child(option.clone())
        }))
}

/// A little light with a word next to it.
pub fn light(text: &str, color: u32, on: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_color(rgb(color))
        .child(div().size(px(7.)).rounded_full().map(|dot| {
            if on {
                dot.bg(rgb(color))
            } else {
                dot.border_1().border_color(rgb(color))
            }
        }))
        .child(readout(text.to_owned(), 15.))
}

/// A line with a dot on it. `place` runs from 0 to 1.
pub fn slider(place: f32) -> Div {
    let color = sunset(place);
    let color = rgb(color
        .iter()
        .fold(0, |all, part| (all << 8) | (part * 255.0).round() as u32));
    div()
        .relative()
        .h(px(36.))
        .mx(px(9.))
        .child(
            div()
                .absolute()
                .top(px(15.))
                .left(px(-9.))
                .right(px(-9.))
                .h(px(6.))
                .rounded_full()
                .bg(rgb(TRACK))
                .shadow(vec![shadow(1., 3., 0.55, true)]),
        )
        .child(
            div()
                .absolute()
                .top(px(16.))
                .left(px(-8.))
                .w(relative(place))
                .h(px(4.))
                .rounded_full()
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(rgb(AMBER), 0.),
                    linear_color_stop(color, 1.),
                )),
        )
        .child(
            div().absolute().top(px(9.)).left(relative(place)).child(
                div()
                    .ml(px(-9.))
                    .size(px(18.))
                    .rounded_full()
                    .bg(Hsla::from(color).opacity(0.28))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(px(10.)).rounded_full().bg(color)),
            ),
        )
}

/// The recessed box a value sits in.
pub fn well() -> Div {
    div()
        .flex()
        .items_center()
        .h(px(36.))
        .rounded(px(9.))
        .bg(rgb(TRACK))
        .shadow(vec![shadow(1., 5., 0.55, true)])
}

/// A list that drops down over everything else.
pub fn menu() -> Div {
    div()
        .p(px(5.))
        .rounded(px(11.))
        .bg(rgb(DECK_TOP))
        .border_1()
        .border_color(see_through(0xFFFFFF, 0.07))
        .shadow(vec![shadow(10., 28., 0.7, false)])
}

// The main button is painted dot by dot, because its outline runs through four colors.

/// Room around the main button for its glow.
const GLOW: f32 = 16.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Glowing {
    pub hot: bool,
    pub over: bool,
    pub down: bool,
}

/// The painted main button, kept until it changes.
#[derive(Default)]
pub struct Painted(Option<(Glowing, (usize, usize), Arc<RenderImage>)>);

impl Painted {
    /// Draws the button behind whatever sits in `bounds`.
    pub fn paint(
        &mut self,
        state: Glowing,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let bounds = bounds.dilate(px(GLOW));
        let scale = window.scale_factor();
        let dots = |length: Pixels| (f32::from(length) * scale).round().max(1.) as usize;
        let size = (dots(bounds.size.width), dots(bounds.size.height));
        let known = self
            .0
            .as_ref()
            .filter(|(old, wide, _)| *old == state && *wide == size);
        let image = match known {
            Some((_, _, image)) => image.clone(),
            None => {
                let pixels = draw_button(state, size, scale);
                let Some(pixels) = RgbaImage::from_raw(size.0 as u32, size.1 as u32, pixels) else {
                    return;
                };
                let image = Arc::new(RenderImage::new(smallvec::smallvec![Frame::new(pixels)]));
                if let Some((_, _, old)) = self.0.replace((state, size, image.clone())) {
                    cx.drop_image(old, Some(window));
                }
                image
            }
        };
        window
            .paint_image(bounds, bounds, Corners::default(), image, 0, false)
            .ok();
    }
}

type Rgb = [f32; 3];

fn split(color: u32) -> Rgb {
    [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.0)
}

fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Amber, orange, pink, violet. 0 to 1.
fn sunset(t: f32) -> Rgb {
    let stops = [AMBER, ORANGE, PINK, VIOLET];
    let t = t.clamp(0.0, 1.0) * 3.0;
    let i = (t as usize).min(2);
    blend(split(stops[i]), split(stops[i + 1]), t - i as f32)
}

/// Blue, green, red, alpha.
fn draw_button(state: Glowing, (wide, tall): (usize, usize), scale: f32) -> Vec<u8> {
    const ROUND: f32 = 12.0;
    let Glowing { hot, over, down } = state;
    let (half_x, half_y) = (wide as f32 / scale / 2.0, tall as f32 / scale / 2.0);
    let (box_x, box_y) = (half_x - GLOW, half_y - GLOW);
    let solid = |distance: f32| (0.5 - distance * scale).clamp(0.0, 1.0);
    let mut out = vec![0u8; wide * tall * 4];
    for (index, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = ((index % wide) as f32 + 0.5) / scale - half_x;
        let y = ((index / wide) as f32 + 0.5) / scale - half_y;
        let (side, end) = (x.abs() - (box_x - ROUND), y.abs() - (box_y - ROUND));
        let away = side.max(0.0).hypot(end.max(0.0)) + side.max(end).min(0.0) - ROUND;
        let along = sunset((x / box_x + 1.0) / 2.0);

        // Layers, from the back: glow or shadow, the face, its tint, the outline.
        let (mut color, mut alpha) = ([0.0f32; 3], 0.0f32);
        let mut lay = |top: Rgb, much: f32| {
            for (mine, new) in color.iter_mut().zip(top) {
                *mine = *mine * (1.0 - much) + new * much;
            }
            alpha = alpha * (1.0 - much) + much;
        };
        if hot {
            let reach = if over { 7.0 } else { 6.0 };
            let fade = (1.0 - away.max(0.0) / GLOW).clamp(0.0, 1.0);
            let glow = (-(away.max(0.0) / reach).powi(2)).exp() * fade;
            lay(
                along,
                glow * if down {
                    0.18
                } else if over {
                    0.42
                } else {
                    0.3
                },
            );
        }
        let face = solid(away);
        let height = (y / box_y + 1.0) / 2.0;
        lay(
            blend(
                split(CAP_HIGH),
                split(CAP_LOW),
                if down { 0.55 + height * 0.45 } else { height },
            ),
            face,
        );
        if hot {
            lay(
                along,
                face * if down {
                    0.16
                } else if over {
                    0.34
                } else {
                    0.2
                },
            );
        }
        let line = solid((away + 1.0).abs() - 1.0);
        if hot {
            lay(along, line);
        } else {
            let gray = along.iter().sum::<f32>() / 3.0;
            lay(blend([gray; 3], along, 0.35), 0.3 * line);
        }
        if alpha > 0.0 {
            let byte = |i: usize| (color[i] / alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            *pixel = [byte(2), byte(1), byte(0), (alpha * 255.0).round() as u8];
        }
    }
    out
}
