use super::*;
use menus::Menu;
use rustify_player::{UpcomingItem, UpcomingSource};
use std::hash::{Hash, Hasher};
use worker::{FPS, VH, VW};
const CANVAS_RETRY_DELAYS: [f64; 3] = [1.5, 4., 10.];
struct QueueEntry {
    snapshot: usize,
    key: String,
    item: UpcomingItem,
}
impl Hash for QueueEntry {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}
fn canvas_retry_delay(failures: u32) -> f64 {
    CANVAS_RETRY_DELAYS[(failures.saturating_sub(1) as usize).min(CANVAS_RETRY_DELAYS.len() - 1)]
}
pub fn stream_badge(format_label: &str) -> Option<&'static str> {
    if format_label.starts_with("FLAC ") {
        Some(tr("Lossless"))
    } else if format_label.starts_with("Ogg Vorbis 320") {
        Some(tr("320 kbps"))
    } else if format_label.starts_with("Ogg Vorbis 160") {
        Some(tr("160 kbps"))
    } else if format_label.starts_with("Ogg Vorbis 96") {
        Some(tr("96 kbps"))
    } else {
        None
    }
}
#[derive(Default)]
pub struct Movie {
    pub uri: String,
    pub available: Option<bool>,
    pub info: Option<canvas::CanvasInfo>,
    pub meta_task: Option<tokio::task::JoinHandle<()>>,
    pub task: Option<tokio::task::JoinHandle<()>>,
    pub frames: Vec<Arc<Vec<u8>>>,
    pub start: f64,
    pub last_visible: f64,
    pub token: u64,
    pub meta_retry_at: f64,
    pub meta_failures: u32,
    pub video_retry_at: f64,
    pub video_failures: u32,
    tex: Option<ImageId>,
    last: usize,
}
impl Movie {
    pub fn busy(&self) -> bool {
        self.meta_task.is_some() || self.task.is_some()
    }
    pub fn clear(&mut self, ctx: &mut Context) {
        if let Some(t) = self.meta_task.take() {
            t.abort()
        }
        self.release_video(ctx);
        let token = self.token;
        *self = Self::default();
        self.token = token;
    }
    pub fn release_video(&mut self, ctx: &mut Context) {
        if let Some(t) = self.task.take() {
            t.abort()
        }
        if let Some(id) = self.tex.take() {
            ctx.remove_image(id)
        }
        self.frames.clear();
        self.last = 0;
        self.video_retry_at = 0.;
        self.video_failures = 0;
    }
    pub fn next_token(&mut self) -> u64 {
        self.token = self.token.wrapping_add(1).max(1);
        self.token
    }
    pub fn meta_due(&self, now: f64) -> bool {
        now >= self.meta_retry_at
    }
    pub fn video_due(&self, now: f64) -> bool {
        now >= self.video_retry_at
    }
    pub fn meta_loaded(&mut self, info: canvas::CanvasInfo) {
        self.info = Some(info);
        self.available = Some(true);
        self.meta_failures = 0;
        self.meta_retry_at = 0.;
    }
    pub fn meta_missing(&mut self) {
        self.info = None;
        self.available = Some(false);
        self.meta_failures = 0;
        self.meta_retry_at = 0.;
    }
    pub fn meta_failed(&mut self, now: f64) {
        self.info = None;
        self.available = None;
        self.meta_failures = self.meta_failures.saturating_add(1);
        self.meta_retry_at = now + canvas_retry_delay(self.meta_failures);
    }
    pub fn video_loaded(&mut self, now: f64, frames: Vec<Arc<Vec<u8>>>) {
        self.frames = frames;
        self.available = Some(true);
        self.video_failures = 0;
        self.video_retry_at = 0.;
        self.start = now;
        self.last = 0;
    }
    pub fn video_failed(&mut self, now: f64) {
        self.frames.clear();
        self.last = 0;
        self.video_failures = self.video_failures.saturating_add(1);
        if self.video_failures >= 3 {
            self.available = Some(false);
            self.video_retry_at = f64::INFINITY;
        } else {
            self.video_retry_at = now + canvas_retry_delay(self.video_failures);
        }
    }
    pub fn light(&self) -> Option<(Color, Color)> {
        let data = self.frames.get(self.last)?;
        let w = VW as usize;
        let h = VH as usize;
        let sample = |ox: usize| {
            let (mut y, mut u, mut v) = (0., 0., 0.);
            for j in 0..8 {
                for i in 0..8 {
                    let row = (j * 2 + 1) * h / 16;
                    let col = ox + (i * 2 + 1) * w / 32;
                    let uv = w * h + row / 2 * w + (col & !1);
                    y += data[row * w + col] as f32;
                    u += data[uv] as f32;
                    v += data[uv + 1] as f32
                }
            }
            let (y, u, v) = (y / 64., (u / 64. - 128.) * 1.72, (v / 64. - 128.) * 1.72);
            let channel = |x: f32| x.clamp(0., 255.) as u32;
            Color::hex(
                (channel(y + 1.57 * v) << 16)
                    | (channel(y - 0.18 * u - 0.47 * v) << 8)
                    | channel(y + 1.85 * u),
            )
        };
        Some((sample(0), sample(w / 2)))
    }
    pub fn draw(&mut self, ui: &mut Ui, a: Rect, playing: bool) {
        if self.frames.is_empty() {
            return;
        }
        if playing {
            let dt = (ui.ctx.time - self.start) * FPS;
            ui.ctx.request_repaint_after(Duration::from_secs_f64(
                ((1. - dt.fract()) / FPS).max(0.005),
            ))
        } else {
            self.start = ui.ctx.time - self.last as f64 / FPS
        }
        let idx = if playing {
            ((ui.ctx.time - self.start) * FPS) as usize % self.frames.len()
        } else {
            self.last
        };
        if idx != self.last || self.tex.is_none() {
            self.tex = ui
                .ctx
                .upload_nv12(self.tex, VW, VH, self.frames[idx].clone());
            self.last = idx
        }
        if let Some(id) = self.tex {
            let mut p = ui.painter();
            let mask = p.add_mask(a, 30., false, Default::default());
            p.with_mask(mask, |p| p.video_nv12(a, id, VW, VH))
        }
    }
}
fn displayed_progress(position_ms: u64, duration_ms: u64, seek: Option<f32>) -> f32 {
    if let Some(seek) = seek {
        return seek.clamp(0., 1.);
    }
    // Match the normal 8 Hz playback tick so a 60 fps lyric sweep does not
    // redraw the distant progress bar and its glass every frame.
    let ms = position_ms / 125 * 125;
    (ms as f32 / duration_ms.max(1) as f32).clamp(0., 1.)
}
pub fn active_line(l: &lyrics::Lyrics, ms: u64) -> Option<usize> {
    if l.sync_type == "UNSYNCED" {
        return None;
    }
    l.lines.partition_point(|x| x.start_ms <= ms).checked_sub(1)
}
impl Desk {
    pub fn progress(&mut self, ui: &mut Ui, a: Rect) {
        let duration = self.audio.duration_ms.max(1);
        let mut pos = displayed_progress(self.audio.position_ms, duration, self.v.seek);
        if css::is_text_layout() {
            let bar_h = 15.;
            let bar = rect(a.left(), a.center().y - bar_h * 0.5, a.width().max(20.), bar_h);
            let hit_rect = rect(a.left(), a.top(), a.width().max(20.), a.height().max(22.));
            let id = ui.make_id("seek-text");
            let mut r = ui.interact(id, hit_rect, Sense::Drag);
            ui.ctx.focusable(id);
            if r.hovered || r.held {
                ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
            }
            let before = pos;
            if (r.pressed || r.held) && bar.width() > 1. {
                if let Some(p) = r.pointer {
                    pos = ((p.x - bar.left()) / bar.width()).clamp(0., 1.);
                }
            }
            if r.focused {
                let step = (5_000. / duration as f32).clamp(0.01, 0.1);
                if ui.ctx.input.take_key(Key::Right) {
                    pos = (pos + step).clamp(0., 1.);
                    r.changed = true;
                }
                if ui.ctx.input.take_key(Key::Left) {
                    pos = (pos - step).clamp(0., 1.);
                    r.changed = true;
                }
            }
            if (pos - before).abs() > 1e-5 {
                r.changed = true;
            }
            if r.held {
                self.v.seek = Some(pos);
            }
            if r.released || (r.changed && !r.held) {
                self.v.seek = None;
                if self.audio.duration_ms > 0 {
                    self.seek_active((self.audio.duration_ms as f32 * pos) as u64);
                }
            }
            let elapsed_ms = if self.audio.duration_ms > 0 {
                (self.audio.duration_ms as f32 * pos) as u64
            } else {
                0
            };
            let rem_ms = self.audio.duration_ms.saturating_sub(elapsed_ms);
            let stamp = format!("{} / -{}", format_ms(elapsed_ms), format_ms(rem_ms));
            let fill_w = if self.audio.duration_ms > 0 {
                (bar.width() * pos).clamp(0., bar.width())
            } else {
                0.
            };
            let split_x = (bar.left() + fill_w).round();
            let style = TextStyle::new(11.5).weight(Weight::Bold);
            let layout = ui.layout_text(&stamp, &style);
            let text_pos = vec2(
                (bar.center().x - layout.size.x * 0.5).round(),
                (bar.center().y - layout.size.y * 0.5).round(),
            );
            {
                let mut p = ui.painter();
                p.fill(bar, Corner::Radius(0.), css::text_highlight());
                if fill_w > 0.5 {
                    p.fill(
                        rect(bar.left(), bar.top(), fill_w, bar.height()),
                        Corner::Radius(0.),
                        css::text_active_accent(),
                    );
                }
                if r.hovered || r.held {
                    p.fill(
                        rect((split_x - 1.).clamp(bar.left(), bar.right() - 2.), bar.top(), 2., bar.height()),
                        Corner::Radius(0.),
                        css::text_fg(),
                    );
                }
            }
            let clip_left = ui
                .clip
                .intersect(rect(bar.left(), bar.top(), (split_x - bar.left()).max(0.), bar.height()));
            if clip_left.width() > 0.5 && clip_left.height() > 0.5 {
                let mut p = ui.ctx.painter(ui.layer, clip_left);
                p.opacity = ui.opacity;
                p.text(text_pos, &layout, css::text_bg());
            }
            let clip_right = ui
                .clip
                .intersect(rect(split_x, bar.top(), (bar.right() - split_x).max(0.), bar.height()));
            if clip_right.width() > 0.5 && clip_right.height() > 0.5 {
                let mut p = ui.ctx.painter(ui.layer, clip_right);
                p.opacity = ui.opacity;
                p.text(text_pos, &layout, css::text_active_accent());
            }
            ui.focus_ring(id, bar, Corner::Radius(0.));
            return;
        }
        let pad = if duration >= 3600000 { 62. } else { 46. };
        let b = sub(a, pad, 0., a.width() - 2. * pad, 32.);
        let r = ui.in_rect("seek", b, |ui| {
            ui.add(
                Slider::new(&mut pos, 0.0..=1.0)
                    .tracking()
                    .scale(0.52)
                    .width(b.width())
                    .tint(WHITE)
                    .track_color(Color::white(0.18)),
            )
        });
        if r.held {
            self.v.seek = Some(pos)
        }
        if r.released || r.changed && !r.held {
            self.v.seek = None;
            if duration > 0 {
                self.seek_active((duration as f32 * pos) as u64)
            }
        }
        center(
            ui,
            sub(a, 0., 0., pad, 32.),
            &format_ms((duration as f32 * pos) as u64),
            12.,
            Weight::Medium,
            MUTED,
        );
        center(
            ui,
            sub(a, a.width() - pad, 0., pad, 32.),
            &format_ms(duration),
            12.,
            Weight::Medium,
            MUTED,
        )
    }
    fn remote_volume_locked(&self) -> bool {
        self.remote_target().is_some_and(|id| {
            self.v
                .connect
                .cluster
                .as_ref()
                .and_then(|c| c.active())
                .is_some_and(|d| d.id == id && d.disable_volume)
        })
    }
    pub fn mute(&mut self) {
        if self.remote_volume_locked() {
            return;
        }
        let volume = self.extra.toggle_mute(self.audio.volume);
        self.set_volume_active(volume);
    }
    pub fn volume(&mut self, ui: &mut Ui, a: Rect) {
        let remote = self.remote_target().map(str::to_owned);
        let locked = self.remote_volume_locked();
        let mut v = remote
            .as_deref()
            .and_then(|id| {
                self.v
                    .connect_volume
                    .as_ref()
                    .filter(|rv| rv.target == id)
                    .map(|rv| rv.value)
            })
            .unwrap_or(self.audio.volume);
        let (speaker, label) = if v == 0.0 {
            (Icon::VolumeX, tr("Unmute  ·  M"))
        } else if v < 0.5 {
            (Icon::VolumeLow, tr("Mute  ·  M"))
        } else {
            (Icon::Volume, tr("Mute  ·  M"))
        };
        let mute = ui.add_enabled(!locked, |ui| {
            icon(
                ui,
                "mute",
                sub(a, 0., (a.height() - 28.) * 0.5, 28., 28.),
                speaker,
                label,
                false,
            )
        });
        if mute {
            self.mute()
        }
        if a.width() <= 54. {
            return;
        }
        if css::is_text_layout() {
            let b = sub(a, 32., (a.height() - 22.) * 0.5, (a.width() - 32.).max(18.), 22.);
            let id = ui.make_id("volume-text");
            let r = ui.interact(id, b, Sense::Drag);
            ui.ctx.focusable(id);
            let mut changed = false;
            if !locked {
                if r.hovered || r.held {
                    ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
                }
                if (r.pressed || r.held) && b.width() > 1. {
                    if let Some(p) = r.pointer {
                        let next = ((p.x - b.left()) / b.width()).clamp(0., 1.);
                        if (next - v).abs() > 1e-4 {
                            v = next;
                            changed = true;
                        }
                    }
                }
                if r.focused {
                    if ui.ctx.input.take_key(Key::Right) || ui.ctx.input.take_key(Key::Up) {
                        v = (v + 0.05).clamp(0., 1.);
                        changed = true;
                    }
                    if ui.ctx.input.take_key(Key::Left) || ui.ctx.input.take_key(Key::Down) {
                        v = (v - 0.05).clamp(0., 1.);
                        changed = true;
                    }
                }
                let wheel = ui.scroll_wheel(ui.make_id("volume-wheel"), b, false, true);
                if wheel.y != 0.0 {
                    let next = (v + wheel.y / 56.0 * 0.05).clamp(0.0, 1.0);
                    if (next - v).abs() > 1e-4 {
                        v = next;
                        changed = true;
                    }
                }
            }
            let cy = b.center().y;
            let fill_x = b.left() + b.width() * v;
            let dash: f32 = 4.;
            let gap: f32 = 3.;
            let mut x = b.left();
            {
                let mut p = ui.painter();
                while x < b.right() {
                    let w = dash.min(b.right() - x);
                    let col = if x + w * 0.5 <= fill_x {
                        css::text_accent()
                    } else {
                        css::text_border_inactive().fade(0.55)
                    };
                    p.fill(rect(x, cy - 1., w, 2.), Corner::Radius(0.), col);
                    x += dash + gap;
                }
                if !locked && (r.hovered || r.held) {
                    p.fill(
                        rect((fill_x - 1.).clamp(b.left(), b.right() - 2.), cy - 6., 2., 12.),
                        Corner::Radius(0.),
                        css::text_fg(),
                    );
                }
            }
            ui.focus_ring(id, b, Corner::Radius(0.));
            if changed {
                if let Some(target) = remote {
                    let now = ui.ctx.time;
                    if let Some(rv) = self.v.connect_volume.as_mut() {
                        rv.target = target.clone();
                        rv.value = v;
                        rv.changed_at = now;
                    } else {
                        self.v.connect_volume = Some(RemoteVolume {
                            target,
                            value: v,
                            changed_at: now,
                            sent_at: f64::NEG_INFINITY,
                        });
                    }
                } else {
                    self.player.set_volume(v);
                }
            }
            return;
        }
        if a.width() <= 81. {
            return;
        }
        let b = sub(a, 36., 1., a.width() - 36., 32.);
        let changed = ui.in_rect("volume", b, |ui| {
            let mut changed = ui
                .add_enabled(!locked, |ui| {
                    ui.add(
                        Slider::new(&mut v, 0.0..=1.0)
                            .scale(0.59)
                            .width(b.width())
                            .tint(WHITE)
                            .track_color(Color::white(0.18)),
                    )
                })
                .changed();
            if !locked {
                let wheel = ui.scroll_wheel(ui.make_id("volume-wheel"), b, false, true);
                if wheel.y != 0.0 {
                    let next = (v + wheel.y / 56.0 * 0.05).clamp(0.0, 1.0);
                    if next != v {
                        v = next;
                        changed = true;
                    }
                }
            }
            changed
        });
        if changed {
            if let Some(target) = remote {
                let now = ui.ctx.time;
                if let Some(rv) = self.v.connect_volume.as_mut() {
                    rv.target = target.clone();
                    rv.value = v;
                    rv.changed_at = now;
                } else {
                    self.v.connect_volume = Some(RemoteVolume {
                        target,
                        value: v,
                        changed_at: now,
                        sent_at: f64::NEG_INFINITY,
                    });
                }
            } else {
                self.player.set_volume(v)
            }
        }
    }
    fn expand_player(&mut self, now: f64) {
        self.v.expanded ^= true;
        if self.v.expanded {
            self.v.stage.reset = true;
            self.v.stage.jump = false;
            if self.v.pane == Pane::Lyrics {
                self.show_mode(1, now)
            }
            self.v.pane = Pane::None;
        } else {
            self.v.fullscreen = false
        }
    }
    fn bar_text(&mut self, ui: &mut Ui, a: Rect) {
        let audio = self.audio.clone();
        let w = a.width();
        let small = w < 920.;
        let cx = a.center().x;
        let row_top = a.top() + 12.;
        let controls_left = cx - 98.;
        let controls_right = cx + 98.;
        let cover = rect(a.left() + 12., row_top + 2., 36., 36.);
        if let Some(t) = &audio.now_playing {
            if t.narration.is_some() {
                dj::artwork(ui, cover, &audio);
            } else {
                self.cover(ui, cover, &t.art, false, Icon::Music);
            }
            if hit(ui, "full", cover, tr("Now Playing")).0.clicked() {
                self.expand_player(ui.ctx.time);
            }
            let show_like =
                !small && t.narration.is_none() && !local_files::is_local_uri(&t.uri);
            let like_reserve = if show_like { 34. } else { 8. };
            let text_left = cover.right() + 10.;
            let tw = (controls_left - text_left - like_reserve).max(24.);
            let title_rect = rect(text_left, row_top + 1., tw, 19.);
            let ar_rect = rect(text_left, row_top + 20., tw, 18.);
            let (r, h) = hit(ui, "title", title_rect, &t.title);
            text(
                ui,
                title_rect,
                &t.title,
                13.,
                Weight::Bold,
                css::text_fg().lerp(css::text_active_accent(), h),
            );
            if r.clicked() {
                self.expand_player(ui.ctx.time);
            }
            self.v
                .right_targets
                .push((cover.union(title_rect).union(ar_rect), Menu::track(t.clone(), None)));
            let mut artist_targets = Vec::new();
            let bar_artists = if t.explicit {
                let x = ar_rect.left() + explicit_badge(ui, sub(ar_rect, 0., 0., 16., ar_rect.height()));
                rect(x, ar_rect.top(), (ar_rect.right() - x).max(0.), ar_rect.height())
            } else {
                ar_rect
            };
            let artist_hit = artist_links(
                ui,
                ui.make_id("bar-artists"),
                bar_artists,
                &t.artists,
                &t.artist_names,
                12.,
                Weight::Regular,
                MUTED,
                &mut artist_targets,
            );
            for (rect, artist) in artist_targets {
                self.v.right_targets.push((rect, Menu::artist(artist)));
            }
            let mut artist_menu = false;
            if let Some(hit) = artist_hit {
                if hit.secondary {
                    self.popup(ui.ctx, Menu::artist(hit.artist));
                    artist_menu = true;
                } else {
                    self.open(ui.ctx, &hit.artist.uri);
                }
            }
            let secondary = self.v.menu.is_none()
                && !artist_menu
                && (r.secondary_clicked
                    || ui.ctx.input.secondary_clicked
                        && ui.ctx.input.pointer.is_some_and(|p| {
                            cover.contains(p) || title_rect.contains(p) || ar_rect.contains(p)
                        }));
            if show_like {
                let title_w = ui.ctx.measure(&t.title, 13., Weight::Bold).x;
                let artist_w = ui.ctx.measure(&t.artist_names, 12., Weight::Regular).x;
                let content_w = title_w.max(artist_w).min(tw);
                let like_x = (text_left + content_w + 10.).min(controls_left - 30.);
                if icon(
                    ui,
                    "fav",
                    rect(like_x, row_top + 6., 28., 28.),
                    Icon::Heart,
                    tr("Like"),
                    self.saved(&t.uri),
                ) {
                    self.like(ui.ctx, t);
                }
            }
            if secondary && t.narration.is_none() {
                self.popup(ui.ctx, Menu::track(t.clone(), None));
            }
        } else {
            self.cover(ui, cover, &ImageSet::default(), false, Icon::Heart);
            let text_left = cover.right() + 10.;
            let tw = (controls_left - text_left - 8.).max(24.);
            text(
                ui,
                rect(text_left, row_top + 1., tw, 19.),
                tr("Liked Songs"),
                13.,
                Weight::Bold,
                css::text_fg(),
            );
            text(
                ui,
                rect(text_left, row_top + 20., tw, 18.),
                tr("Ready to play"),
                12.,
                Weight::Regular,
                css::text_muted(),
            );
            if hit(ui, "liked", cover, tr("Liked Songs")).0.clicked() {
                self.go(Route::item(LIKED));
            }
        }
        let cy = row_top + 20.;
        let play_rect = Rect::from_center_size(vec2(cx, cy), vec2(32., 28.));
        let play_loading = audio.audio_loading || self.v.pending_play.is_some();
        if play_loading {
            ui.in_rect("play-wait", play_rect.shrink(6.), |ui| {
                ui.add(Spinner::new().size(15.).color(css::text_active_accent()));
            });
        } else if icon(
            ui,
            "play",
            play_rect,
            if audio.is_playing() { Icon::Pause } else { Icon::Play },
            if audio.is_playing() { tr("Pause") } else { tr("Play") },
            false,
        ) {
            self.toggle();
        }
        for (dx, i, s, on) in [
            (-76., Icon::Shuffle, tr("Shuffle"), audio.shuffle),
            (-38., Icon::Backward, tr("Previous"), false),
            (38., Icon::Forward, tr("Next"), false),
            (
                76.,
                if audio.repeat == RepeatMode::Track {
                    Icon::RepeatOne
                } else {
                    Icon::Repeat
                },
                tr("Repeat"),
                audio.repeat != RepeatMode::Off,
            ),
        ] {
            if audio.context_uri == rustify_core::dj::URI
                && matches!(i, Icon::Shuffle | Icon::Repeat | Icon::RepeatOne)
            {
                if dx > 0.
                    && audio
                        .now_playing
                        .as_ref()
                        .is_some_and(|t| t.narration.is_some())
                    && icon(
                        ui,
                        "skip-dj",
                        Rect::from_center_size(vec2(cx + dx, cy), vec2(28., 28.)),
                        Icon::Music,
                        tr("Skip speech"),
                        false,
                    )
                {
                    self.dj_skip_speech(ui.ctx);
                }
                continue;
            }
            if icon(
                ui,
                s,
                Rect::from_center_size(vec2(cx + dx, cy), vec2(28., 28.)),
                i,
                s,
                on,
            ) {
                match i {
                    Icon::Shuffle => self.toggle_shuffle_active(),
                    Icon::Backward => self.skip(-1),
                    Icon::Forward => self.skip(1),
                    _ => self.cycle_repeat_active(),
                }
            }
        }
        let right_edge = a.right() - 12.;
        let avail_right = (right_edge - controls_right - 8.).max(0.);
        let expand_rect = rect(right_edge - 28., cy - 14., 28., 28.);
        let expand_on = self.v.expanded;
        if icon(
            ui,
            tr("Now Playing"),
            expand_rect,
            if expand_on { Icon::ArrowsIn } else { Icon::ArrowsOut },
            tr("Now Playing"),
            expand_on,
        ) {
            self.expand_player(ui.ctx.time);
        }
        let show_details = !small && avail_right >= 280.;
        let aux_count = if show_details { 4 } else { 3 };
        let aux_w = aux_count as f32 * 28.;
        let vol_w = (avail_right - 34. - aux_w - 16.).clamp(28., 116.);
        let vol_x = expand_rect.left() - 6. - vol_w;
        self.volume(ui, rect(vol_x, cy - 14., vol_w, 28.));
        let mut ax = vol_x - 6. - aux_w;
        if ax - 34. > controls_right {
            self.dj_button(rect(ax - 34., cy - 14., 28., 28.));
        }
        for (i, s, on) in [
            (
                Icon::TrackDetails,
                tr("Track details"),
                self.v.pane == Pane::Details,
            ),
            (
                Icon::Lyrics,
                tr("Lyrics"),
                self.v.pane == Pane::Lyrics || self.v.expanded && self.v.stage.mode == 1,
            ),
            (Icon::MusicQueue, tr("Queue"), self.v.pane == Pane::Queue),
            (Icon::Connect, tr("Connect"), self.v.pane == Pane::Connect),
        ] {
            if i == Icon::TrackDetails && !show_details {
                continue;
            }
            if ax >= controls_right {
                let b = rect(ax, cy - 14., 28., 28.);
                if icon(ui, s, b, i, s, on) {
                    match i {
                        Icon::TrackDetails => {
                            self.v.pane = if on { Pane::None } else { Pane::Details };
                        }
                        Icon::Connect => {
                            self.v.pane = if on {
                                Pane::None
                            } else {
                                self.connect.refresh();
                                Pane::Connect
                            };
                        }
                        Icon::Lyrics if self.v.expanded => {
                            self.show_mode(if self.v.stage.mode == 1 { 0 } else { 1 }, ui.ctx.time);
                        }
                        Icon::Lyrics => self.v.pane = if on { Pane::None } else { Pane::Lyrics },
                        Icon::MusicQueue => self.v.pane = if on { Pane::None } else { Pane::Queue },
                        _ => {}
                    }
                }
            }
            ax += 28.;
        }
        self.progress(ui, rect(a.left() + 12., a.bottom() - 25., (w - 24.).max(40.), 20.));
    }

