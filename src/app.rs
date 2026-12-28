//! The window: a 3D view on the left, the settings on the right.

use crate::{
    generator::{self, Generator, Kind, Values, plain},
    plasticity::{self, Problem},
    view3d::{Camera, Model, draw},
};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IndexPath, Sizable as _, Theme, TitleBar,
    button::{Button, ButtonVariants as _, Toggle, ToggleVariants as _},
    input::{InputEvent, InputState, NumberInput},
    select::{SearchableVec, Select, SelectEvent, SelectState},
    switch::Switch,
};
use gpui_kit::{prelude::*, *};
use image::{Frame, RgbaImage};
use serde_json::Value;
use std::{sync::Arc, time::Duration, time::SystemTime};

type Choices = SelectState<SearchableVec<SharedString>>;

const VIOLET: u32 = 0x7C5CE6;
const LAVENDER: u32 = 0xB09CFF;

/// Machine shop colors: dark iron, with violet for the things you press.
pub fn paint_theme(cx: &mut App) {
    Theme::update(cx, |theme| {
        let violet: Hsla = rgb(VIOLET).into();
        theme.background = rgb(0x17181A).into();
        theme.title_bar = rgb(0x1D1F22).into();
        theme.title_bar_border = rgb(0x2B2E33).into();
        theme.border = rgb(0x2F3338).into();
        theme.input = rgb(0x3A3F46).into();
        theme.foreground = rgb(0xE6E4DF).into();
        theme.muted_foreground = rgb(0x9A9EA5).into();
        theme.popover = rgb(0x212428).into();
        theme.ring = violet;
        theme.primary = violet;
        theme.primary_hover = rgb(0x8D70F0).into();
        theme.primary_active = rgb(0x6A4BD0).into();
        theme.primary_foreground = rgb(0xFFFFFF).into();
        theme.button_primary = violet;
        theme.button_primary_hover = rgb(0x8D70F0).into();
        theme.button_primary_active = rgb(0x6A4BD0).into();
        theme.button_primary_foreground = rgb(0xFFFFFF).into();
    });
}

enum Control {
    Choice(Entity<Choices>),
    Number(Entity<InputState>),
    Switch,
}

#[derive(Clone, PartialEq)]
enum Link {
    Looking,
    Up,
    Down,
}

struct Picture {
    image: Arc<RenderImage>,
    size: (usize, usize),
    camera: Camera,
    model: usize,
}

