//! The Northbound look for desktop apps: dark raised decks, recessed wells, glowing sunset arcs.
//! Colors, type and shapes come from Loop Roll. Nothing in here knows about Knurlr.

use gpui_kit::{prelude::*, *};
use image::{Frame, RgbaImage};
use std::{borrow::Cow, collections::HashMap, f32::consts::PI, sync::Arc};

pub const BG_TOP: u32 = 0x121314;
pub const BG_BOTTOM: u32 = 0x0B0C0D;
pub const SCREEN: u32 = 0x060607;
pub const DECK_TOP: u32 = 0x18191B;
pub const DECK_BOTTOM: u32 = 0x121314;
pub const CAP_HIGH: u32 = 0x36373B;
pub const CAP_MIDDLE: u32 = 0x1E1F21;
pub const CAP_LOW: u32 = 0x121314;
pub const TRACK: u32 = 0x0B0C0D;
pub const SEGMENT_TOP: u32 = 0x323337;
pub const SEGMENT_BOTTOM: u32 = 0x26272A;
pub const ARC_TRACK: u32 = 0x08090A;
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

// Knobs and rings are painted dot by dot, because their gradients run around a circle.

#[derive(Clone, Copy, PartialEq)]
pub enum Dial {
    /// A big sunset knob. 0 to 1.
    Big(f32),
    /// A small mint knob. 0 to 1.
    Small(f32),
    /// The main button.
    Ring { hot: bool, over: bool, down: bool },
}

/// Painted dials, kept until they change.
#[derive(Default)]
pub struct Dials(HashMap<SharedString, (Dial, usize, Arc<RenderImage>)>);