    pub fn bar(&mut self, ui: &mut Ui, a: Rect) {
        if css::is_text_layout() {
            self.bar_text(ui, a);
            return;
        }
        let audio = self.audio.clone();
        let w = a.width();
        let small = w < 930.;
        let x = a.center().x - if small { 13. } else { 0. };
        let width = (w * 0.37).clamp(267., 600.);
        let edge = x - width * 0.5;
        let cover = sub(a, 15., 15., 64., 64.);
        if let Some(t) = &audio.now_playing {
            let old = self.v.bar_old.clone();
            let sign = self.v.bar_sign;
            let ease = if old.is_some() && !self.extra.reduce {
                stage::phase(ui.ctx.time, self.v.bar_since, 0.34)
            } else {
                1.
            };
            let sliding = ease < 1. && old.is_some();
            if sliding {
                ui.ctx.request_repaint();
            }
            if sliding {
                if ease < 0.5 {
                    if let Some(old) = &old {
                        let p = (ease / 0.5).clamp(0., 1.);
                        let ang = p * std::f32::consts::FRAC_PI_2;
                        let c = vec2(
                            cover.center().x - sign * cover.width() * 0.10 * ang.sin(),
                            cover.center().y,
                        );
                        let cb = Rect::from_center_size(
                            c,
                            vec2(
                                cover.width() * ang.cos().max(0.03),
                                cover.height() * (1. - 0.05 * ang.sin()),
                            ),
                        );
                        self.cover_squashed(
                            ui,
                            cb,
                            &old.art,
                            false,
                            Icon::Music,
                            1.,
                            ang.sin() * 0.4,
                        );
                    }
                } else {
                    let q = ((ease - 0.5) / 0.5).clamp(0., 1.);
                    let ang = (1. - q) * std::f32::consts::FRAC_PI_2;
                    let c = vec2(
                        cover.center().x + sign * cover.width() * 0.10 * ang.sin(),
                        cover.center().y,
                    );
                    let cb = Rect::from_center_size(
                        c,
                        vec2(
                            cover.width() * ang.cos().max(0.03),
                            cover.height() * (1. - 0.05 * ang.sin()),
                        ),
                    );
                    self.cover_squashed(ui, cb, &t.art, false, Icon::Music, 1., ang.sin() * 0.32);
                }
            } else if t.narration.is_some() {
                dj::artwork(ui, cover, &audio);
            } else {
                self.cover(ui, cover, &t.art, false, Icon::Music);
            }
            if hit(ui, "full", cover, tr("Now Playing")).0.clicked() {
                self.expand_player(ui.ctx.time)
            }
            let tw = edge - a.left() - if small { 95. } else { 141. };
            let title = sub(a, 92., 17., tw, 28.);
            let ar = sub(a, 92., 45., tw, 26.);
            let mut secondary = false;
            if sliding {
                let clip = ui.clip;
                let base = ui.opacity;
                let dx_old = -sign * 26. * ease;
                let dx_new = sign * 26. * (1. - ease);
                let old_alpha = (1. - ease).clamp(0., 1.);
                let new_alpha = ease.clamp(0., 1.);
                ui.clip = clip.intersect(title);
                if let Some(old) = &old {
                    ui.opacity = base * old_alpha;
                    text(
                        ui,
                        title.translate(vec2(dx_old, 0.)),
                        &old.title,
                        16.,
                        Weight::Semibold,
                        WHITE,
                    );
                }
                ui.opacity = base * new_alpha;
                text(
                    ui,
                    title.translate(vec2(dx_new, 0.)),
                    &t.title,
                    16.,
                    Weight::Semibold,
                    WHITE,
                );
                ui.clip = clip.intersect(ar);
                if let Some(old) = &old {
                    ui.opacity = base * old_alpha;
                    text(
                        ui,
                        ar.translate(vec2(dx_old, 0.)),
                        &old.artist_names,
                        14.,
                        Weight::Regular,
                        MUTED,
                    );
                }
                ui.opacity = base * new_alpha;
                text(
                    ui,
                    ar.translate(vec2(dx_new, 0.)),
                    &t.artist_names,
                    14.,
                    Weight::Regular,
                    MUTED,
                );
                ui.opacity = base;
                ui.clip = clip;
            } else {
                let (r, h) = hit(ui, "title", title, &t.title);
                text(
                    ui,
                    title,
                    &t.title,
                    16.,
                    Weight::Semibold,
                    WHITE.lerp(ACCENT, h),
                );
                if r.clicked() {
                    self.expand_player(ui.ctx.time)
                }
                self.v
                    .right_targets
                    .push((cover.union(title).union(ar), Menu::track(t.clone(), None)));
                let mut artist_targets = Vec::new();
                let bar_artists = if t.explicit {
                    let x = ar.left() + explicit_badge(ui, sub(ar, 0., 0., 17., ar.height()));
                    rect(x, ar.top(), (ar.width() - 22.).max(0.), ar.height())
                } else {
                    ar
                };
                let artist_hit = artist_links(
                    ui,
                    ui.make_id("bar-artists"),
                    bar_artists,
                    &t.artists,
                    &t.artist_names,
                    14.,
                    Weight::Regular,
                    MUTED,
                    &mut artist_targets,
                );
                for (rect, artist) in artist_targets {
                    self.v.right_targets.push((rect, Menu::artist(artist)));
                }
                let mut artist_menu = false;
                if let Some(hit) = artist_hit {
                    if hit.secondary {
                        self.popup(ui.ctx, Menu::artist(hit.artist));
                        artist_menu = true;
                    } else {
                        self.open(ui.ctx, &hit.artist.uri);
                    }
                }
                secondary = self.v.menu.is_none()
                    && !artist_menu
                    && (r.secondary_clicked
                        || ui.ctx.input.secondary_clicked
                            && ui.ctx.input.pointer.is_some_and(|p| {
                                cover.contains(p) || title.contains(p) || ar.contains(p)
                            }));
            }
            if !small
                && t.narration.is_none()
                && !local_files::is_local_uri(&t.uri)
                && icon(
                    ui,
                    "fav",
                    rect(edge - 44., a.top() + 28., 38., 38.),
                    Icon::Heart,
                    tr("Like"),
                    self.saved(&t.uri),
                )
            {
                self.like(ui.ctx, t)
            }
            if secondary && t.narration.is_none() {
                self.popup(ui.ctx, Menu::track(t.clone(), None))
            }
        } else {
            self.cover(ui, cover, &ImageSet::default(), false, Icon::Heart);
            let tw = edge - a.left() - 94.;
            text(
                ui,
                sub(a, 92., 17., tw, 28.),
                tr("Liked Songs"),
                16.,
                Weight::Semibold,
                WHITE,
            );
            text(
                ui,
                sub(a, 92., 45., tw, 26.),
                tr("Ready to play"),
                14.,
                Weight::Regular,
                MUTED,
            );
            if hit(ui, "liked", cover, tr("Liked Songs")).0.clicked() {
                self.go(Route::item(LIKED))
            }
        }
        let y = a.top() + 11.;
        if play(
            ui,
            "play",
            rect(x - 22., y, 44., 44.),
            audio.is_playing(),
            audio.audio_loading || self.v.pending_play.is_some(),
        ) {
            self.toggle()
        }
        for (dx, i, s, on) in [
            (-110., Icon::Shuffle, tr("Shuffle"), audio.shuffle),
            (-57., Icon::Backward, tr("Previous"), false),
            (57., Icon::Forward, tr("Next"), false),
            (
                110.,
                if audio.repeat == RepeatMode::Track {
                    Icon::RepeatOne
                } else {
                    Icon::Repeat
                },
                tr("Repeat"),
                audio.repeat != RepeatMode::Off,
            ),
        ] {
            if audio.context_uri == rustify_core::dj::URI
                && matches!(i, Icon::Shuffle | Icon::Repeat | Icon::RepeatOne)
            {
                if dx > 0.
                    && audio
                        .now_playing
                        .as_ref()
                        .is_some_and(|t| t.narration.is_some())
                    && icon(
                        ui,
                        "skip-dj",
                        rect(x + dx - 19., y + 3., 38., 38.),
                        Icon::Music,
                        tr("Skip speech"),
                        false,
                    )
                {
                    self.dj_skip_speech(ui.ctx);
                }
                continue;
            }
            if icon(ui, s, rect(x + dx - 19., y + 3., 38., 38.), i, s, on) {
                match i {
                    Icon::Shuffle => self.toggle_shuffle_active(),
                    Icon::Backward => self.skip(-1),
                    Icon::Forward => self.skip(1),
                    _ => self.cycle_repeat_active(),
                }
            }
        }
        self.progress(ui, rect(edge, a.top() + 55., width, 32.));
        let right = a.right() - 14.;
        let start = x + width * 0.5 + 5.;
        let step = if small { 32. } else { 37. };
        let n = if small { 4. } else { 5. };
        let mut xx = right - step * n;
        let vol = (xx - start - 50.).clamp(34., 193.);
        let start = xx - 6. - vol;
        self.dj_button(rect(start - 43., a.center().y - 19., 38., 38.));
        self.volume(ui, rect(start, a.top() + 30., vol, 34.));
        for (i, s, on) in [
            (
                Icon::TrackDetails,
                tr("Track details"),
                self.v.pane == Pane::Details,
            ),
            (
                Icon::Lyrics,
                tr("Lyrics"),
                self.v.pane == Pane::Lyrics || self.v.expanded && self.v.stage.mode == 1,
            ),
            (Icon::MusicQueue, tr("Queue"), self.v.pane == Pane::Queue),
            (Icon::Connect, tr("Connect"), self.v.pane == Pane::Connect),
            (
                if self.v.expanded {
                    Icon::ArrowsIn
                } else {
                    Icon::ArrowsOut
                },
                tr("Now Playing"),
                self.v.expanded,
            ),
        ] {
            if i == Icon::TrackDetails && small {
                continue;
            }
            let b = rect(xx, a.center().y - step * 0.5, step, step);
            if icon(ui, s, b, i, s, on) {
                match i {
                    Icon::TrackDetails => self.v.pane = if on { Pane::None } else { Pane::Details },
                    Icon::Connect => {
                        self.v.pane = if on {
                            Pane::None
                        } else {
                            self.connect.refresh();
                            Pane::Connect
                        }
                    }
                    Icon::Lyrics if self.v.expanded => {
                        self.show_mode(if self.v.stage.mode == 1 { 0 } else { 1 }, ui.ctx.time)
                    }
                    Icon::Lyrics => self.v.pane = if on { Pane::None } else { Pane::Lyrics },
                    Icon::MusicQueue => self.v.pane = if on { Pane::None } else { Pane::Queue },
                    _ => self.expand_player(ui.ctx.time),
                }
            }
            xx += step;
        }
    }
    fn queue_group(
        &mut self,
        ui: &mut Ui,
        id: &'static str,
        label: &str,
        entries: &mut Vec<QueueEntry>,
        clear: bool,
    ) {
        let b = row(ui, 26.);
        if b.intersects(&ui.clip) {
            text(
                ui,
                sub(b, 0., 0., b.width() - 82., 26.),
                label,
                13.5,
                Weight::Semibold,
                ACCENT,
            );
            if clear
                && self.remote_target().is_none()
                && pill(
                    ui,
                    "clear",
                    sub(b, b.width() - 75., 0., 75., 26.),
                    tr("Clear"),
                    None,
                    false,
                )
            {
                self.player.send(PlayerCommand::ClearQueue)
            }
        }
        if entries.is_empty() {
            return;
        }
        let before: Vec<usize> = entries.iter().map(|e| e.snapshot).collect();
        let old_keys: Vec<String> = entries.iter().map(|e| e.key.clone()).collect();
        let text_mode = css::is_text_layout();
        let (changed, responses) = ui.reorder_with_responses(id, entries, |ui, entry| {
            let row_h = if text_mode { 36. } else { 44. };
            let b = row(ui, row_h);
            if !b.intersects(&ui.clip) {
                return;
            }
            let t = &entry.item.track;
            let hovered = ui
                .ctx
                .input
                .pointer
                .is_some_and(|p| b.contains(p) && ui.clip.contains(p));
            let h = ui
                .ctx
                .animate_bool(ui.make_id((id, &entry.key, "hover")), hovered, Tuning::SNAP);
            if text_mode {
                if h > 0.01 {
                    ui.painter().fill(b, Corner::Radius(0.), css::text_highlight().fade(h));
                }
                self.cover(ui, sub(b, 4., 5., 26., 26.), &t.art, false, Icon::Music);
                text(
                    ui,
                    sub(b, 38., 1., (b.width() - 42.).max(16.), 18.),
                    &t.title,
                    12.5,
                    Weight::Semibold,
                    WHITE,
                );
                let artist_x = if t.explicit {
                    38. + explicit_badge(ui, sub(b, 38., 18., 16., 16.))
                } else {
                    38.
                };
                text(
                    ui,
                    sub(b, artist_x, 18., (b.width() - artist_x - 4.).max(10.), 16.),
                    &t.artist_names,
                    11.5,
                    Weight::Regular,
                    MUTED,
                );
                return;
            }
            ui.painter().fill(b, 12., Color::white(0.085 * h));
            self.cover(ui, sub(b, 5., 6., 32., 32.), &t.art, false, Icon::Music);
            text(
                ui,
                sub(b, 47., 1., b.width() - 52., 21.),
                &t.title,
                14.,
                Weight::Semibold,
                WHITE,
            );
            let artist_x = if t.explicit {
                47. + explicit_badge(ui, sub(b, 47., 21., 17., 19.))
            } else {
                47.
            };
            text(
                ui,
                sub(b, artist_x, 21., (b.width() - artist_x - 5.).max(10.), 19.),
                &t.artist_names,
                12.,
                Weight::Regular,
                MUTED,
            );
        });
        if changed {
            let mut from_local = 0usize;
            let mut to_local = 0usize;
            let mut best = 0usize;
            for (old_i, key) in old_keys.iter().enumerate() {
                if let Some(new_i) = entries.iter().position(|e| &e.key == key) {
                    let d = new_i.abs_diff(old_i);
                    if d > best {
                        best = d;
                        from_local = old_i;
                        to_local = new_i;
                    }
                }
            }
            if best > 0 {
                if let (Some(from), Some(to)) = (
                    before.get(from_local).copied(),
                    before.get(to_local).copied(),
                ) {
                    if from != to {
                        self.player.move_upcoming(from, to);
                    }
                }
            }
            return;
        }
        for (entry, r) in entries.iter().zip(responses.iter()) {
            let t = &entry.item.track;
            if r.rect.intersects(&ui.clip) {
                self.v.right_targets.push((r.rect, Menu::track(t.clone(), None)));
            }
            if r.clicked() {
                if self.remote_target().is_some() {
                    ui.ctx.toast(
                        Some(Icon::Info),
                        tr("Queue is controlled on the active device."),
                    );
                } else {
                    self.player.play_upcoming(entry.snapshot)
                }
            }
            if r.secondary_clicked {
                self.popup(ui.ctx, Menu::track(t.clone(), None))
            }
        }
    }
    pub fn drawer(&mut self, ctx: &mut Context, a: Rect, pane_t: f32) {
        if self.v.pane != Pane::None {
            self.v.last_pane = self.v.pane
        }
        let pane = self.v.last_pane;
        let text_mode = css::is_text_layout();
        let frame_title = match pane {
            Pane::Queue => tr("Queue"),
            Pane::Lyrics => tr("Lyrics"),
            Pane::Connect => tr("Connect"),
            Pane::AudioOutput => tr("Audio output"),
            Pane::Details => tr("Now Playing"),
            Pane::None => tr("Sidebar"),
        };
        let draw_drawer = |ui: &mut Ui| {
            if !text_mode {
                ui.clip = a.scale_from_center(0.86 + 0.14 * pane_t, 0.64 + 0.36 * pane_t);
            }
            let b = row(ui, if text_mode { 32. } else { 40. });
            if pane == Pane::Queue {
                let tabs = sub(b, 0., 1., b.width() - 40., if text_mode { 28. } else { 36. });
                ui.in_rect("queue-tabs", tabs, |ui| {
                    ui.add(
                        Segmented::new(&mut self.v.history_tab, &[tr("Queue"), tr("Recents")])
                            .width(tabs.width()),
                    )
                });
            } else if matches!(pane, Pane::Connect | Pane::AudioOutput | Pane::Details) {
                let title = match pane {
                    Pane::Connect => tr("Connect"),
                    Pane::AudioOutput => tr("Audio output"),
                    _ => tr("Now Playing"),
                };
                text(
                    ui,
                    sub(b, 0., 0., b.width() - 42., b.height()),
                    title,
                    if text_mode { 15. } else { 21. },
                    Weight::Bold,
                    WHITE,
                );
            } else {
                text(
                    ui,
                    b,
                    tr("Lyrics"),
                    if text_mode { 15. } else { 23. },
                    Weight::Bold,
                    WHITE,
                );
                if icon(
                    ui,
                    "expand",
                    sub(
                        b,
                        b.width() - if text_mode { 64. } else { 80. },
                        2.,
                        if text_mode { 28. } else { 36. },
                        if text_mode { 28. } else { 36. },
                    ),
                    Icon::Expand,
                    tr("Expand lyrics"),
                    false,
                ) {
                    self.v.pane = Pane::None;
                    self.v.expanded = true;
                    self.show_mode(1, ui.ctx.time)
                }
            }
            if icon(
                ui,
                "close",
                sub(
                    b,
                    b.width() - if text_mode { 30. } else { 36. },
                    2.,
                    if text_mode { 28. } else { 36. },
                    if text_mode { 28. } else { 36. },
                ),
                Icon::Close,
                tr("Close"),
                false,
            ) {
                self.v.pane = Pane::None
            }
            let audio = self.audio.clone();
            if pane == Pane::Connect {
                self.connect_pane(ui);
                return;
            }
            if pane == Pane::AudioOutput {
                self.devices(ui);
                return;
            }
            if pane == Pane::Details {
                self.companion(ui);
                return;
            }
            if pane == Pane::Queue {
                if self.v.history_tab == 1 {
                    self.recent_drawer(ui);
                    return;
                }
                if let Some(t) = &audio.now_playing {
                    let b = row(ui, if text_mode { 48. } else { 58. });
                    self.v.right_targets.push((b, Menu::track(t.clone(), None)));
                    surface(ui, b, if text_mode { 0. } else { 16. }, 0.3);
                    let cz = if text_mode { 36. } else { 44. };
                    self.cover(ui, sub(b, 6., 6., cz, cz), &t.art, false, Icon::Music);
                    let tx = if text_mode { 50. } else { 60. };
                    text(
                        ui,
                        sub(b, tx, 5., b.width() - tx - 6., 18.),
                        tr("NOW PLAYING"),
                        10.5,
                        Weight::Bold,
                        ACCENT,
                    );
                    text(
                        ui,
                        sub(b, tx, if text_mode { 22. } else { 25. }, b.width() - tx - 6., 21.),
                        &t.title,
                        if text_mode { 13.5 } else { 15. },
                        Weight::Semibold,
                        WHITE,
                    );
                    let current = hit(ui, "current", b, &t.title).0;
                    if current.clicked() {
                        self.v.expanded = true;
                        self.v.pane = Pane::None
                    } else if current.secondary_clicked {
                        self.popup(ui.ctx, Menu::track(t.clone(), None))
                    }
                }
                if audio.upcoming.is_empty() {
                    let a = row(ui, 120.);
                    center(ui, a, tr("Queue is empty"), if text_mode { 15. } else { 19. }, Weight::Semibold, WHITE);
                    center(
                        ui,
                        a.translate(vec2(0., 26.)),
                        tr("Add a track from its menu."),
                        13.,
                        Weight::Regular,
                        MUTED,
                    );
                    return;
                }
                let mut counts: HashMap<String, usize> = HashMap::new();
                let mut entries = Vec::with_capacity(audio.upcoming.len());
                for (n, item) in audio.upcoming.iter().enumerate() {
                    let count = counts.entry(item.track.uri.clone()).or_default();
                    let key = format!("{}#{}", item.track.uri, *count);
                    *count += 1;
                    entries.push(QueueEntry {
                        snapshot: n,
                        key,
                        item: item.clone(),
                    });
                }
                let mut user = Vec::new();
                let mut context = Vec::new();
                let mut autoplay = Vec::new();
                for entry in entries {
                    match entry.item.source {
                        UpcomingSource::UserQueue(_) => user.push(entry),
                        UpcomingSource::Context(_) => context.push(entry),
                        UpcomingSource::Autoplay(_) => autoplay.push(entry),
                    }
                }
                ScrollArea::new().id("songs").fade(6., 24.).show(ui, |ui| {
                    ui.spacing = 2.;
                    if !user.is_empty() {
                        self.queue_group(
                            ui,
                            "queue-user",
                            tr("Next in queue"),
                            &mut user,
                            true,
                        );
                    }
                    if !context.is_empty() {
                        self.queue_group(
                            ui,
                            "queue-context",
                            if audio.context_label.is_empty() {
                                tr("Next up")
                            } else {
                                audio.context_label.as_str()
                            },
                            &mut context,
                            false,
                        );
                    }
                    if !autoplay.is_empty() {
                        self.queue_group(
                            ui,
                            "queue-autoplay",
                            tr("Autoplay"),
                            &mut autoplay,
                            false,
                        );
                    }
                })
            } else {
                if let Some(song) = &audio.now_playing {
                    self.verse(ui, ui.available(), song, audio.position_ms, false, false)
                } else {
                    empty(
                        ui,
                        Icon::Mic,
                        tr("Lyrics"),
                        tr("Select a song from Spotify."),
                    )
                }
            }
        };
        if text_mode {
            text_frame(
                ctx,
                "drawer",
                a,
                frame_title,
                Order::Window,
                12.,
                false,
                pane_t,
                draw_drawer,
            );
        } else {
            Panel::new("drawer", a)
                .presence(pane_t)
                .order(Order::Window)
                .padding(17.)
                .corner(28.)
                .show(ctx, draw_drawer);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lyric_boundaries() {
        let mut l = lyrics::Lyrics::default();
        l.lines = vec![
            lyrics::LyricLine {
                start_ms: 600,
                ..Default::default()
            },
            lyrics::LyricLine {
                start_ms: 1400,
                ..Default::default()
            },
        ];
        assert_eq!(active_line(&l, 501), None);
        assert_eq!(active_line(&l, 600), Some(0));
        assert_eq!(active_line(&l, 1400), Some(1));
        l.sync_type = "UNSYNCED".into();
        assert_eq!(active_line(&l, 1400), None)
    }
    #[test]
    fn progress_updates_once_per_playback_tick() {
        assert_eq!(displayed_progress(124, 1000, None), 0.);
        assert_eq!(displayed_progress(125, 1000, None), 0.125);
        assert_eq!(displayed_progress(999, 1000, None), 0.875);
        assert_eq!(displayed_progress(999, 1000, Some(0.42)), 0.42);
    }
    #[test]
    fn canvas_metadata_errors_are_retried_not_cached_missing() {
        let mut m = Movie::default();
        m.meta_failed(10.);
        assert_eq!(m.available, None);
        assert!(!m.meta_due(11.4));
        assert!(m.meta_due(12.));
        m.meta_failed(12.);
        assert!(!m.meta_due(15.9));
        assert!(m.meta_due(16.));
        m.meta_loaded(canvas::CanvasInfo::default());
        assert_eq!(m.available, Some(true));
        assert!(m.info.is_some());
        assert!(m.meta_due(0.));
        m.meta_missing();
        assert_eq!(m.available, Some(false));
        assert!(m.info.is_none());
    }
    #[test]
    fn canvas_tokens_and_video_failures_keep_canvas_known() {
        let mut m = Movie::default();
        let first = m.next_token();
        let second = m.next_token();
        assert!(second > first);
        m.meta_loaded(canvas::CanvasInfo::default());
        m.video_failed(5.);
        assert_eq!(m.available, Some(true));
        assert!(!m.video_due(6.4));
        assert!(m.video_due(6.5));
        m.video_failed(7.);
        assert_eq!(m.available, Some(true));
        m.video_failed(12.);
        assert_eq!(m.available, Some(false));
        assert!(!m.video_due(100.));
        m.video_loaded(20., vec![Arc::new(vec![0; 16])]);
        assert_eq!(m.available, Some(true));
        assert_eq!(m.frames.len(), 1);
        assert!(m.video_due(20.));
    }
}