pub struct Knurlr {
    generators: Vec<Generator>,
    picker: Option<Entity<Choices>>,
    current: usize,
    controls: Vec<Control>,
    values: Values,
    /// When the current generator's scripts were last saved.
    stamp: Option<SystemTime>,
    link: Link,
    problem: Option<String>,
    /// What the generator needs from you before it can show anything.
    hint: Option<String>,
    note: Option<String>,
    /// The document and selection the preview was made from, for generators that work on what's selected.
    seen: Option<String>,
    /// The last preview got turned away because you were busy in Plasticity.
    retry: bool,
    /// A number that's half typed or out of range, and what to say about it.
    bad_number: Option<(String, String)>,
    model: Option<Arc<Model>>,
    camera: Camera,
    picture: Option<Picture>,
    drag: Option<Point<Pixels>>,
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
            picker: None,
            current: 0,
            controls: Vec::new(),
            values: Values::new(),
            stamp: None,
            link: Link::Looking,
            problem,
            hint: None,
            note: None,
            seen: None,
            retry: false,
            bad_number: None,
            model: None,
            camera: Camera::default(),
            picture: None,
            drag: None,
            stale: false,
            previewing: false,
            making: false,
            pinned: false,
            watching: Vec::new(),
        };
        if this.generators.len() > 1 {
            let names = this
                .generators
                .iter()
                .map(|found| found.name.clone().into())
                .collect::<Vec<SharedString>>();
            let picker = cx.new(|cx| {
                SelectState::new(
                    SearchableVec::new(names),
                    Some(IndexPath::new(0)),
                    window,
                    cx,
                )
            });
            cx.subscribe_in(
                &picker,
                window,
                |this, _, event: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                    let SelectEvent::Confirm(Some(name)) = event else {
                        return;
                    };
                    if let Some(index) = this
                        .generators
                        .iter()
                        .position(|found| found.name == name.as_ref())
                    {
                        this.open(index, window, cx);
                    }
                },
            )
            .detach();
            this.picker = Some(picker);
        }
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
        self.stamp = generator.stamp();
        self.watching.clear();
        self.bad_number = None;
        self.problem = None;
        self.hint = None;
        self.model = None;
        self.seen = None;
        self.camera = Camera::default();
        self.note = None;
        self.controls = generator
            .settings
            .iter()
            .map(|setting| {
                let id = setting.id.clone();
                match &setting.kind {
                    Kind::Choice { options, default } => {
                        let chosen = options
                            .iter()
                            .position(|option| option == default)
                            .map(IndexPath::new);
                        let options = options
                            .iter()
                            .map(|option| option.clone().into())
                            .collect::<Vec<SharedString>>();
                        let state = cx.new(|cx| {
                            SelectState::new(SearchableVec::new(options), chosen, window, cx)
                        });
                        self.watching.push(cx.subscribe(
                            &state,
                            move |this, _, event: &SelectEvent<SearchableVec<SharedString>>, cx| {
                                if let SelectEvent::Confirm(Some(value)) = event {
                                    this.set(&id, value.as_ref().into(), cx);
                                }
                            },
                        ));
                        Control::Choice(state)
                    }
                    Kind::Number {
                        min,
                        max,
                        step,
                        default,
                        unit,
                    } => {
                        let (min, max) = (*min, *max);
                        let hint = format!("{} goes from {min} to {max} {unit}", setting.label);
                        let state = cx.new(|cx| {
                            InputState::new(window, cx)
                                .min(min)
                                .max(max)
                                .step(*step)
                                .default_value(plain(&(*default).into()))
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

    fn set(&mut self, id: &str, value: Value, cx: &mut Context<Self>) {
        if self.values.get(id) == Some(&value) {
            return;
        }
        self.values.insert(id.to_owned(), value);
        self.note = None;
        self.preview(cx);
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
                            this.problem = (model.faults > 0)
                                .then(|| "Plasticity found a problem with this shape. Check it before you use it.".into());
                            this.model = Some(Arc::new(model));
                        }
                        Err(Problem::Offline) => this.link = Link::Down,
                        Err(Problem::Said(message)) => {
                            this.link = Link::Up;
                            this.problem = Some(message);
                            this.hint = None;
                            this.model = None;
                        }
                        Err(Problem::Asked(message)) => {
                            this.link = Link::Up;
                            this.problem = None;
                            this.hint = Some(message);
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
        let script = generator.script(&self.values);
        self.making = true;
        self.note = None;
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
                        this.note = Some(if edits {
                            "Done. It's one undo in Plasticity.".into()
                        } else {
                            format!("Made {name}. It's selected in Plasticity.")
                        })
                    }
                    Err(Problem::Offline) => this.link = Link::Down,
                    Err(Problem::Said(message) | Problem::Asked(message)) => {
                        this.problem = Some(message)
                    }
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
                        let hint = if now.faces > 0 {
                            "Got it. Bring your mouse here to see the preview."
                        } else if now.solids > 0 {
                            "You've got the whole part selected. Click it again to pick just the round wall."
                        } else {
                            "Click a round wall in Plasticity"
                        };
                        if this.hint.as_deref() != Some(hint) {
                            this.hint = Some(hint.into());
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
        let size = self.model.as_ref().map(|model| {
            let [x, y, z] = model.size.map(|meters| (meters * 10_000.0).round() / 10.0);
            if self.edits() {
                model.told.join("\n")
            } else {
                let size = format!("{x} × {y} × {z} mm");
                [model.told.clone(), vec![size]].concat().join("\n")
            }
        });
        let hint = self.hint.clone().filter(|_| self.link == Link::Up);
        div()
            .id("view")
            .relative()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .bg(linear_gradient(180., linear_color_stop(rgb(0x2A2D32), 0.), linear_color_stop(rgb(0x151618), 1.)))
            .cursor(if self.drag.is_some() { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        this.camera = Camera::default();
                    }
                    this.drag = Some(event.position);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                let Some(last) = this.drag else { return };
                if event.pressed_button != Some(MouseButton::Left) {
                    this.drag = None;
                } else {
                    let moved = event.position - last;
                    this.camera.turn -= f32::from(moved.x) * 0.01;
                    this.camera.tilt = (this.camera.tilt + f32::from(moved.y) * 0.01).clamp(-1.57, 1.57);
                    this.drag = Some(event.position);
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.drag = None;
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let notches = f32::from(event.delta.pixel_delta(px(20.)).y) / 60.;
                this.camera.zoom = (this.camera.zoom * 1.15f32.powf(notches)).clamp(0.5, 12.);
                cx.notify();
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        let scale = window.scale_factor();
                        let pixels = |length: Pixels| (f32::from(length) * scale).round().max(1.) as usize;
                        let size = (pixels(bounds.size.width), pixels(bounds.size.height));
                        let image = this.update(cx, |this, cx| this.picture(size, window, cx));
                        if let Some(image) = image {
                            window.paint_image(bounds, bounds, Corners::default(), image, 0, false).ok();
                        }
                    },
                )
                .size_full(),
            )
            .children(size.map(|size| {
                div().absolute().left_4().bottom_3().text_xs().text_color(cx.theme().muted_foreground).child(size)
            }))
            .children(hint.map(|hint| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().max_w(px(320.)).text_center().child(hint))
            }))
            .children((self.link == Link::Down).then(|| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .bg(rgba(0x151618D9))
                    .child(div().text_lg().child("Can't reach Plasticity"))
                    .child(
                        div()
                            .max_w(px(300.))
                            .text_center()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("Open it and turn on Preferences > Network > MCP Server. Knurlr will connect by itself."),
                    )
            }))
    }

    fn settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let generator = self.generators.get(self.current);
        let rows = generator
            .into_iter()
            .flat_map(|generator| generator.settings.iter().zip(&self.controls))
            .filter_map(|(setting, control)| {
                if !setting.is_shown(&self.values) {
                    return None;
                }
                let label = div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(setting.label.clone());
                Some(match control {
                    Control::Choice(state) => div().flex().flex_col().gap_1p5().child(label).child(
                        Select::new(state)
                            .id(SharedString::from(setting.id.clone()))
                            .accessibility_label(setting.label.clone()),
                    ),
                    Control::Number(state) => {
                        let Kind::Number { unit, .. } = &setting.kind else {
                            return None;
                        };
                        div().flex().flex_col().gap_1p5().child(label).child(
                            NumberInput::new(state)
                                .accessibility_label(setting.label.clone())
                                .suffix(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(unit.clone()),
                                ),
                        )
                    }
                    Control::Switch => {
                        let id = setting.id.clone();
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .h_8()
                            .child(label)
                            .child(
                                Switch::new(SharedString::from(id.clone()))
                                    .accessibility_label(setting.label.clone())
                                    .checked(self.values.get(&id) == Some(&Value::Bool(true)))
                                    .on_change(cx.listener(move |this, on: &bool, _, cx| {
                                        this.set(&id, (*on).into(), cx)
                                    })),
                            )
                    }
                })
            });
        let rows = rows.collect::<Vec<_>>();
        let ready = self.link == Link::Up
            && self.model.is_some()
            && self.bad_number.is_none()
            && !self.making;
        let message = match (&self.problem, &self.note) {
            _ if let Some((_, hint)) = &self.bad_number => Some((hint.clone(), rgb(0xF0907A))),
            (Some(problem), _) => {
                let tested =
                    generator.map(|found| format!(" (Tested on Plasticity {}.)", found.made_for));
                Some((
                    format!("{problem}{}", tested.unwrap_or_default()),
                    rgb(0xF0907A),
                ))
            }
            (None, Some(note)) => Some((note.clone(), rgb(0xA9C48A))),
            _ if let Some(model) = &self.model
                && !model.warned.is_empty() =>
            {
                Some((model.warned.join("\n"), rgb(0xF2C45A)))
            }
            _ => None,
        };
        div()
            .w(px(272.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(
                div()
                    .id("settings")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .children(self.picker.as_ref().map(|picker| {
                        div()
                            .flex_none()
                            .h_8()
                            .child(Select::new(picker).id("generator"))
                    }))
                    .children(rows),
            )
            .child(
                div()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .children(
                        message.map(|(text, color)| div().text_sm().text_color(color).child(text)),
                    )
                    .child(
                        Button::new("make")
                            .primary()
                            .w_full()
                            .h(px(44.))
                            .px_4()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .label(match generator {
                                Some(generator) => generator.button.clone().unwrap_or_else(|| {
                                    format!("Make {}", sentence(&generator.title(&self.values)))
                                }),
                                None => "Make".into(),
                            })
                            .loading(self.making)
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, _, cx| this.make(cx))),
                    ),
            )
    }
}

