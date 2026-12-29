use super::*;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::time::{Duration, Instant};
pub fn swatches(ui: &mut Ui, colors: &[[u8; 3]]) -> Option<[u8; 3]> {
    let mut choice = None;
    for &[r, g, b] in colors {
        let hex = format!("#{r:02X}{g:02X}{b:02X}");
        let response = ui
            .add_sized([22., 20.], Button::new("").fill(Color32::from_rgb(r, g, b)))
            .on_hover_text(format!("{hex} · Click to match color, right-click to copy"));
        if response.clicked() {
            choice = Some([r, g, b])
        }
        if response.secondary_clicked() {
            ui.ctx().copy_text(hex)
        }
    }
    choice
}
#[derive(Default)]
struct Transform {
    zoom: f32,
    pan: Vec2,
    turn: u8,
    flip: bool,
}
impl Transform {
    fn fit() -> Self {
        Self {
            zoom: 1.,
            ..Default::default()
        }
    }
    fn zoom_at(&mut self, factor: f32, offset: Vec2) {
        let z = (self.zoom * factor).clamp(0.1, 30.);
        self.pan = offset + (self.pan - offset) * (z / self.zoom);
        self.zoom = z;
    }
    fn paint(&self, ui: &Ui, rect: Rect, clip: Rect, texture: &TextureHandle) -> Rect {
        let s = texture.size_vec2();
        let size = if self.turn % 2 == 1 {
            vec2(s.y, s.x)
        } else {
            s
        };
        let bounds = Rect::from_center_size(
            rect.center() + self.pan,
            size * (rect.width() / size.x).min(rect.height() / size.y) * self.zoom,
        );
        let mut mesh = Mesh::with_texture(texture.id());
        let uv = [pos2(0., 0.), pos2(1., 0.), pos2(1., 1.), pos2(0., 1.)];
        for (i, pos) in [
            bounds.left_top(),
            bounds.right_top(),
            bounds.right_bottom(),
            bounds.left_bottom(),
        ]
        .into_iter()
        .enumerate()
        {
            let mut v = uv[(i + 4 - self.turn as usize) % 4];
            if self.flip {
                v.x = 1. - v.x;
            }
            mesh.vertices.push(epaint::Vertex {
                pos,
                uv: v,
                color: Color32::WHITE,
            });
        }
        mesh.indices.extend([0, 1, 2, 0, 2, 3]);
        ui.painter().with_clip_rect(clip).add(Shape::mesh(mesh));
        bounds
    }
    fn sample(&self, img: &ColorImage, rect: Rect, p: Pos2) -> Color32 {
        let mut uv = (p - rect.min) / rect.size();
        for _ in 0..self.turn {
            uv = vec2(uv.y, 1. - uv.x)
        }
        if self.flip {
            uv.x = 1. - uv.x;
        }
        img.pixels[((uv.x * img.width() as f32) as usize).min(img.width() - 1)
            + ((uv.y * img.height() as f32) as usize).min(img.height() - 1) * img.width()]
    }
}
#[derive(Serialize, Deserialize, Clone)]
struct Card {
    post: Post,
    x: f32,
    y: f32,
    width: f32,
}
#[derive(Default)]
struct BoardView {
    cards: Vec<Card>,
    pan: Vec2,
    zoom: f32,
}
impl BoardView {
    fn add(&mut self, p: &Post) {
        if self.cards.len() >= 32 || self.cards.iter().any(|v| v.post.key() == p.key()) {
            return;
        }
        let n = self.cards.len();
        self.cards.push(Card {
            post: p.clone(),
            x: (n % 4 * 180) as f32,
            y: (n / 4 * 180) as f32,
            width: 165.,
        });
    }
    fn save(&self) -> Result<()> {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("References.json")
            .save_file()
        {
            let cards: Vec<_> = self
                .cards
                .iter()
                .cloned()
                .map(|mut v| {
                    let safe = session::safe_post(v.post);
                    v.post = Post {
                        site: safe.site,
                        id: safe.id,
                        url: safe.url,
                        thumb: safe.thumb,
                        sample: safe.sample,
                        ext: safe.ext,
                        ..Default::default()
                    };
                    v
                })
                .collect();
            std::fs::write(path, serde_json::to_vec(&cards)?)?;
        }
        Ok(())
    }
    fn load(&mut self) -> Result<()> {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Framebird board", &["json"])
            .pick_file()
        {
            let mut cards: Vec<Card> =
                serde_json::from_slice(&limited(std::fs::File::open(path)?, 1 << 20)?)?;
            anyhow::ensure!(cards.len() <= 32, "Too many references");
            for card in &mut cards {
                anyhow::ensure!(
                    card.x.abs() < 1e6
                        && card.y.abs() < 1e6
                        && (30.0..=2000.).contains(&card.width),
                    "Invalid layout"
                );
                card.post = session::safe_post(std::mem::take(&mut card.post));
            }
            self.cards = cards;
            self.pan = Vec2::ZERO;
            self.zoom = 1.;
        }
        Ok(())
    }
    fn draw(&mut self, ui: &mut Ui, media: &mut media::Media, r: Rect) {
        if self.zoom == 0. {
            self.zoom = 1.;
        }
        let bg = ui.interact(r, ui.id().with("board"), Sense::drag());
        if bg.dragged() {
            self.pan += bg.drag_delta();
        }
        if let Some(pos) = ui.ctx().pointer_hover_pos().filter(|p| r.contains(*p)) {
            let z =
                (self.zoom * ui.input(|i| (i.smooth_scroll_delta.y * 0.003).exp())).clamp(0.15, 5.);
            let origin = pos - r.min;
            self.pan = origin + (self.pan - origin) * (z / self.zoom);
            self.zoom = z;
        }
        let mut remove = None;
        for (i, c) in self.cards.iter_mut().enumerate() {
            let rect = Rect::from_min_size(
                r.min + self.pan + vec2(c.x, c.y) * self.zoom,
                Vec2::splat(c.width * self.zoom),
            );
            if !rect.intersects(r) {
                continue;
            }
            let response = ui.interact(
                rect.intersect(r),
                ui.id().with(("reference", i)),
                Sense::click_and_drag(),
            );
            if response.dragged() {
                let delta = response.drag_delta() / self.zoom;
                c.x += delta.x;
                c.y += delta.y;
            }
            if response.secondary_clicked() {
                remove = Some(i);
            }
            if let Some(t) = media.texture(&c.post, false) {
                Transform::fit().paint(ui, rect, r, &t);
            }
            if response.hovered() {
                ui.painter()
                    .rect_stroke(rect, 2., (1., accent(ui)), StrokeKind::Inside);
            }
        }
        if let Some(i) = remove {
            self.cards.remove(i);
        }
    }
}
type Frames = Vec<(ColorImage, Duration)>;
fn decode_animation(bytes: Vec<u8>, ext: &str) -> Result<Frames> {
    use image::{AnimationDecoder, ImageDecoder};
    let reader = std::io::BufReader::new(std::io::Cursor::new(bytes));
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 << 20);
    let frames = if ext == "gif" {
        let mut d = image::codecs::gif::GifDecoder::new(reader)?;
        d.set_limits(limits)?;
        d.into_frames()
    } else {
        let mut d = image::codecs::webp::WebPDecoder::new(reader)?;
        d.set_limits(limits)?;
        d.into_frames()
    };
    let mut out = vec![];
    let mut total = 0;
    for frame in frames {
        let frame = frame?;
        let (ms, div) = frame.delay().numer_denom_ms();
        let img = frame.into_buffer();
        total += img.len();
        anyhow::ensure!(
            total <= 32 << 20 && out.len() < 600,
            "Animation exceeds the 32 MiB or 600 frame limit"
        );
        out.push((
            ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img),
            Duration::from_millis((ms / div.max(1)).clamp(20, 60000) as u64),
        ));
    }
    anyhow::ensure!(out.len() > 1, "No animation found");
    Ok(out)
}
#[derive(Default)]
struct Player {
    rx: Option<Receiver<Result<Frames>>>,
    frames: Frames,
    index: usize,
    playing: bool,
    next: Option<Instant>,
    texture: Option<(usize, TextureHandle)>,
}
impl Player {
    fn controls(&mut self, ui: &mut Ui, c: &Client, p: &Post, status: &mut String) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(r) => {
                    self.rx = None;
                    match r {
                        Ok(frames) => {
                            self.frames = frames;
                            self.playing = true;
                        }
                        Err(e) => *status = e.to_string(),
                    }
                }
                Err(crossbeam_channel::TryRecvError::Empty) => {
                    ui.spinner();
                }
                Err(_) => self.rx = None,
            }
        } else if self.frames.is_empty() {
            if matches!(p.ext.as_str(), "gif" | "webp")
                && !p.url.is_empty()
                && ui.button("Load animation").clicked()
            {
                let (tx, rx) = crossbeam_channel::bounded(1);
                self.rx = Some(rx);
                let (url, ext, c, ctx) =
                    (p.url.clone(), p.ext.clone(), c.clone(), ui.ctx().clone());
                std::thread::spawn(move || {
                    let result = (|| {
                        let r = c
                            .get(url)
                            .timeout(Duration::from_secs(20))
                            .send()
                            .and_then(|r| r.error_for_status())
                            .map_err(|_| anyhow::anyhow!("Animation unavailable"))?;
                        decode_animation(limited(r, 16 << 20)?, &ext)
                    })();
                    let _ = tx.send(result);
                    ctx.request_repaint();
                });
            }
        } else {
            if ui
                .button(if self.playing { "Pause" } else { "Play" })
                .clicked()
            {
                self.playing = !self.playing;
            }
            if ui
                .add(Slider::new(&mut self.index, 0..=self.frames.len() - 1).text("Frame"))
                .changed()
            {
                self.playing = false;
            }
            if self.playing {
                let now = Instant::now();
                if self.next.is_some_and(|t| t <= now) {
                    self.index = (self.index + 1) % self.frames.len();
                    self.next = None;
                }
                let next = *self.next.get_or_insert(now + self.frames[self.index].1);
                ui.ctx()
                    .request_repaint_after(next.saturating_duration_since(now));
            }
            if self.texture.as_ref().is_none_or(|(i, _)| *i != self.index) {
                self.texture = Some((
                    self.index,
                    ui.ctx().load_texture(
                        "animation",
                        self.frames[self.index].0.clone(),
                        TextureOptions::LINEAR,
                    ),
                ));
            }
        }
    }
}

