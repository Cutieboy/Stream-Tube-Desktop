//! Video surface + YouTube-style controls.
use super::aspect;
use super::controller::{CAPTION_MARGIN, KeyboardFeedback, Player};
use crate::api::json::format_duration;
use crate::api::services;
use crate::i18n::{t as translate, tf};
use crate::store;
use crate::ui::app::{Route, UiState, navigate, open_menu};
use crate::ui::cards::download_menu_items;
use crate::ui::{icon, icon_button, pal};
#[cfg(feature = "native-vot")]
use gpui_kit::base::slider::{SliderEvent, SliderState};
#[cfg(feature = "native-vot")]
use gpui_kit::base::{Slider, SliderIndicator, SliderThumb, SliderTrack};
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn playback_error_message(error: &str) -> String {
    if let Some((_, signed_in_error)) = error.rsplit_once("\nyt-dlp (signed in): ") {
        return if crate::api::streams::verification_requested(signed_in_error) {
            crate::i18n::t(
                "YouTube requested verification again when opening this video with your account.",
            )
            .into()
        } else if signed_in_error == "No playable stream found" {
            crate::i18n::t("No playable stream found").into()
        } else {
            crate::ui::friendly_error(signed_in_error)
        };
    }
    if error == "No playable stream found" {
        return crate::i18n::t("No playable stream found").into();
    }
    let lower = error.to_ascii_lowercase();
    if lower.contains("sign in to confirm")
        && (lower.contains("not a bot") || lower.contains("your age"))
    {
        let msg = if crate::api::web::connected() {
            "YouTube requested verification before providing a video stream."
        } else {
            "YouTube blocked anonymous playback for this video. Connect “YouTube watch history” in Settings to play it with your account, or try another network."
        };
        return crate::i18n::t(msg).into();
    }
    crate::ui::friendly_error(error)
}

#[cfg(test)]
mod playback_error_tests {
    use super::playback_error_message;

    #[::core::prelude::v1::test]
    fn explains_youtube_bot_check_errors() {
        let message = playback_error_message("visionOS: Sign in to confirm you’re not a bot");
        assert!(message.contains("anonymous playback"));
        assert!(message.contains("try another network."));
    }

    #[::core::prelude::v1::test]
    fn keeps_unrelated_playback_errors() {
        let error = "Playback error: invalid parameter";
        assert_eq!(playback_error_message(error), error);
    }