impl Render for Knurlr {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (light, status) = match self.link {
            Link::Looking => (rgb(0x9A9EA5), "Looking for Plasticity"),
            Link::Up => (rgb(0x8FBF6A), "Connected"),
            Link::Down => (rgb(0xE0705A), "Not connected"),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            // Clicking anything that doesn't want the keyboard lets go of the last field.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                if !window.default_prevented() {
                    window.blur(cx);
                }
            })
            .child(
                TitleBar::new().child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_between()
                        .pr_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("Knurlr"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(div().size(px(7.)).rounded_full().bg(light))
                                        .child(status),
                                ),
                        )
                        .child(
                            Toggle::new("pin")
                                .ghost()
                                .xsmall()
                                .label("Stay on top")
                                .when(self.pinned, |pin| pin.text_color(rgb(LAVENDER)))
                                .checked(self.pinned)
                                .on_click(cx.listener(|this, on: &bool, window, cx| {
                                    this.pinned = *on;
                                    stay_on_top(window, *on);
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
                    .child(self.view(cx))
                    .child(self.settings(cx)),
            )
    }
}

/// "M3 x 10 Socket Head" becomes "M3 x 10 socket head", so only the start of a button is capitalized.
fn sentence(title: &str) -> String {
    let words = title.split(' ').map(|word| {
        if word.chars().skip(1).any(|letter| letter.is_lowercase()) {
            word.to_lowercase()
        } else {
            word.to_owned()
        }
    });
    words.collect::<Vec<_>>().join(" ")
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