impl Dials {
    pub fn paint(
        &mut self,
        id: &SharedString,
        dial: Dial,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let scale = window.scale_factor();
        let size = (f32::from(bounds.size.width) * scale).round().max(1.) as usize;
        let known = self
            .0
            .get(id)
            .filter(|(old, wide, _)| *old == dial && *wide == size);
        let image = match known {
            Some((_, _, image)) => image.clone(),
            None => {
                let pixels = draw_dial(dial, size, scale);
                let Some(pixels) = RgbaImage::from_raw(size as u32, size as u32, pixels) else {
                    return;
                };
                let image = Arc::new(RenderImage::new(smallvec::smallvec![Frame::new(pixels)]));
                if let Some((_, _, old)) = self.0.insert(id.clone(), (dial, size, image.clone())) {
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

fn steps(stops: &[(f32, u32)], t: f32) -> Rgb {
    for pair in stops.windows(2) {
        let ((from, a), (to, b)) = (pair[0], pair[1]);
        if t <= to {
            return blend(split(a), split(b), (t - from) / (to - from));
        }
    }
    split(stops[stops.len() - 1].1)
}

/// Amber, orange, pink, violet and back around.
fn sunset_loop(t: f32) -> Rgb {
    let stops = [
        (0.0, AMBER),
        (0.25, ORANGE),
        (0.5, PINK),
        (0.75, VIOLET),
        (1.0, AMBER),
    ];
    steps(&stops, t.rem_euclid(1.0))
}

/// One dot of a picture, built up in layers.
struct Dot {
    color: Rgb,
    alpha: f32,
}

impl Dot {
    fn over(&mut self, color: Rgb, alpha: f32) {
        let alpha = alpha.clamp(0.0, 1.0);
        for (mine, new) in self.color.iter_mut().zip(color) {
            *mine = *mine * (1.0 - alpha) + new * alpha;
        }
        self.alpha = self.alpha * (1.0 - alpha) + alpha;
    }

    /// A round, shaded knob cap in the middle, with its shadow.
    fn cap(&mut self, x: f32, y: f32, r: f32, shadow: f32, solid: impl Fn(f32) -> f32) {
        let away = x.hypot(y - shadow * 0.5) - r;
        let dark = 1.0 - ((away + shadow) / (2.0 * shadow)).clamp(0.0, 1.0);
        self.over([0.0; 3], 0.7 * dark * dark * (3.0 - 2.0 * dark));
        let inside = solid(x.hypot(y) - r);
        let far = (x + r * 0.25).hypot(y + r * 0.45) / (r * 0.85f32.hypot(1.45));
        let body = steps(&[(0.0, CAP_HIGH), (0.55, CAP_MIDDLE), (1.0, CAP_LOW)], far);
        self.over(body, inside);
        self.over([0.0; 3], inside * 0.35 * (y / r).clamp(0.0, 1.0));
        if x.atan2(-y).abs() < 2.2 {
            self.over(
                [1.0; 3],
                0.09 * solid((x.hypot(y) - (r - 0.75)).abs() - 0.5),
            );
        }
    }
}

/// How far a dot is from an arc with round ends. Angles run clockwise from the top.
fn arc(x: f32, y: f32, r: f32, from: f32, to: f32) -> f32 {
    let around = (x.atan2(-y) - from).rem_euclid(2.0 * PI);
    if around <= to - from {
        return (x.hypot(y) - r).abs();
    }
    let end = |a: f32| (x - r * a.sin()).hypot(y + r * a.cos());
    end(from).min(end(to))
}

/// Blue, green, red, alpha.
fn draw_dial(dial: Dial, size: usize, scale: f32) -> Vec<u8> {
    let half = size as f32 / scale / 2.0;
    let solid = |distance: f32| (0.5 - distance * scale).clamp(0.0, 1.0);
    let (start, end) = (PI * 1.25, PI * 2.75);
    let mut out = vec![0u8; size * size * 4];
    for (index, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = ((index % size) as f32 + 0.5) / scale - half;
        let y = ((index / size) as f32 + 0.5) / scale - half;
        let mut dot = Dot {
            color: [0.0; 3],
            alpha: 0.0,
        };
        match dial {
            Dial::Big(value) | Dial::Small(value) => {
                let big = matches!(dial, Dial::Big(_));
                let pick = |a: f32, b: f32| if big { a } else { b };
                let r = half - pick(8.0, 4.0);
                let thick = pick(8.0, 4.0);
                let middle = r - thick / 2.0;
                let here = start + value.clamp(0.0, 1.0) * (end - start);
                dot.over(
                    split(ARC_TRACK),
                    solid(arc(x, y, middle, start, end) - thick / 2.0),
                );
                if value > 0.002 {
                    let away = arc(x, y, middle, start, here) - thick / 2.0;
                    let glow = split(if big { ORANGE } else { MINT });
                    for ring in 1..=3 {
                        let wide = ring as f32 * pick(5.0, 3.0) / 2.0;
                        dot.over(glow, pick(0.08, 0.06) * solid(away - wide));
                    }
                    let color = if big {
                        let along = ((x + r) + (r - y)) / (4.0 * r);
                        steps(&[(0.0, AMBER), (0.6, ORANGE), (1.0, PINK)], along)
                    } else {
                        split(MINT)
                    };
                    dot.over(color, solid(away));
                }
                let cap = r - pick(17.0, 8.0);
                dot.cap(x, y, cap, pick(16.0, 8.0), solid);
                let (to, spot) = (cap - pick(9.0, 6.0), pick(3.5, 2.2));
                let far = (x - to * here.sin()).hypot(y + to * here.cos());
                if big {
                    dot.over(split(AMBER), 0.3 * solid(far - spot * 2.0));
                    dot.over(split(AMBER), solid(far - spot));
                } else {
                    dot.over(split(TEXT), 0.75 * solid(far - spot));
                }
            }
            Dial::Ring { hot, over, down } => {
                let r = half - 14.0;
                let far = x.hypot(y);
                if hot {
                    for ring in 1..=4 {
                        let glow = if over { 0.075 } else { 0.05 };
                        dot.over(split(ORANGE), glow * solid(far - r - ring as f32 * 3.5));
                    }
                }
                let color = sunset_loop(x.atan2(-y) / (2.0 * PI) - 0.55);
                let band = solid((far - (r - 2.5)).abs() - 2.5);
                if hot {
                    dot.over(color, band);
                } else {
                    let gray = color.iter().sum::<f32>() / 3.0;
                    dot.over(blend([gray; 3], color, 0.35), 0.3 * band);
                }
                let (cap, shadow) = if down {
                    (r - 7.0, 6.0)
                } else {
                    (r - 6.0, 12.0)
                };
                dot.cap(x, y, cap, shadow, solid);
            }
        }
        if dot.alpha > 0.0 {
            let byte =
                |i: usize| (dot.color[i] / dot.alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            *pixel = [byte(2), byte(1), byte(0), (dot.alpha * 255.0).round() as u8];
        }
    }
    out
}