    #[::core::prelude::v1::test]
    fn keeps_the_premature_end_notice() {
        let error = "Playback stopped before the end of the video.";
        assert_eq!(playback_error_message(error), error);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Menu {
    Main,
    Quality,
    Speed,
    Captions,
    Audio,
    Equalizer,
    #[cfg(feature = "native-vot")]
    VotMixer,
    Aspect,
    AudioOnly,
    Ambient,
    Annotations,
    /// Subtitles/CC > Options: how captions look
    CaptionOptions,
    CaptionPick(CapField),
}

/// One caption look setting, picked from Subtitles/CC > Options (saved with the settings).
#[derive(Clone, Copy, PartialEq)]
enum CapField {
    Font,
    Color,
    Size,
    Opacity,
    Background,
    BgColor,
    BgOpacity,
    Edge,
}

pub struct PlayerView {
    player: Entity<Player>,
    /// Repaints "Stats for nerds" every second while it's open (one task, not one per frame)
    stats_tick: Option<Task<()>>,
    pub mini: bool,
    /// shown in the picture-in-picture window
    pub pip: bool,
    show_until: Instant,
    hovering: bool,
    menu: Option<Menu>,
    /// the whole player, measured each frame (captions sit above the controls)
    root_bounds: Rc<Cell<Bounds<Pixels>>>,
    menu_closed_at: std::time::Instant,
    seek_bounds: Rc<Cell<Bounds<Pixels>>>,
    vol_bounds: Rc<Cell<Bounds<Pixels>>>,
    hover_frac: Option<f32>,
    drag_seek: Option<f32>,
    /// A press near the seek bar started a seek; the click layer ignores it.
    zone_seek: Option<Instant>,
    drag_vol: bool,
    /// pointer on the volume button/slider: in the narrow (Shorts) frame the slider
    /// only slides out then, like YouTube's
    vol_hover: bool,
    last_click: Option<Instant>,
    /// left button held on the video; after a moment it plays at 2x
    press: Option<Instant>,
    press_boosted: bool,
    /// picture-in-picture: where a left press on the video started; moving
    /// from there drags the whole window, like a browser's PiP
    pip_press: Option<Point<Pixels>>,
    /// the last press moved the PiP window, so its release is not a click
    pip_moved: bool,
    /// a window move was just requested; the system echoes it as a press
    pip_move_echo: bool,
    /// the player's area, for placing annotations over the picture
    area: Rc<Cell<Bounds<Pixels>>>,
    /// the annotation under the pointer (shows a highlight's rollover text)
    hover_annotation: Option<String>,
    _sub: Subscription,
    #[cfg(feature = "native-vot")]
    original_mix_slider: Entity<SliderState>,
    #[cfg(feature = "native-vot")]
    translation_mix_slider: Entity<SliderState>,
    #[cfg(feature = "native-vot")]
    ducking_mix_slider: Entity<SliderState>,
    #[cfg(feature = "native-vot")]
    fixed_mix_slider: Entity<SliderState>,
    #[cfg(feature = "native-vot")]
    boost_mix_slider: Entity<SliderState>,
    #[cfg(feature = "native-vot")]
    _mixer_subs: Vec<Subscription>,
}

impl PlayerView {
    pub fn new(player: Entity<Player>, mini: bool, cx: &mut Context<Self>) -> Self {
        let sub = cx.observe(&player, |_, _, cx| cx.notify());
        #[cfg(feature = "native-vot")]
        let mixer_settings = player.read(cx).vot_mixer_settings();
        #[cfg(feature = "native-vot")]
        let original_mix_slider = cx.new(|_| {
            SliderState::new()
                .max(100.)
                .step(1.)
                .default_value((mixer_settings.original_volume * 100.) as f32)
        });
        #[cfg(feature = "native-vot")]
        let translation_mix_slider = cx.new(|_| {
            SliderState::new()
                .max(100.)
                .step(1.)
                .default_value((mixer_settings.translation_volume * 100.) as f32)
        });
        #[cfg(feature = "native-vot")]
        let ducking_mix_slider = cx.new(|_| {
            SliderState::new()
                .max(100.)
                .step(1.)
                .default_value((mixer_settings.ducking_strength * 100.) as f32)
        });
        #[cfg(feature = "native-vot")]
        let fixed_mix_slider = cx.new(|_| {
            SliderState::new()
                .max(100.)
                .step(1.)
                .default_value((mixer_settings.fixed_reduced_volume * 100.) as f32)
        });
        #[cfg(feature = "native-vot")]
        let boost_mix_slider = cx.new(|_| {
            SliderState::new()
                .min(1.)
                .max(4.)
                .step(0.1)
                .default_value(mixer_settings.audio_boost as f32)
        });
        #[cfg(feature = "native-vot")]
        let original_sub =
            cx.subscribe(&original_mix_slider, |this, _, event: &SliderEvent, cx| {
                let (value, persist) = match event {
                    SliderEvent::Change(value) => (value.end(), false),
                    SliderEvent::Release(value) => (value.end(), true),
                };
                this.player.update(cx, |player, cx| {
                    let mut settings = player.vot_mixer_settings();
                    settings.set_linked_volume(
                        crate::player::vot_mixer::MixerVolumeSource::Original,
                        value as f64,
                    );
                    player.apply_vot_mixer_settings(settings, persist, cx);
                });
            });
        #[cfg(feature = "native-vot")]
        let translation_sub = cx.subscribe(
            &translation_mix_slider,
            |this, _, event: &SliderEvent, cx| {
                let (value, persist) = match event {
                    SliderEvent::Change(value) => (value.end(), false),
                    SliderEvent::Release(value) => (value.end(), true),
                };
                this.player.update(cx, |player, cx| {
                    let mut settings = player.vot_mixer_settings();
                    settings.set_linked_volume(
                        crate::player::vot_mixer::MixerVolumeSource::Translation,
                        value as f64,
                    );
                    player.apply_vot_mixer_settings(settings, persist, cx);
                });
            },
        );
        #[cfg(feature = "native-vot")]
        let ducking_sub = cx.subscribe(&ducking_mix_slider, |this, _, event: &SliderEvent, cx| {
            let (value, persist) = match event {
                SliderEvent::Change(value) => (value.end(), false),
                SliderEvent::Release(value) => (value.end(), true),
            };
            this.player.update(cx, |player, cx| {
                let mut settings = player.vot_mixer_settings();
                settings.ducking_strength = (value as f64 / 100.).clamp(0., 1.);
                player.apply_vot_mixer_settings(settings, persist, cx);
            });
        });
        #[cfg(feature = "native-vot")]
        let fixed_sub = cx.subscribe(&fixed_mix_slider, |this, _, event: &SliderEvent, cx| {
            let (value, persist) = match event {
                SliderEvent::Change(value) => (value.end(), false),
                SliderEvent::Release(value) => (value.end(), true),
            };
            this.player.update(cx, |player, cx| {
                let mut settings = player.vot_mixer_settings();
                settings.fixed_reduced_volume = (value as f64 / 100.).clamp(0., 1.);
                player.apply_vot_mixer_settings(settings, persist, cx);
            });
        });
        #[cfg(feature = "native-vot")]
        let boost_sub = cx.subscribe(&boost_mix_slider, |this, _, event: &SliderEvent, cx| {
            let (value, persist) = match event {
                SliderEvent::Change(value) => (value.end(), false),
                SliderEvent::Release(value) => (value.end(), true),
            };
            this.player.update(cx, |player, cx| {
                let mut settings = player.vot_mixer_settings();
                settings.audio_boost = value as f64;
                player.apply_vot_mixer_settings(settings, persist, cx);
            });
        });
        Self {
            stats_tick: None,
            player,
            mini,
            pip: false,
            show_until: Instant::now() + Duration::from_secs(3),
            hovering: false,
            menu: None,
            root_bounds: Rc::new(Cell::new(Bounds::default())),
            menu_closed_at: std::time::Instant::now() - std::time::Duration::from_secs(5),
            seek_bounds: Rc::new(Cell::new(Bounds::default())),
            vol_bounds: Rc::new(Cell::new(Bounds::default())),
            hover_frac: None,
            drag_seek: None,
            zone_seek: None,
            drag_vol: false,
            vol_hover: false,
            last_click: None,
            press: None,
            press_boosted: false,
            pip_press: None,
            pip_moved: false,
            pip_move_echo: false,
            area: Rc::new(Cell::new(Bounds::default())),
            hover_annotation: None,
            _sub: sub,
            #[cfg(feature = "native-vot")]
            original_mix_slider,
            #[cfg(feature = "native-vot")]
            translation_mix_slider,
            #[cfg(feature = "native-vot")]
            ducking_mix_slider,
            #[cfg(feature = "native-vot")]
            fixed_mix_slider,
            #[cfg(feature = "native-vot")]
            boost_mix_slider,
            #[cfg(feature = "native-vot")]
            _mixer_subs: vec![
                original_sub,
                translation_sub,
                ducking_sub,
                fixed_sub,
                boost_sub,
            ],
        }
    }

    fn poke(&mut self, cx: &mut Context<Self>) {
        let hide = Duration::from_millis(store::settings_snapshot().controls_hide_ms.max(800));
        self.show_until = Instant::now() + hide;
        cx.notify();
        let until = self.show_until;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(hide + Duration::from_millis(100))
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.show_until == until {
                    // the pointer goes with the controls while it's over the video,
                    // and comes back with them when the mouse moves
                    let paused = v.player.read(cx).paused;
                    if v.hovering && !v.mini && !v.controls_visible(paused) {
                        hide_pointer_until_moved();
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn frac_in(b: Bounds<Pixels>, x: Pixels) -> f32 {
        let w: f32 = b.size.width.into();
        if w <= 0.0 {
            return 0.0;
        }
        let dx: f32 = (x - b.origin.x).into();
        (dx / w).clamp(0.0, 1.0)
    }

    fn controls_visible(&self, paused: bool) -> bool {
        paused
            || self.menu.is_some()
            || self.drag_seek.is_some()
            || Instant::now() < self.show_until
    }

    /// Closes the gear menu if it is open (Esc closes it before leaving the page).
    pub fn close_menu(&mut self, cx: &mut Context<Self>) -> bool {
        if self.menu.take().is_none() {
            return false;
        }
        self.menu_closed_at = std::time::Instant::now();
        cx.notify();
        true
    }

    fn finish_pointer_press(&mut self, cx: &mut Context<Self>) {
        if self.press.take().is_some() && self.press_boosted {
            self.player.update(cx, |p, _| p.end_boost());
            cx.notify();
        }
    }
}

/// Hides the mouse pointer until it moves again. GPUI has no public call for
/// this, so it's per platform; Linux keeps the pointer for now.
fn hide_pointer_until_moved() {
    #[cfg(target_os = "macos")]
    unsafe {
        let _: () = objc2::msg_send![objc2::class!(NSCursor), setHiddenUntilMouseMoves: true];
    }
    // GPUI's Windows backend sets the pointer again on the next WM_SETCURSOR,
    // which comes with the next mouse move (its own keyboard hide works the same way)
    #[cfg(target_os = "windows")]
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::SetCursor(None);
    }
}

/// Saves the aspect mode (a value of `aspect::MODES`) and redraws every player with it.
pub fn set_aspect_mode(value: &str, cx: &mut App) {
    store::update_settings(|s| s.aspect_mode = value.to_string());
    cx.refresh_windows();
}

fn speed_label(s: f64) -> String {
    if (s - 1.0).abs() < 0.001 {
        translate("Normal").into()
    } else {
        format!("{s}")
    }
}

pub(crate) fn mini_player_radius() -> Rems {
    rems(0.75 * crate::ui::thumbnail_corner_scale())
}

impl Render for PlayerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf::add(&crate::perf::VIEW_RENDERS, 1);
        let p = pal(cx);
        let pl = self.player.read(cx);
        let mini = self.mini;
        let paused = pl.paused;
        let time = self
            .drag_seek
            .map(|f| f as f64 * pl.duration)
            .unwrap_or(pl.time);
        let duration = pl.duration;
        let frame = pl.frame.clone();
        let loading = pl.loading || pl.buffering || (pl.seeking && !pl.paused);
        let error = pl.error.clone().or(pl.init_error.clone());
        let audio_only = pl.audio_only;
        let video = pl.video.clone();
        let mpv = pl.mpv();
        let vsize = pl.video_size;
        let show = self.controls_visible(paused) || mini && self.hovering;
        // like youtube.com, captions move up over the controls while they show
        // and back down when they hide
        let caption_margin = {
            let (r, s) = (self.root_bounds.get(), self.seek_bounds.get());
            let rh = f32::from(r.size.height);
            let lift = f32::from(r.origin.y + r.size.height - s.origin.y) + 10.0;
            if show
                && !mini
                && rh > 0.0
                && f32::from(s.size.height) > 0.0
                && lift > 0.0
                && lift < rh / 2.0
            {
                ((lift * 720.0 / rh).ceil() as u32).max(CAPTION_MARGIN)
            } else {
                CAPTION_MARGIN
            }
        };
        pl.set_caption_margin(caption_margin);
        let ui = *cx.global::<UiState>();
        let scale = window.scale_factor();
        let view = cx.entity().downgrade();
        let settings = store::settings_snapshot();
        let aspect = aspect::Mode::parse(&settings.aspect_mode);
        let full_height = settings.theater_mode
            && settings.theater_full_height
            && !ui.fullscreen
            && !ui.shorts
            && !mini
            && !self.pip;
        let aspect = if full_height {
            aspect.without_zoom()
        } else {
            aspect
        };
        let auto_trim = pl.auto_crop.trim;
        let short_cover = video.as_ref().filter(|_| {
            ui.shorts
                && !mini
                && !self.pip
                && !audio_only
                && (pl.loading || frame.is_none())
                && error.is_none()
        });
        let picture = frame
            .clone()
            .filter(|_| !audio_only && short_cover.is_none());

        // ── video surface ──
        // A card's overflow_hidden clips to a rectangle in GPUI, so the player rounds its
        // own corners: all four on the watch page, the top two in the mini player (its
        // title sits below), none when it fills the window.
        let round_all =
            !mini && !self.pip && !ui.fullscreen && !ui.windowed && !settings.theater_mode;
        // The mini player's video sits inside the card's one-pixel border.
        let radius = if mini {
            (mini_player_radius().to_pixels(window.rem_size()) - px(1.)).max(px(0.))
        } else {
            px(12.)
        };
        let corners = if round_all {
            Corners::all(radius)
        } else if mini {
            Corners {
                top_left: radius,
                top_right: radius,
                bottom_left: px(0.),
                bottom_right: px(0.),
            }
        } else {
            Corners::default()
        };
        let surface = div()
            .absolute()
            .inset_0()
            .when(mini, |d| d.rounded_t(radius))
            .when(round_all, |d| d.rounded_xl())
            .bg(black())
            .child(
                canvas(
                    move |bounds, _, _| {
                        if let Some(m) = &mpv {
                            // Render at the video's own resolution (capped at 1080p): mpv then
                            // only converts colors, and the GPU scales the image for display.
                            let (vw, vh) = (vsize.0 as f32, vsize.1 as f32);
                            if vw > 0.0 && vh > 0.0 {
                                let k = (1920.0 / vw).min(1080.0 / vh).min(1.0);
                                m.set_render_size((vw * k) as u32, (vh * k) as u32);
                            } else {
                                let aw = f32::from(bounds.size.width) * scale;
                                let ah = f32::from(bounds.size.height) * scale;
                                m.set_render_size((aw as u32).min(1280), (ah as u32).min(720));
                            }
                        }
                    },
                    move |bounds, _, window, _| {
                        // the frame, cropped / zoomed for the aspect mode; what falls
                        // outside the player is clipped by paint_image
                        if let Some(f) = picture {
                            let dims = f.size(0);
                            let fsize =
                                (i32::from(dims.width) as f32, i32::from(dims.height) as f32);
                            let (region, fit) = aspect::resolve(
                                aspect,
                                fsize,
                                (vsize.0 as f32, vsize.1 as f32),
                                auto_trim,
                            );
                            let layout = aspect::layout(
                                (f32::from(bounds.size.width), f32::from(bounds.size.height)),
                                fsize,
                                region,
                                fit,
                            );
                            let (x, y, w, h) = layout;
                            let image = Bounds::new(
                                bounds.origin + point(px(x), px(y)),
                                size(px(w), px(h)),
                            );
                            let clip = if full_height {
                                let (x, y, w, h) = region.in_frame(layout);
                                let visible = Bounds::new(
                                    bounds.origin + point(px(x), px(y)),
                                    size(px(w), px(h)),
                                );
                                bounds.intersect(&visible)
                            } else {
                                bounds
                            };
                            let _ = window.paint_image(clip, image, corners, f, 0, false);
                        }
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture && event.button == MouseButton::Left
                            {
                                let _ = view.update(cx, |view, cx| view.finish_pointer_press(cx));
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .when_some(short_cover, |d, v| {
                d.child(
                    img(SharedString::from(v.thumbnail.clone()))
                        .absolute()
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                )
            })
            .when(audio_only, |d| {
                d.when_some(video.as_ref().map(|v| v.thumbnail.clone()), |d, t| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                img(SharedString::from(t))
                                    .h(relative(0.7))
                                    .rounded_xl()
                                    .object_fit(ObjectFit::Contain),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top_3()
                                    .left_3()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(hsla(0., 0., 0., 0.6))
                                    .text_xs()
                                    .text_color(white())
                                    .child(icon("headphones").size_4().text_color(white()))
                                    .child(translate("Audio only")),
                            ),
                    )
                })
            });

        let mut root = div()
            .id(if mini { "player-mini" } else { "player-main" })
            .relative()
            .size_full()
            .overflow_hidden()
            .when(mini, |d| d.rounded_t(radius))
            .when(round_all, |d| d.rounded_xl())
            .bg(black())
            .child({
                let cell = self.root_bounds.clone();
                canvas(move |b, _, _| cell.set(b), |_, _, _, _| {})
                    .absolute()
                    .size_full()
            })
            .on_hover(cx.listener(|this, h: &bool, _, cx| {
                this.hovering = *h;
                if !*h {
                    this.hover_frac = None;
                    this.finish_pointer_press(cx);
                }
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                // the button was let go somewhere we didn't see
                if ev.pressed_button != Some(MouseButton::Left) {
                    this.finish_pointer_press(cx);
                    this.pip_press = None;
                }
                // PiP: dragging the picture moves the window
                if let Some(origin) = this
                    .pip_press
                    .filter(|_| this.drag_seek.is_none() && !this.drag_vol)
                {
                    if (ev.position - origin).magnitude() >= 5. {
                        this.pip_press = None;
                        this.pip_moved = true;
                        this.pip_move_echo = true;
                        crate::ui::pip::begin_window_move(window);
                        return;
                    }
                }
                // a seek or volume drag whose release we missed (something under
                // the pointer kept it) ends here, where the button was last held
                if (this.drag_seek.is_some() || this.drag_vol)
                    && ev.pressed_button != Some(MouseButton::Left)
                {
                    this.finish_drag(cx);
                }
                if let Some(_) = this.drag_seek {
                    let f = Self::frac_in(this.seek_bounds.get(), ev.position.x);
                    this.drag_seek = Some(f);
                    this.hover_frac = Some(f);
                } else if this.drag_vol {
                    let f = Self::frac_in(this.vol_bounds.get(), ev.position.x);
                    this.player
                        .update(cx, |p, _| p.set_volume_live(f as f64 * 100.0));
                } else {
                    let sb = this.seek_bounds.get();
                    let near = ev.position.y >= sb.origin.y - px(12.)
                        && ev.position.y <= sb.origin.y + sb.size.height + px(8.);
                    this.hover_frac = if near
                        && ev.position.x >= sb.origin.x
                        && ev.position.x <= sb.origin.x + sb.size.width
                    {
                        Some(Self::frac_in(sb, ev.position.x))
                    } else {
                        None
                    };
                }
                this.poke(cx);
            }))
            // a press anywhere the seek preview shows (just above/below the
            // thin bar) seeks there, the same as pressing the bar itself
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    if this.mini || this.drag_seek.is_some() || this.hover_frac.is_none() {
                        return;
                    }
                    let f = Self::frac_in(this.seek_bounds.get(), ev.position.x);
                    this.drag_seek = Some(f);
                    this.hover_frac = Some(f);
                    this.zone_seek = Some(Instant::now());
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.finish_drag(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.finish_drag(cx)),
            )
            .child(surface);

        // click layer: pause / double-click fullscreen
        root = root.child(
            div()
                .id("click-layer")
                .absolute()
                .inset_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                        if this.pip {
                            if std::mem::take(&mut this.pip_move_echo) {
                                return;
                            }
                            this.pip_moved = false;
                            this.pip_press = Some(ev.position);
                            return;
                        }
                        if this.mini {
                            return;
                        }
                        let at = Instant::now();
                        this.press = Some(at);
                        this.press_boosted = false;
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(450))
                                .await;
                            let _ = this.update(cx, |this, cx| {
                                if this.press == Some(at) && this.drag_seek.is_none() {
                                    this.press_boosted = true;
                                    this.player.update(cx, |p, cx| p.start_boost(cx));
                                    cx.notify();
                                }
                            });
                        })
                        .detach();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                        if this.mini {
                            return;
                        }
                        cx.stop_propagation();
                        this.menu = None;
                        let items = context_items(&this.player, cx);
                        crate::ui::app::open_menu(ev.position, items, window, cx);
                    }),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    // the release that ends a press-and-hold, or a PiP window move, isn't a click
                    this.pip_press = None;
                    if std::mem::take(&mut this.press_boosted)
                        || std::mem::take(&mut this.pip_moved)
                    {
                        return;
                    }
                    if this
                        .zone_seek
                        .take()
                        .map(|t| t.elapsed() < Duration::from_millis(800))
                        .unwrap_or(false)
                    {
                        return;
                    }
                    if this.menu.is_some()
                        || this.menu_closed_at.elapsed() < std::time::Duration::from_millis(400)
                    {
                        this.menu = None;
                        cx.notify();
                        return;
                    }
                    if this.mini {
                        navigate_to_current(this, window, cx);
                        return;
                    }
                    let now = Instant::now();
                    let dbl = this
                        .last_click
                        .map(|t| now.duration_since(t) < Duration::from_millis(300))
                        .unwrap_or(false);
                    this.last_click = Some(now);
                    if dbl && store::settings_snapshot().double_click_fullscreen {
                        crate::ui::app::toggle_fullscreen(window, cx);
                        // undo the pause toggle from the first click
                        this.player.update(cx, |p, cx| p.toggle_pause(cx));
                    } else {
                        this.player.update(cx, |p, cx| p.toggle_pause(cx));
                    }
                    this.poke(cx);
                })),
        );

        if !mini && !audio_only {
            if let Some(layer) = self.render_annotations(time, vsize, aspect, full_height, cx) {
                root = root.child(layer);
            }
        }

        let player = self.player.read(cx);
        let feedback = match player.keyboard_feedback() {
            Some(KeyboardFeedback::Volume(volume)) => {
                Some(("volume-2", tf!("{0}%", volume.round())))
            }
            Some(KeyboardFeedback::Seek(seconds)) => {
                let icon = if seconds < 0.0 {
                    "arrow-left"
                } else {
                    "arrow-right"
                };
                let seconds = (seconds * 10.0).round() / 10.0;
                let label = if seconds == 0.0 {
                    "0".into()
                } else {
                    format!("{seconds:+}")
                };
                Some((icon, tf!("{0} s", label)))
            }
            None if player.boost.is_some() => Some(("fast-forward", "2x".into())),
            None => None,
        };
        if let Some((feedback_icon, text)) = feedback {
            root = root.child(
                div()
                    .absolute()
                    .top_4()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .px_3()
                            .py_1()
                            .rounded_full()
                            .bg(hsla(0., 0., 0., 0.6))
                            .text_color(white())
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text)
                            .child(icon(feedback_icon).size_4().text_color(white())),
                    ),
            );
        }

        // loading / error overlays
        if let Some(e) = error {
            let retry_player = self.player.clone();
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .p_6()
                    .when(mini, |d| d.rounded_t(radius))
                    .bg(hsla(0., 0., 0., 0.85))
                    .child(icon("circle-alert").size_10().text_color(white()))
                    .child(
                        div()
                            .text_color(white())
                            .text_center()
                            .max_w(px(560.))
                            .text_sm()
                            .child(playback_error_message(&e)),
                    )
                    .when(!mini, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .justify_center()
                                .gap_2()
                                .child(
                                    div()
                                        .id("retry")
                                        .px_4()
                                        .py_2()
                                        .rounded_full()
                                        .bg(white())
                                        .text_color(black())
                                        .text_sm()
                                        .cursor_pointer()
                                        .child(translate("Retry"))
                                        .on_click(move |_, _, cx| {
                                            cx.stop_propagation();
                                            retry_player.update(cx, |p, cx| {
                                                if let Some(v) = p.video.clone() {
                                                    let t = p.time;
                                                    p.play(v, Some(t), cx);
                                                }
                                            });
                                        }),
                                )
                                .when_some(video.as_ref(), |buttons, video| {
                                    let id = crate::api::http::urlencode(&video.id);
                                    let url = format!("https://www.youtube.com/watch?v={id}");
                                    buttons.child(
                                        div()
                                            .id("playback-open-youtube")
                                            .px_4()
                                            .py_2()
                                            .rounded_full()
                                            .bg(hsla(0., 0., 1., 0.15))
                                            .text_color(white())
                                            .text_sm()
                                            .cursor_pointer()
                                            .child(translate("Open on YouTube"))
                                            .on_click(move |_, _, cx| {
                                                cx.stop_propagation();
                                                let _ = open::that_detached(&url);
                                            }),
                                    )
                                }),
                        )
                    }),
            );
        } else if loading {
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        icon("loader-circle")
                            .size_12()
                            .text_color(white())
                            .with_animation(
                                "player-spin",
                                Animation::new(Duration::from_millis(900)).repeat(),
                                |svg, d| {
                                    svg.with_transformation(Transformation::rotate(percentage(d)))
                                },
                            ),
                    ),
            );
        }

        if mini {
            return root
                .child(self.render_mini_controls(show, paused, time, duration, radius, cx))
                .into_any_element();
        }

        if let Some(video) = video.filter(|v| ui.shorts && !self.pip && v.is_short) {
            root = root.child(
                icon_button("sh-download", "download", cx)
                    .absolute()
                    .top_3()
                    .right_3()
                    .bg(p.chip)
                    .occlude()
                    .tooltip(|window, cx| {
                        component::tooltip::Tooltip::new(translate("Download")).build(window, cx)
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |ev, window, cx| {
                        cx.stop_propagation();
                        open_menu(
                            ev.position(),
                            download_menu_items(&video, ev.position()),
                            window,
                            cx,
                        );
                    }),
            );
        }

        // SponsorBlock prompt / highlight
        let pl = self.player.read(cx);
        let prompt = pl.sb_prompt.clone();
        let highlight = pl
            .highlight()
            .cloned()
            .filter(|h| pl.time < h.start && pl.time < 30.0);
        if let Some(seg) = prompt {
            let pp = self.player.clone();
            let end = seg.end;
            root = root.child(
                div()
                    .id("sb-skip")