#[derive(Default)]
pub struct Viewer {
    pub active: bool,
    items: Vec<Post>,
    at: usize,
    transform: Transform,
    compare: Option<usize>,
    wipe: bool,
    divider: f32,
    board: BoardView,
    canvas: bool,
    player: Player,
    top: bool,
    full: bool,
    slide: Option<Instant>,
    status: String,
    pick: bool,
    tags_open: bool,
    standalone: bool,
}
fn step_button(ui: &mut Ui, next: bool) -> bool {
    let button = ui
        .add_sized([32., 32.], Button::new(""))
        .on_hover_text(if next {
            "Next image  ·  Right arrow"
        } else {
            "Previous image  ·  Left arrow"
        });
    let c = button.rect.center();
    let dx = if next { 3. } else { -3. };
    ui.painter().add(Shape::line(
        vec![c + vec2(-dx, -6.), c + vec2(dx, 0.), c + vec2(-dx, 6.)],
        Stroke::new(2_f32, ui.visuals().text_color()),
    ));
    button.clicked()
}

pub fn download_button(ui: &mut Ui) -> Response {
    let compact = ui.ctx().content_rect().width() < 900.;
    let button = ui
        .add(Button::new(if compact { "" } else { "      Download" }).min_size(vec2(32., 30.)))
        .on_hover_text("Download");
    let c = button.rect.left_center() + vec2(16., 0.);
    let pen = Stroke::new(1.8_f32, ui.visuals().text_color());
    ui.painter().arrow(c + vec2(0., -8.), vec2(0., 11.), pen);
    ui.painter()
        .line_segment([c + vec2(-7., 7.), c + vec2(7., 7.)], pen);
    button
}
impl Viewer {
    pub fn open(&mut self, posts: &[Post], i: usize) {
        self.open_refs(posts.iter(), i);
    }
    pub fn open_refs<'a>(&mut self, posts: impl Iterator<Item = &'a Post>, i: usize) {
        let start = i.saturating_sub(48);
        self.items = posts.skip(start).take(i - start + 49).cloned().collect();
        self.at = i - start;
        self.active = true;
        self.transform = Transform::fit();
        self.divider = 0.5;
    }
    fn go(&mut self, n: usize) {
        self.at = n % self.items.len();
        self.player = Default::default();
        self.transform = Transform::fit();
        self.status.clear();
        if self.slide.is_some() {
            self.slide = Some(Instant::now() + Duration::from_secs(5));
        }
    }
    pub(super) fn close(&mut self, ctx: &Context) {
        if self.standalone {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if self.top {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
        }
        if self.full {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        let board = std::mem::take(&mut self.board);
        *self = Self {
            board,
            ..Default::default()
        };
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        media: &mut media::Media,
        c: &Client,
        actions: impl FnOnce(&mut Ui, &Post),
    ) {
        let ctx = ui.ctx().clone();
        let menu_open = Popup::is_any_open(&ctx);
        let key = |k| !menu_open && ctx.input(|i| i.key_pressed(k));
        let n = self.items.len();
        let mut exit = key(Key::Escape) && !self.full;
        let mut fullscreen = key(Key::F11) || self.full && key(Key::Escape);
        let mut next = key(Key::ArrowRight);
        let mut prev = key(Key::ArrowLeft);
        if menu_open {
            self.slide = None;
        }
        if let Some(end) = self.slide {
            let wait = end.saturating_duration_since(Instant::now());
            ctx.request_repaint_after(wait);
            next |= wait.is_zero();
        }
        let p = &self.items[self.at];
        if !self.full {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().interact_size.y = 32.;
                ui.spacing_mut().item_spacing.x = 6.;
                let back = if self.standalone {
                    primary(ui, "×  Close window")
                } else {
                    let response = primary(ui, "      Back");
                    let c = response.rect.left_center() + vec2(18., 0.);
                    let pen = Stroke::new(
                        2_f32,
                        if ui.visuals().dark_mode {
                            Color32::BLACK
                        } else {
                            Color32::WHITE
                        },
                    );
                    ui.painter().arrow(c + vec2(7., 0.), vec2(-14., 0.), pen);
                    response
                }
                .on_hover_text("Close image  ·  Esc");
                #[cfg(test)]
                ctx.data_mut(|d| d.insert_temp(Id::new("viewer-back"), back.rect.center()));
                exit |= back.clicked();
                if n > 1 {
                    ui.separator();
                    prev |= step_button(ui, false);
                    ui.strong(format!("{} / {n}", self.at + 1));
                    next |= step_button(ui, true);
                }
                ui.separator();
                if !self.canvas {
                    actions(ui, p);
                }
                ui.separator();
                fullscreen |= ui.button("⛶").on_hover_text("Fullscreen  ·  F11").clicked();
                ui.menu_button("More…", |ui| {
                    if ui.toggle_value(&mut self.top, "On top").changed() {
                        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if self.top {
                            WindowLevel::AlwaysOnTop
                        } else {
                            WindowLevel::Normal
                        }));
                    }
                    if ui.button("New window").clicked() && spawn(p).is_err() {
                        self.status = "Could not start reference window".into();
                    }
                    if ui.toggle_value(&mut self.canvas, "Board").changed() {
                        self.slide = None;
                    }
                    if ui
                        .button("+ Reference")
                        .on_hover_text("Add current image to board (up to 32)")
                        .clicked()
                    {
                        self.board.add(p);
                        self.status = format!("{} references", self.board.cards.len());
                    }
                    ui.separator();
                    ui.weak("Wheel to zoom · Drag to pan");
                    ui.weak("Double-click to fit · Esc to go back");
                });
            });
            ui.separator();
            ui.horizontal_wrapped(|ui|{
 if self.canvas{
 if ui.button("Save layout").clicked()&&self.board.save().is_err(){self.status="Could not save layout".into();}
 if ui.button("Load layout").on_hover_text("Only open trusted files. Source images will be fetched.").clicked()&&self.board.load().is_err(){self.status="Could not read layout".into();}
 if ui.button("Clear board").clicked(){self.board=BoardView::default();}
 ui.weak("Drag to move · Scroll to zoom · Right-click to remove · Click filmstrip to add");
 }else{
 if !p.tags.is_empty(){ui.toggle_value(&mut self.tags_open,"#  Tags");}
 if n>1 && ui.selectable_label(self.slide.is_some(),if self.slide.is_some(){"Pause slideshow"}else{"▶  Slideshow"}).clicked(){
 self.slide=if self.slide.is_some(){None}else{Some(Instant::now()+Duration::from_secs(5))}; ctx.request_repaint();
 }
 ui.separator();
 if ui.button("Fit").clicked(){self.transform=Transform::fit();}
 if ui.button("↻  Rotate").clicked(){self.transform.turn=(self.transform.turn+1)%4;}
 ui.toggle_value(&mut self.transform.flip,"↔  Flip");
 if ui.toggle_value(&mut self.pick,"Pick color").changed()&&self.pick{media.prepare_picker(p);}
 if n>1{
 if ui.toggle_value(&mut self.wipe,"Wipe").changed()&&self.compare.is_none(){self.compare=Some((self.at+1)%n);}
 if ui.selectable_label(self.compare.is_some(),"Compare").on_hover_text("Right-click any filmstrip image to compare").clicked(){self.compare=if self.compare.is_some(){None}else{Some((self.at+1)%n)};}
 }
 if self.compare.is_none(){self.player.controls(ui,c,p,&mut self.status);}

 }
 });
            if self.tags_open && !self.canvas {
                ScrollArea::vertical()
                    .max_height(106.)
                    .id_salt("viewer-tags")
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for tag in p.tags.split_whitespace().take(512) {
                                let (kind, color) =
                                    workspace::category(p, tag, ui.visuals().dark_mode);
                                if ui
                                    .small_button(RichText::new(tag).color(color))
                                    .on_hover_text(format!("{kind} · Click to copy"))
                                    .clicked()
                                {
                                    ui.ctx().copy_text(tag.into());
                                }
                            }
                        });
                    });
            }
            if !self.status.is_empty() {
                ui.label(&self.status);
            }
        }
        if fullscreen {
            self.full = !self.full;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.full));
            ctx.request_repaint();
        }
        if exit {
            self.close(&ctx);
            return;
        }
        if next || prev {
            self.pick = false;
            self.go(if next { self.at + 1 } else { self.at + n - 1 });
        }
        let p = &self.items[self.at];
        let strip = !self.full && n > 1;
        let (rect, response) = ui.allocate_exact_size(
            vec2(
                ui.available_width(),
                (ui.available_height() - if strip { 86. } else { 0. }).max(40.),
            ),
            Sense::click_and_drag(),
        );
        ui.painter()
            .rect_filled(rect, 3., Color32::from_rgb(14, 17, 20));
        if self.canvas {
            self.board.draw(ui, media, rect);
        } else {
            let mut area = rect;
            if self.compare.is_some() && !self.wipe {
                area.max.x = rect.center().x;
            }
            if response.double_clicked() {
                self.transform = Transform::fit();
            }
            if let Some(pos) = response.hover_pos() {
                let factor =
                    ui.input(|i| (i.smooth_scroll_delta.y * 0.0025).exp() * i.zoom_delta());
                let mut offset = pos - area.center();
                if pos.x > area.right() {
                    offset.x -= area.width();
                }
                if factor != 1. {
                    self.transform.zoom_at(factor, offset);
                }
                if ui.input(|i| i.key_down(Key::Space)) {
                    self.transform.pan += ui.input(|i| i.pointer.delta());
                }
            }
            let mut split = rect.left() + self.divider * rect.width();
            if response.dragged() && !ui.input(|i| i.key_down(Key::Space)) {
                self.transform.pan += response.drag_delta();
            }
            if self.compare.is_some() && self.wipe {
                let handle =
                    Rect::from_center_size(pos2(split, rect.center().y), vec2(18., rect.height()));
                let drag = ui
                    .interact(handle, ui.id().with("wipe"), Sense::drag())
                    .on_hover_cursor(CursorIcon::ResizeHorizontal);
                if drag.dragged()
                    && let Some(pos) = drag.interact_pointer_pos()
                {
                    self.divider = ((pos.x - rect.left()) / rect.width()).clamp(0.02, 0.98);
                    split = rect.left() + self.divider * rect.width();
                }
            }
            let texture = self
                .player
                .texture
                .as_ref()
                .map(|(_, t)| t.clone())
                .or_else(|| media.texture(p, true));
            if let Some(t) = texture {
                let bounds = self.transform.paint(ui, area, area, &t);
                if self.pick
                    && let Some(pos) = response
                        .hover_pos()
                        .filter(|pos| bounds.intersect(area).contains(*pos))
                    && let Some(img) = self
                        .player
                        .frames
                        .get(self.player.index)
                        .map(|f| &f.0)
                        .or_else(|| media.pixels(p))
                {
                    let [r, g, b, _] = self
                        .transform
                        .sample(img, bounds, pos)
                        .to_srgba_unmultiplied();
                    let text = format!("#{r:02X}{g:02X}{b:02X}   RGB {r}, {g}, {b}");
                    if response.clicked() {
                        ctx.copy_text(text[..7].into());
                    }
                    ui.painter().text(
                        rect.left_top() + vec2(10., 10.),
                        Align2::LEFT_TOP,
                        text,
                        FontId::monospace(16.),
                        Color32::WHITE,
                    );
                }
            } else {
                media.draw(ui, p, area, true, false);
            }
            if let Some(other) = self.compare {
                let mut target = rect;
                let mut clip = rect;
                if self.wipe {
                    clip.min.x = split;
                } else {
                    target.min.x = rect.center().x;
                    clip = target;
                    split = rect.center().x;
                }
                if let Some(t) = media.texture(&self.items[other], true) {
                    self.transform.paint(ui, target, clip, &t);
                }
                ui.painter()
                    .vline(split, rect.y_range(), (2., Color32::WHITE));
            }
        }
        if strip {
            let mut jump = None;
            ScrollArea::horizontal().id_salt("film").show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, item) in self.items.iter().enumerate() {
                        let (r, res) = ui.allocate_exact_size(vec2(75., 65.), Sense::click());
                        if ui.is_rect_visible(r) {
                            media.draw(ui, item, r, false, true);
                        }
                        if self.at == i || Some(i) == self.compare {
                            ui.painter().rect_stroke(
                                r,
                                2.,
                                (
                                    2.,
                                    if i == self.at {
                                        accent(ui)
                                    } else {
                                        Color32::WHITE
                                    },
                                ),
                                StrokeKind::Inside,
                            );
                        }
                        if res.clicked() {
                            if self.canvas {
                                self.board.add(item)
                            } else {
                                jump = Some(i)
                            }
                        }
                        if res.secondary_clicked() {
                            self.compare = Some(i);
                        }
                        if (prev || next) && i == self.at {
                            res.scroll_to_me(Some(Align::Center));
                        }
                    }
                });
            });
            if let Some(i) = jump {
                self.pick = false;
                self.go(i);
                ctx.request_repaint();
            }
        }
    }
}
fn spawn(p: &Post) -> Result<()> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--reference-window")
        .stdin(Stdio::piped())
        .spawn()?;
    let mut pipe = child
        .stdin
        .take()
        .ok_or_else(|| anyhow::anyhow!("No reference pipe"))?;
    let bytes = serde_json::to_vec(p)?;
    std::thread::spawn(move || {
        let _ = pipe.write_all(&bytes);
        drop(pipe);
        let _ = child.wait();
    });
    Ok(())
}
struct Reference {
    viewer: Viewer,
    media: media::Media,
    client: Client,
}
impl egui_software_backend::App for Reference {
    fn ui(&mut self, ui: &mut Ui, _: &mut egui_software_backend::SoftwareBackend) {
        self.media.poll(ui.ctx());
        CentralPanel::default().show_inside(ui, |ui| {
            self.viewer
                .show(ui, &mut self.media, &self.client, |_, _| {})
        });
    }
}
pub fn detached() -> Result<(), String> {
    let p: Post =
        serde_json::from_reader(std::io::stdin().take(1 << 20)).map_err(|e| e.to_string())?;
    let c = client().map_err(|e| e.to_string())?;
    let settings = egui_software_backend::SoftwareBackendAppConfiguration::new()
        .inner_size(Some(vec2(810., 600.)))
        .title(Some("Framebird · Reference".into()));
    egui_software_backend::run_app_with_software_backend(settings, move |ctx| {
        let mut viewer = Viewer {
            standalone: true,
            ..Default::default()
        };
        viewer.open(std::slice::from_ref(&p), 0);
        Reference {
            viewer,
            media: media::Media::new(c.clone(), ctx),
            client: c.clone(),
        }
    })
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zoom_keeps_pointer_anchor_and_rotation_picks_correct_pixel() {
        let mut t = Transform::fit();
        let at = vec2(30., 60.);
        t.zoom_at(2., at);
        assert_eq!((at - t.pan) / t.zoom, at);
        let img = ColorImage::new([2, 1], vec![Color32::RED, Color32::BLUE]);
        let r = Rect::from_min_size(Pos2::ZERO, vec2(100., 100.));
        t.turn = 1;
        assert_eq!(t.sample(&img, r, pos2(80., 10.)), Color32::RED);
        t.flip = true;
        assert_eq!(t.sample(&img, r, pos2(80., 10.)), Color32::BLUE);
    }
    #[test]
    fn gif_decodes_two_frames() {
        let mut out = vec![];
        {
            let mut enc = image::codecs::gif::GifEncoder::new(&mut out);
            for i in 0..2 {
                enc.encode_frame(image::Frame::new(image::RgbaImage::from_pixel(
                    4,
                    4,
                    image::Rgba([i, 0, 0, 255]),
                )))
                .unwrap();
            }
        }
        assert_eq!(decode_animation(out, "gif").unwrap().len(), 2);
        assert!(decode_animation(vec![], "webp").is_err());
    }
    #[test]
    fn viewer_modes_render_and_close_releases_strip() {
        let ctx = Context::default();
        let c = client().unwrap();
        let mut media = media::Media::new(c.clone(), ctx.clone());
        let rows: Vec<_> = (0..150)
            .map(|i| Post {
                id: i.to_string(),
                ..Default::default()
            })
            .collect();
        let mut viewer = Viewer::default();
        viewer.open(&rows, 74);
        assert_eq!(viewer.items.len(), 97);
        viewer.board.add(&rows[0]);
        viewer.board.add(&rows[0]);
        assert_eq!(viewer.board.cards.len(), 1);
        for i in 0..4 {
            viewer.canvas = i == 3;
            viewer.wipe = i == 2;
            viewer.compare = (i > 0).then_some(0);
            let _ = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(850., 620.))),
                    ..Default::default()
                },
                |ui| viewer.show(ui, &mut media, &c, |_, _| {}),
            );
        }
        viewer.close(&ctx);
        assert!(viewer.items.is_empty());
        assert_eq!(viewer.board.cards.len(), 1);
    }
}
