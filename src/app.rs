//! The window: a 3D view on the left, the settings on the right.

use crate::{
    generator::{self, Generator, Kind, Setting, Values, millimeters, plain},
    look::{self, Glowing, Painted},
    plasticity::{self, Problem},
    view3d::{Camera, FILL, Model, draw},
};
use gpui_kit::component::{
    Icon, IconName, Theme, TitleBar,
    input::{Input, InputEvent, InputState},
    tooltip::Tooltip,
};
use gpui_kit::{prelude::*, *};
use image::{Frame, RgbaImage};
use serde_json::Value;
use std::{collections::HashMap, sync::Arc, time::Duration, time::SystemTime};

/// Hands the Northbound colors to the ready-made parts, like text fields and window buttons.
pub fn paint_theme(cx: &mut App) {
    Theme::update(cx, |theme| {
        theme.background = rgb(look::BG_TOP).into();
        theme.title_bar = rgb(look::BG_TOP).into();
        theme.title_bar_border = rgb(look::BG_TOP).into();
        theme.border = rgb(look::SEGMENT_BOTTOM).into();
        theme.foreground = rgb(look::TEXT).into();
        theme.muted_foreground = rgb(look::MUTED).into();
        theme.popover = rgb(look::DECK_TOP).into();
        theme.ring = rgb(look::AMBER).into();
        theme.primary = rgb(look::ORANGE).into();
        theme.primary_foreground = rgb(look::TEXT).into();
    });
}

enum Control {
    Choice,
    Number(Entity<InputState>),
    Switch,
}

#[derive(Clone, PartialEq)]
enum Link {
    Looking,
    Up,
    Down,
}

/// A slider you're holding on to.
#[derive(Clone)]
struct Grip {
    id: String,
    /// Where the mouse was last.
    from: Pixels,
    /// How far the dot has fallen behind the mouse, from going slow.
    behind: Pixels,
    /// You've held Shift, so it stops at finer numbers until you let go.
    fine: bool,
}

struct Picture {
    image: Arc<RenderImage>,
    size: (usize, usize),
    camera: Camera,
    model: usize,
}

pub struct Knurlr {
    generators: Vec<Generator>,
    current: usize,
    controls: Vec<Control>,
    values: Values,
    /// When the current generator's scripts were last saved.
    stamp: Option<SystemTime>,
    link: Link,
    problem: Option<String>,
    /// What the generator needs from you before it can show anything.
    hint: Option<String>,
    /// Why the generator can't do what you picked.
    refusal: Option<String>,
    note: Option<String>,
    /// The last thing you made worked, and you haven't moved on yet.
    done: bool,
    /// The document and selection the preview was made from, for generators that work on what's selected.
    seen: Option<String>,
    /// The units your Plasticity document uses.
    units: Option<&'static str>,
    /// The last preview got turned away because you were busy in Plasticity.
    retry: bool,
    /// A number that's half typed or out of range, and what to say about it.
    bad_number: Option<(String, String)>,
    model: Option<Arc<Model>>,
    camera: Camera,
    picture: Option<Picture>,
    /// Where the mouse was last, while it's dragging the part, and whether that moves it instead of spinning it.
    drag: Option<(Point<Pixels>, bool)>,
    /// Where the preview is on screen.
    stage: Bounds<Pixels>,
    /// The setting whose slider you're holding.
    sliding: Option<Grip>,
    /// Where each slider is on screen.
    tracks: HashMap<String, Bounds<Pixels>>,
    /// The setting whose dropdown is open.
    menu: Option<String>,
    /// Settings that don't matter for what's selected.
    idle: Vec<String>,
    painted: Painted,
    /// Whether the mouse is over the main button, and whether it's pressed.
    button: (bool, bool),
    /// The settings changed since the last preview started.
    stale: bool,
    previewing: bool,
    making: bool,
    pinned: bool,
    watching: Vec<Subscription>,
}

impl Knurlr {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (generators, problem) = match generator::load_all() {
            Ok(found) => (found, None),
            Err(error) => (Vec::new(), Some(format!("{error:#}"))),
        };
        let mut this = Self {
            generators,
            current: 0,
            controls: Vec::new(),
            values: Values::new(),
            stamp: None,
            link: Link::Looking,
            problem,
            hint: None,
            refusal: None,
            note: None,
            done: false,
            seen: None,
            units: None,
            retry: false,
            bad_number: None,
            model: None,
            camera: Camera::default(),
            picture: None,
            drag: None,
            stage: Bounds::default(),
            sliding: None,
            tracks: HashMap::new(),
            menu: None,
            idle: Vec::new(),
            painted: Painted::default(),
            button: (false, false),
            stale: false,
            previewing: false,
            making: false,
            pinned: false,
            watching: Vec::new(),
        };
        if !this.generators.is_empty() {
            this.open(0, window, cx);
        }
        this.keep_watch(window, cx);
        this
    }

    /// Switches to a generator and builds its controls.
    fn open(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let generator = self.generators[index].clone();
        self.current = index;
        self.values = generator.defaults();
        self.match_units();
        self.stamp = generator.stamp();
        self.watching.clear();
        self.bad_number = None;
        self.menu = None;
        self.sliding = None;
        self.problem = None;
        self.hint = None;
        self.refusal = None;
        self.model = None;
        self.seen = None;
        self.idle.clear();
        self.camera = Camera::default();
        self.note = None;
        self.done = false;
        self.controls = generator
            .settings
            .iter()
            .map(|setting| {
                let id = setting.id.clone();
                let this_value = &self.values[&id];
                match &setting.kind {
                    Kind::Choice { .. } => Control::Choice,
                    Kind::Number {
                        min,
                        max,
                        step,
                        unit,
                        ..
                    } => {
                        let (min, max) = (*min, *max);
                        let hint = format!("{} goes from {min} to {max}{unit}", setting.label);
                        let state = cx.new(|cx| {
                            InputState::new(window, cx)
                                .min(min)
                                .max(max)
                                .step(*step)
                                .default_value(plain(this_value))
                        });
                        // Leaving the field settles whatever was typed: the nearest number that fits,
                        // or the last good one if it wasn't a number.
                        let field = id.clone();
                        self.watching.push(cx.subscribe_in(
                            &state,
                            window,
                            move |this, state, event: &InputEvent, window, cx| {
                                if !matches!(event, InputEvent::Blur)
                                    || this.bad_number.take_if(|(bad, _)| *bad == field).is_none()
                                {
                                    return;
                                }
                                let typed = state.read(cx).value().trim().parse::<f64>().ok();
                                let settled = match typed.filter(|number| number.is_finite()) {
                                    Some(number) => number.clamp(min, max).into(),
                                    None => this.values[&field].clone(),
                                };
                                state.update(cx, |state, cx| {
                                    state.set_value(plain(&settled), window, cx)
                                });
                                this.set(&field, settled, cx);
                                cx.notify();
                            },
                        ));
                        self.watching
                            .push(cx.observe(&state, move |this, state, cx| {
                                let number = state.read(cx).value().trim().parse::<f64>().ok();
                                if let Some(number) =
                                    number.filter(|number| (min..=max).contains(number))
                                {
                                    if this.bad_number.take_if(|(bad, _)| *bad == id).is_some() {
                                        cx.notify();
                                    }
                                    this.set(&id, number.into(), cx);
                                } else if this.bad_number.is_none() {
                                    this.bad_number = Some((id.clone(), hint.clone()));
                                    cx.notify();
                                }
                            }));
                        Control::Number(state)
                    }
                    Kind::Switch { .. } => Control::Switch,
                }
            })
            .collect();
        self.preview(cx);
    }

    /// Starts a generator on the units you're already working in.
    fn match_units(&mut self) {
        if let Some(units) = self.units
            && self.generators[self.current].takes_units(units)
        {
            self.values.insert("units".into(), units.into());
            for setting in &self.generators[self.current].settings {
                if let Some(found) = setting.in_units.get(units) {
                    self.values.insert(setting.id.clone(), found.default.into());
                }
            }
        }
    }

    /// Puts the numbers in the text fields that go with these units, after `values` changed underneath them.
    fn refill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (setting, control) in self.generators[self.current]
            .settings
            .iter()
            .zip(&self.controls)
        {
            if let Control::Number(state) = control
                && !setting.in_units.is_empty()
            {
                let text = plain(&self.values[&setting.id]);
                state
                    .clone()
                    .update(cx, |state, cx| state.set_value(text, window, cx));
            }
        }
    }

    /// Switches units and keeps the real size: 1 in becomes 25.4 mm.
    fn change_units(&mut self, to: &str, window: &mut Window, cx: &mut Context<Self>) {
        let from = self.values.get("units").and_then(Value::as_str);
        if let Some(from) = from.and_then(millimeters)
            && let Some(to) = millimeters(to)
        {
            for setting in &self.generators[self.current].settings {
                if !setting.in_units.is_empty()
                    && let Some(number) = self.values.get(&setting.id).and_then(Value::as_f64)
                {
                    let number = (number * from / to * 100.0).round() / 100.0;
                    self.values.insert(setting.id.clone(), number.into());
                }
            }
        }
        self.set("units", to.into(), cx);
        self.refill(window, cx);
    }

    fn set(&mut self, id: &str, value: Value, cx: &mut Context<Self>) {
        if self.values.get(id) == Some(&value) {
            return;
        }
        self.values.insert(id.to_owned(), value);
        self.note = None;
        self.done = false;
        self.preview(cx);
    }

    /// Sets a number from its slider or dropdown instead of its text field. `fine` stops five times as often.
    fn put(&mut self, id: &str, to: f64, fine: bool, window: &mut Window, cx: &mut Context<Self>) {
        let settings = &self.generators[self.current].settings;
        let Some(index) = settings.iter().position(|setting| setting.id == id) else {
            return;
        };
        let (Kind::Number { min, max, step, .. }, Control::Number(state)) =
            (&settings[index].kind, &self.controls[index])
        else {
            return;
        };
        let step = if fine { step / 5. } else { *step };
        let to = (min + ((to - min) / step).round() * step).clamp(*min, *max);
        let value: Value = ((to * 1000.0).round() / 1000.0).into();
        if self.values.get(id) == Some(&value) {
            return;
        }
        state
            .clone()
            .update(cx, |state, cx| state.set_value(plain(&value), window, cx));
        self.bad_number.take_if(|(bad, _)| bad == id);
        self.set(id, value, cx);
    }

    /// Asks Plasticity for a fresh preview. Changes that pile up while one is running share the next one.
    fn preview(&mut self, cx: &mut Context<Self>) {
        self.stale = true;
        cx.notify();
        if self.previewing || self.generators.is_empty() {
            return;
        }
        self.previewing = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                let (from, script) = this.update(cx, |this, _| {
                    this.stale = false;
                    (this.current, this.generators[this.current].script(&this.values))
                })?;
                let answer = cx
                    .background_executor()
                    .spawn(async move { plasticity::preview(&script.map_err(Problem::from)?) })
                    .await;
                let again = this.update(cx, |this, cx| {
                    match answer {
                        // You switched generators while this one was building.
                        _ if from != this.current => this.stale = true,
                        Ok(model) => {
                            this.link = Link::Up;
                            this.hint = None;
                            this.refusal = None;
                            this.problem = (model.faults > 0)
                                .then(|| "Plasticity found a problem with this shape. Check it before you use it.".into());
                            this.idle = model.idle.clone();
                            this.model = Some(Arc::new(model));
                        }
                        Err(Problem::Offline) => this.link = Link::Down,
                        Err(Problem::Said(message)) => {
                            this.link = Link::Up;
                            this.problem = Some(message);
                            this.hint = None;
                            this.refusal = None;
                            this.model = None;
                        }
                        Err(Problem::Asked(message)) => {
                            this.link = Link::Up;
                            this.problem = None;
                            this.hint = None;
                            this.refusal = Some(message);
                            this.model = None;
                        }
                        Err(Problem::Waiting(message)) => {
                            this.link = Link::Up;
                            this.problem = None;
                            this.hint = Some(message);
                            this.refusal = None;
                            this.model = None;
                        }
                        // The next look in `keep_watch` tries again.
                        Err(Problem::Busy) => this.retry = true,
                    }
                    cx.notify();
                    this.previewing = this.stale && this.link == Link::Up;
                    this.previewing
                })?;
                if !again {
                    return anyhow::Ok(());
                }
            }
        })
        .detach();
    }

    fn make(&mut self, cx: &mut Context<Self>) {
        let generator = &self.generators[self.current];
        let name = generator.title(&self.values);
        let edits = generator.edits;
        let target = generator.works_on.clone();
        let script = generator.script(&self.values);
        self.making = true;
        self.note = None;
        self.done = false;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let made = {
                let name = name.clone();
                cx.background_executor()
                    .spawn(async move {
                        plasticity::make(&script.map_err(Problem::from)?, &name, edits)
                    })
                    .await
            };
            this.update(cx, |this, cx| {
                this.making = false;
                match made {
                    Ok(()) => {
                        this.done = true;
                        if edits {
                            // The old preview is history now. The part itself has the change.
                            this.model = None;
                            this.hint = Some(format!("Pick another {target} to keep going"));
                            this.note = Some("All set. Ctrl+Z in Plasticity takes it back.".into());
                        } else {
                            this.note = Some(format!("Made {name}. It's selected in Plasticity."));
                        }
                    }
                    Err(Problem::Offline) => this.link = Link::Down,
                    Err(
                        Problem::Said(message)
                        | Problem::Asked(message)
                        | Problem::Waiting(message),
                    ) => this.problem = Some(message),
                    Err(Problem::Busy) => {
                        this.note = Some(
                            "Plasticity's in the middle of something. Try again when it's done."
                                .into(),
                        )
                    }
                }
                cx.notify();
            })
        })
        .detach();
    }

    fn edits(&self) -> bool {
        self.generators
            .get(self.current)
            .is_some_and(|generator| generator.edits)
    }

    /// Notices when Plasticity comes and goes, when you save a script, and when you select something.
    /// A preview interrupts whatever you're doing in Plasticity, so it waits until you come back to this window.
    fn keep_watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let edits = this.update(cx, |this, _| this.edits()).unwrap_or(false);
                cx.background_executor()
                    .timer(Duration::from_millis(if edits { 150 } else { 1000 }))
                    .await;
                let moment = cx
                    .background_executor()
                    .spawn(async { plasticity::moment() })
                    .await;
                let alive = this.update_in(cx, |this, window, cx| {
                    let stamp = this.generators.get(this.current).and_then(Generator::stamp);
                    let saved = stamp != this.stamp;
                    this.stamp = stamp;
                    let up = !matches!(moment, Err(Problem::Offline));
                    let link = if up { Link::Up } else { Link::Down };
                    let back = up && this.link != Link::Up;
                    if link != this.link {
                        this.link = link;
                        cx.notify();
                    }
                    if saved || back {
                        this.retry = true;
                    }
                    let Ok(Some(now)) = moment else { return };
                    if now.units.is_some() && now.units != this.units && !this.generators.is_empty() {
                        this.units = now.units;
                        this.match_units();
                        this.refill(window, cx);
                        cx.notify();
                    }
                    if this.done && this.edits() {
                        if now.faces == 0 {
                            return;
                        }
                        this.done = false;
                        this.note = None;
                    }
                    let here = window.is_window_hovered();
                    let moved = this.edits() && this.seen.as_ref() != Some(&now.id);
                    if this.making || this.previewing || !(moved || this.retry) {
                        return;
                    }
                    // Saving a script happens in an editor, so that one doesn't wait for the mouse.
                    if here || (saved && !this.edits()) || (back && !this.edits()) {
                        this.seen = Some(now.id);
                        this.retry = false;
                        this.preview(cx);
                    } else if this.edits() {
                        let target = &this.generators[this.current].works_on;
                        let hint = if now.faces > 0 {
                            "Got it. Bring your mouse here to see the preview.".to_owned()
                        } else if now.solids > 0 {
                            format!("You've got the whole part selected. Click it again to pick just the {target}.")
                        } else {
                            format!("Click a {target} in Plasticity")
                        };
                        if this.hint.as_ref() != Some(&hint) {
                            this.hint = Some(hint);
                            this.refusal = None;
                            this.problem = None;
                            this.model = None;
                            cx.notify();
                        }
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// The part as a picture this big. Only redraws when something moved.
    fn picture(
        &mut self,
        size: (usize, usize),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Arc<RenderImage>> {
        let model = self.model.clone()?;
        let id = Arc::as_ptr(&model) as usize;
        if let Some(old) = &self.picture
            && old.size == size
            && old.camera == self.camera
            && old.model == id
        {
            return Some(old.image.clone());
        }
        let pixels = draw(&model, self.camera, size.0, size.1);
        let image = Arc::new(RenderImage::new(smallvec::smallvec![Frame::new(
            RgbaImage::from_raw(size.0 as u32, size.1 as u32, pixels)?
        )]));
        let fresh = Picture {
            image: image.clone(),
            size,
            camera: self.camera,
            model: id,
        };
        if let Some(old) = self.picture.replace(fresh) {
            cx.drop_image(old.image, Some(window));
        }
        Some(image)
    }

    fn view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        // Measured off the preview mesh, which cuts corners on round things by a hair.
        let size = self.model.as_ref().filter(|_| !self.edits()).map(|model| {
            let [x, y, z] = model.size.map(|meters| (meters * 10_000.0).round() / 10.0);
            format!("{x} × {y} × {z}mm")
        });
        let refusal = self.refusal.clone().map(|why| (why, look::CORAL));
        let hint = self.hint.clone().map(|hint| (hint, look::TEXT));
        let hint = refusal.or(hint).filter(|_| self.link == Link::Up);
        look::screen()
            .id("view")
            .relative()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .cursor(if self.drag.is_some() { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        this.camera = Camera::default();
                    }
                    this.drag = Some((event.position, event.modifiers.shift));
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.drag = Some((event.position, true));
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.drag = Some((event.position, true));
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let notches = f32::from(event.delta.pixel_delta(px(20.)).y) / 60.;
                let before = this.camera.zoom;
                this.camera.zoom = (before * 1.15f32.powf(notches)).clamp(0.5, 40.);
                // Whatever's under the mouse stays there.
                let from_middle = event.position - this.stage.center();
                let (right, up) = this.in_radii(from_middle);
                let shift = 1. / this.camera.zoom - 1. / before;
                this.camera.pan[0] += right * shift;
                this.camera.pan[1] += up * shift;
                cx.notify();
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        let scale = window.scale_factor();
                        let pixels = |length: Pixels| (f32::from(length) * scale).round().max(1.) as usize;
                        let size = (pixels(bounds.size.width), pixels(bounds.size.height));
                        let image = this.update(cx, |this, cx| {
                            this.stage = bounds;
                            this.picture(size, window, cx)
                        });
                        if let Some(image) = image {
                            window.paint_image(bounds, bounds, Corners::all(px(14.)), image, 0, false).ok();
                        }
                    },
                )
                .size_full(),
            )
            .child(div().absolute().left(px(18.)).top(px(15.)).child(look::label("Preview").text_color(rgb(look::DIM))))
            .children(size.map(|size| {
                div()
                    .absolute()
                    .left(px(18.))
                    .bottom(px(13.))
                    .child(look::readout(size, 16.).text_color(rgb(look::MUTED)))
            }))
            .children((self.model.is_some() && self.camera == Camera::default()).then(|| {
                div()
                    .absolute()
                    .right(px(18.))
                    .bottom(px(15.))
                    .text_size(px(11.5))
                    .text_color(rgb(look::DIM))
                    .child("Drag to spin, right-drag to move, scroll to zoom")
            }))
            .children(hint.map(|(hint, color)| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().max_w(px(320.)).text_center().text_color(rgb(color)).child(hint))
            }))
            .children((self.link == Link::Down).then(|| {
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(14.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .bg(rgba(0x060607E0))
                    .child(look::readout("Can't reach Plasticity", 28.))
                    .child(
                        div()
                            .max_w(px(320.))
                            .text_center()
                            .text_color(rgb(look::MUTED))
                            .child("Open it and turn on Preferences > Network > MCP Server. Knurlr will connect by itself."),
                    )
            }))
    }

    /// A distance on screen, right and up, where 1 is the part's radius at normal zoom.
    fn in_radii(&self, distance: Point<Pixels>) -> (f32, f32) {
        let size = self.stage.size;
        let radius = (f32::from(size.width.min(size.height)) * FILL).max(1.);
        (
            f32::from(distance.x) / radius,
            -f32::from(distance.y) / radius,
        )
    }

    /// Takes hold of a slider. The dot jumps to the mouse, unless you're holding Shift to nudge it from where it is.
    fn grab(
        &mut self,
        id: &str,
        mouse: Pixels,
        slow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(track) = self.tracks.get(id).copied() else {
            return;
        };
        let settings = &self.generators[self.current].settings;
        let place = settings
            .iter()
            .find(|setting| setting.id == id)
            .and_then(|setting| match &setting.kind {
                Kind::Number { min, max, .. } => {
                    let value = self.values.get(id).and_then(Value::as_f64)?;
                    Some(((value - min) / (max - min)).clamp(0., 1.) as f32)
                }
                _ => None,
            });
        let behind = match place {
            Some(place) if slow => mouse - track.left() - track.size.width * place,
            _ => px(0.),
        };
        self.sliding = Some(Grip {
            id: id.to_owned(),
            from: mouse,
            behind,
            fine: slow,
        });
        if !slow {
            self.slide(mouse, false, window, cx);
        }
    }

    /// Moves the slider you're holding along with the mouse, or at a tenth of the speed while you hold Shift.
    fn slide(&mut self, mouse: Pixels, slow: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(grip) = &mut self.sliding else {
            return;
        };
        if slow {
            grip.behind += (mouse - grip.from) * 0.9;
            grip.fine = true;
        }
        grip.from = mouse;
        let Grip {
            id, behind, fine, ..
        } = grip.clone();
        let Some(track) = self.tracks.get(&id) else {
            return;
        };
        let place = ((mouse - behind - track.left()) / track.size.width).clamp(0., 1.) as f64;
        let settings = &self.generators[self.current].settings;
        let kind = settings
            .iter()
            .find(|setting| setting.id == id)
            .map(|setting| &setting.kind);
        if let Some(Kind::Number { min, max, .. }) = kind {
            let to = min + (max - min) * place;
            self.put(&id, to, fine, window, cx);
        }
    }

    fn choice(&self, setting: &Setting, options: &[String], cx: &mut Context<Self>) -> Div {
        let this = cx.entity();
        let (id, values) = (setting.id.clone(), options.to_vec());
        let chosen = self
            .values
            .get(&id)
            .and_then(Value::as_str)
            .unwrap_or_default();
        let chosen = options
            .iter()
            .position(|option| option == chosen)
            .unwrap_or(0);
        // Under "Head", "Socket Head" can just say "Socket".
        let short = options
            .iter()
            .map(|option| {
                option
                    .strip_suffix(&setting.label)
                    .map_or(option.as_str(), str::trim_end)
            })
            .map(|option| SharedString::from(option.to_owned()))
            .collect::<Vec<_>>();
        let text = if options.len() > 6 { 11.5 } else { 13. };
        div()
            .flex()
            .flex_col()
            .gap(px(7.))
            .child(look::label(&setting.label))
            .child(look::segmented(
                setting.id.clone(),
                &short,
                chosen,
                text,
                move |index, window, cx| {
                    let value = values[index].as_str();
                    this.update(cx, |this, cx| match id.as_str() {
                        "units" => this.change_units(value, window, cx),
                        _ => this.set(&id, value.into(), cx),
                    });
                },
            ))
    }

    fn switch(&self, setting: &Setting, cx: &mut Context<Self>) -> Div {
        let this = cx.entity();
        let id = setting.id.clone();
        let on = self.values.get(&id) == Some(&Value::Bool(true));
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(look::label(&setting.label))
            .child(div().w(px(84.)).flex_none().child(look::segmented(
                setting.id.clone(),
                &["Off".into(), "On".into()],
                on as usize,
                12.5,
                move |index, _, cx| {
                    this.update(cx, |this, cx| this.set(&id, (index == 1).into(), cx))
                },
            )))
    }

    fn number(&self, setting: &Setting, state: &Entity<InputState>, cx: &mut Context<Self>) -> Div {
        let Kind::Number {
            min,
            max,
            unit,
            default,
            ..
        } = &setting.kind
        else {
            return div();
        };
        let value = self
            .values
            .get(&setting.id)
            .and_then(Value::as_f64)
            .unwrap_or(*default);
        let bad = self
            .bad_number
            .as_ref()
            .is_some_and(|(bad, _)| *bad == setting.id);
        let field = Input::new(state)
            .appearance(false)
            .p_0()
            .h(px(26.))
            .font_family(look::READOUT)
            .text_size(px(20.))
            .text_color(rgb(if bad { look::CORAL } else { look::TEXT }))
            .aria_label(setting.label.clone());
        let unit = look::readout(unit.clone(), 20.)
            .flex_none()
            .text_color(rgb(look::DIM));
        let cell = div().flex_1().min_w_0().flex().flex_col().gap(px(7.));

        let offered = setting.picks(&self.values);
        if offered.is_empty() {
            let place = ((value - min) / (max - min)).clamp(0., 1.) as f32;
            let typed = state.read(cx).value();
            let width = typed
                .chars()
                .map(|letter| if letter == '.' { 4. } else { 8.2 });
            let width = width.sum::<f32>().max(8.2) + 4.;
            let (this, id, hold) = (cx.entity(), setting.id.clone(), setting.id.clone());
            return cell
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .h(px(14.))
                        .child(look::label(&setting.label))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .child(div().w(px(width)).child(field))
                                .child(unit),
                        ),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("{id}-slider")))
                        .relative()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                let slow = event.modifiers.shift;
                                this.grab(&hold, event.position.x, slow, window, cx);
                            }),
                        )
                        .child(look::slider(place))
                        .child(
                            canvas(
                                move |bounds, _, cx| {
                                    this.update(cx, |this, _| this.tracks.insert(id, bounds));
                                },
                                |_, _, _, _| (),
                            )
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(px(9.))
                            .right(px(9.)),
                        ),
                );
        }

        let open = self.menu.as_ref() == Some(&setting.id);
        let toggle = setting.id.clone();
        let picks = open.then(|| {
            let id = setting.id.clone();
            let rows = offered.chunks(4).enumerate().map(|(row, picks)| {
                div()
                    .flex()
                    .children(picks.iter().enumerate().map(|(column, pick)| {
                        let (id, pick) = (id.clone(), *pick);
                        let chosen = (pick - value).abs() < 1e-9;
                        div()
                            .id(SharedString::from(format!("{id}-pick-{row}-{column}")))
                            .w(px(42.))
                            .h(px(30.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(7.))
                            .cursor_pointer()
                            .text_color(rgb(if chosen { look::AMBER } else { look::MUTED }))
                            .when(chosen, |cell| cell.bg(rgb(look::SEGMENT_BOTTOM)))
                            .hover(|cell| {
                                cell.bg(rgb(look::SEGMENT_TOP)).text_color(rgb(look::TEXT))
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.menu = None;
                                this.put(&id, pick, false, window, cx);
                                cx.notify();
                            }))
                            .child(look::readout(plain(&pick.into()), 18.))
                    }))
            });
            deferred(
                anchored().snap_to_window_with_margin(px(8.)).child(
                    look::menu()
                        .occlude()
                        .mt(px(4.))
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.menu = None;
                            cx.notify();
                        }))
                        .children(rows),
                ),
            )
            .with_priority(1)
        });
        cell.flex_none()
            .w(px(150.))
            .child(look::label(&setting.label))
            .child(
                div()
                    .relative()
                    .child(
                        look::well()
                            .pr(px(12.))
                            .child(
                                div()
                                    .id(SharedString::from(format!("{}-open", setting.id)))
                                    .flex_none()
                                    .w(px(32.))
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_color(rgb(if open { look::AMBER } else { look::MUTED }))
                                    .hover(|arrow| arrow.text_color(rgb(look::TEXT)))
                                    // On the press, not the click: by then the open list has already closed itself.
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            window.prevent_default();
                                            this.menu = (!open).then(|| toggle.clone());
                                            cx.notify();
                                        }),
                                    )
                                    .child(Icon::new(IconName::ChevronDown).size(px(15.))),
                            )
                            .child(div().flex_1().min_w_0().child(field))
                            .child(unit),
                    )
                    .children(
                        picks.map(|picks| div().absolute().top(px(36.)).left_0().child(picks)),
                    ),
            )
    }

    fn settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let names = self
            .generators
            .iter()
            .map(|found| found.name.clone().into())
            .collect::<Vec<SharedString>>();
        let picker = (names.len() > 1).then(|| {
            look::segmented(
                "generator",
                &names,
                self.current,
                13.,
                move |index, window, cx| {
                    this.update(cx, |this, cx| {
                        if index != this.current {
                            this.open(index, window, cx);
                        }
                    })
                },
            )
        });
        let shown = self
            .generators
            .get(self.current)
            .into_iter()
            .flat_map(|generator| generator.settings.iter().zip(&self.controls))
            .filter(|(setting, _)| {
                setting.is_shown(&self.values) && !self.idle.contains(&setting.id)
            })
            .collect::<Vec<_>>();
        let (mut choices, mut numbers, mut switches) = (Vec::new(), Vec::new(), Vec::new());
        for (setting, control) in shown {
            match (control, &setting.kind) {
                (Control::Choice, Kind::Choice { options, .. }) => {
                    choices.push(self.choice(setting, options, cx))
                }
                (Control::Number(state), _) => numbers.push(self.number(setting, state, cx)),
                _ => switches.push(self.switch(setting, cx)),
            }
        }
        // Numbers sit two to a row.
        let mut rows = Vec::new();
        let mut numbers = numbers.into_iter().peekable();
        while numbers.peek().is_some() {
            rows.push(div().flex().gap(px(20.)).children(numbers.by_ref().take(2)));
        }
        look::deck().flex_1().min_h_0().child(
            div()
                .id("settings")
                .size_full()
                .overflow_y_scroll()
                .p(px(20.))
                .flex()
                .flex_col()
                .gap(px(18.))
                .children(picker.map(|picker| div().flex_none().child(picker)))
                .children(choices)
                .children(rows)
                .child(div().flex().flex_col().gap(px(10.)).children(switches)),
        )
    }

    /// The button that does it, and what it's about to do.
    fn action(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let generator = self.generators.get(self.current);
        let ready = self.link == Link::Up
            && self.model.is_some()
            && self.bad_number.is_none()
            && !self.making;
        let told = self
            .model
            .as_ref()
            .map(|model| model.told.clone())
            .unwrap_or_default();
        // "8mm hole: M8 coarse, 1.25mm pitch" reads as a heading, a small line above it and one below.
        let about = told.iter().find_map(|line| line.split_once(": "));
        let title = generator
            .map(|found| found.title(&self.values))
            .unwrap_or_default();
        let (above, heading) = match about {
            Some((above, rest)) => (
                above.to_owned(),
                rest.split(", ").next().unwrap_or(rest).to_owned(),
            ),
            None if self.edits() => (String::new(), String::new()),
            None => {
                let name = |word: &&str| word.len() > 1 && word.chars().all(char::is_alphabetic);
                let words = title.split(' ').collect::<Vec<_>>();
                let start = words
                    .iter()
                    .position(|word| name(&word))
                    .unwrap_or(words.len());
                (words[start..].join(" "), words[..start].join(" "))
            }
        };
        let below = told
            .iter()
            .map(|line| match line.split_once(": ") {
                Some((_, rest)) => rest
                    .split_once(", ")
                    .map_or(String::new(), |(_, rest)| rest.to_owned()),
                None => line.clone(),
            })
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>();
        let (color, state) = match () {
            _ if self.making => (look::AMBER, "Building"),
            _ if self.done => (look::MINT, "Done"),
            _ if ready => (look::AMBER, "Ready"),
            _ if self.refusal.is_some() => (look::CORAL, "Can't do that"),
            _ => (look::DIM, "Waiting"),
        };
        let message = match (&self.problem, &self.note) {
            _ if let Some((_, hint)) = &self.bad_number => Some((hint.clone(), look::CORAL)),
            _ if let Some(why) = &self.refusal => Some((why.clone(), look::CORAL)),
            (Some(problem), _) => {
                let tested =
                    generator.map(|found| format!(" (Tested on Plasticity {}.)", found.made_for));
                Some((
                    format!("{problem}{}", tested.unwrap_or_default()),
                    look::CORAL,
                ))
            }
            (None, Some(note)) => Some((note.clone(), look::MINT)),
            _ if let Some(model) = &self.model
                && !model.warned.is_empty() =>
            {
                Some((model.warned.join("\n"), look::AMBER))
            }
            _ => None,
        };
        // Tucked behind an "i", so nobody takes it for steps to follow before pressing the button.
        let lesson = self
            .model
            .as_ref()
            .filter(|model| self.refusal.is_none() && !model.taught.is_empty())
            .map(|model| {
                let steps = SharedString::from(model.taught.join(" "));
                div()
                    .id("lesson")
                    .p(px(2.))
                    .text_color(rgb(look::MUTED))
                    .hover(|icon| icon.text_color(rgb(look::TEXT)))
                    .child(Icon::new(IconName::Info).size(px(14.)))
                    .tooltip(move |window, cx| {
                        let steps = steps.clone();
                        Tooltip::element(move |_, _| {
                            div()
                                .w(px(290.))
                                .p(px(6.))
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .font_family(look::SANS)
                                .child(look::label("Doing it without Knurlr"))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .line_height(relative(1.45))
                                        .text_color(rgb(look::TEXT))
                                        .child(steps.clone()),
                                )
                        })
                        .build(window, cx)
                    })
            });
        let (over, down) = self.button;
        let glowing = Glowing {
            hot: ready || self.making,
            over: over && ready,
            down: down && ready,
        };
        let word = generator
            .and_then(|found| found.button.clone())
            .unwrap_or_else(|| "Make".into());
        let this = cx.entity();
        let button = div()
            .id("make")
            .relative()
            .w_full()
            .h(px(50.))
            .when(ready, |button| button.cursor_pointer())
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.button = (*over, false);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.button.1 = true;
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.button.1 = false;
                if ready {
                    this.make(cx);
                }
                cx.notify();
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        this.update(cx, |this, cx| {
                            this.painted.paint(glowing, bounds, window, cx)
                        });
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        look::tracked(&word, 14., 2.4)
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(if ready || self.making {
                                look::TEXT
                            } else {
                                look::DIM
                            })),
                    ),
            );
        let lines = match message {
            Some((text, color)) => vec![(text, color)],
            None => below.into_iter().map(|line| (line, look::MUTED)).collect(),
        };
        look::deck()
            .flex_none()
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .child(look::label(&above))
                                    .children(lesson),
                            )
                            .child(look::light(state, color, ready || self.making)),
                    )
                    .children(
                        (!heading.is_empty())
                            .then(|| look::readout(heading, 32.).text_color(rgb(look::TEXT))),
                    )
                    .children(lines.into_iter().map(|(text, color)| {
                        div()
                            .text_size(px(12.5))
                            .line_height(relative(1.4))
                            .text_color(rgb(color))
                            .child(text)
                    })),
            )
            .child(button)
    }
}

impl Render for Knurlr {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (color, status) = match self.link {
            Link::Looking => (look::DIM, "Looking for Plasticity"),
            Link::Up => (look::MINT, "Connected"),
            Link::Down => (look::CORAL, "Not connected"),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(linear_gradient(
                180.,
                linear_color_stop(rgb(look::BG_TOP), 0.),
                linear_color_stop(rgb(look::BG_BOTTOM), 1.),
            ))
            .font_family(look::SANS)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(14.))
            .text_color(rgb(look::TEXT))
            // Clicking anything that doesn't want the keyboard lets go of the last field.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                if !window.default_prevented() {
                    window.blur(cx);
                }
            })
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if event.pressed_button.is_none() {
                    if this.drag.take().is_some() | this.sliding.take().is_some() {
                        cx.notify();
                    }
                } else if this.sliding.is_some() {
                    this.slide(event.position.x, event.modifiers.shift, window, cx);
                } else if let Some((last, true)) = this.drag {
                    let (right, up) = this.in_radii(event.position - last);
                    this.camera.pan[0] += right / this.camera.zoom;
                    this.camera.pan[1] += up / this.camera.zoom;
                    this.drag = Some((event.position, true));
                    cx.notify();
                } else if let Some((last, false)) = this.drag {
                    let moved = event.position - last;
                    this.camera.turn -= f32::from(moved.x) * 0.01;
                    this.camera.tilt =
                        (this.camera.tilt + f32::from(moved.y) * 0.01).clamp(-1.57, 1.57);
                    this.drag = Some((event.position, false));
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.drag = None;
                    this.sliding = None;
                    cx.notify();
                }),
            )
            .child(
                TitleBar::new().h(px(54.)).pl(px(24.)).child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_between()
                        .pr(px(14.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(14.))
                                .child(
                                    look::tracked("Knurlr", 15., 3.).font_weight(FontWeight::BOLD),
                                )
                                .child(look::light(status, color, self.link == Link::Up)),
                        )
                        .child(
                            div()
                                .id("pin")
                                // The title bar treats a press as dragging the window, unless something covers it.
                                .occlude()
                                .on_mouse_down(MouseButton::Left, |_, window, _| {
                                    window.prevent_default()
                                })
                                .cursor_pointer()
                                .px(px(8.))
                                .py(px(6.))
                                .rounded(px(7.))
                                .hover(|pin| pin.bg(rgb(look::DECK_TOP)))
                                .child(
                                    look::label("Stay on top")
                                        .when(self.pinned, |pin| pin.text_color(rgb(look::AMBER))),
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.pinned = !this.pinned;
                                    stay_on_top(window, this.pinned);
                                    cx.notify();
                                })),
                        ),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(18.))
                    .px(px(24.))
                    .pb(px(24.))
                    .child(self.view(cx))
                    .child(
                        div()
                            .w(px(392.))
                            .flex_none()
                            .h_full()
                            .flex()
                            .flex_col()
                            .gap(px(16.))
                            .child(self.settings(cx))
                            .child(self.action(cx)),
                    ),
            )
    }
}

/// Keeps the window above Plasticity.
fn stay_on_top(window: &Window, on: bool) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
        };
        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::Win32(handle) = handle.as_raw()
        {
            let place = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
            // SAFETY: the handle belongs to this open window, and the call only changes its stacking order.
            unsafe {
                SetWindowPos(
                    handle.hwnd.get() as _,
                    place,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
    #[cfg(not(windows))]
    let _ = (window, on);
}
