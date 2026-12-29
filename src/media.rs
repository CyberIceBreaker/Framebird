use anyhow::{Result, ensure};
use crossbeam_channel::{Receiver, Sender, bounded};
use egui::*;
use framebird::source::{Post, limited};
use reqwest::blocking::Client;
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
const HOVER_SIZE: u32 = 512;
pub fn scaled(bytes: Vec<u8>, size: u32) -> Result<image::DynamicImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(10000);
    limits.max_image_height = Some(10000);
    limits.max_alloc = Some(if size > HOVER_SIZE {
        160 << 20
    } else {
        24 << 20
    });
    reader.limits(limits);
    let img = reader.decode()?;
    let img = if img.width().max(img.height()) > size {
        img.thumbnail(size, size)
    } else {
        img
    };
    Ok(img)
}
pub fn decode(bytes: Vec<u8>, size: u32) -> Result<ColorImage> {
    let img = scaled(bytes, size)?.into_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied(
        [img.width() as _, img.height() as _],
        &img,
    ))
}
pub fn candidates(p: &Post, big: bool) -> Vec<String> {
    let mut urls = vec![];
    let full = if matches!(p.ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif") {
        p.url.as_str()
    } else {
        ""
    };
    let mut list = [p.thumb.as_str(), p.sample.as_str(), full];
    if big {
        list.reverse();
        // Viewer textures are capped at 1400 pixels. Avoid fetching a
        // multi-megapixel original when the board offers a separate sample.
        if !p.sample.is_empty()
            && p.sample != p.thumb
            && [&p.width, &p.height]
                .iter()
                .any(|side| side.parse::<u32>().unwrap_or_default() > 2400)
        {
            list.swap(0, 1);
        }
    }
    for u in list {
        if !u.is_empty() && !urls.iter().any(|x| x == u) {
            urls.push(u.to_owned())
        }
    }
    urls
}
pub fn check_preview(c: &Client, posts: &[Post]) -> Option<bool> {
    let post = posts
        .iter()
        .filter(|p| !p.thumb.is_empty() || !p.sample.is_empty())
        .min_by_key(|p| matches!(p.ext.as_str(), "mp4" | "webm"))?;
    let urls = candidates(post, false)
        .into_iter()
        .filter(|url| url == &post.thumb || url == &post.sample)
        .take(2)
        .collect::<Vec<_>>();
    Some(fetch(c, &urls, &post.link, 128).is_ok())
}
fn fetch(c: &Client, urls: &[String], link: &str, size: u32) -> Result<ColorImage> {
    let mut last = anyhow::anyhow!("No preview URL");
    for url in urls {
        let attempt = (|| {
            let r = c
                .get(url)
                .header("Referer", link)
                .timeout(Duration::from_secs(if size == 128 { 6 } else { 15 }))
                .send()
                .and_then(|r| r.error_for_status())
                .map_err(|e| e.without_url())?;
            let max = if size > HOVER_SIZE { 32 << 20 } else { 4 << 20 };
            ensure!(
                r.content_length().is_none_or(|len| len <= max),
                "Preview too large"
            );
            decode(limited(r, max)?, size)
        })();
        match attempt {
            Ok(img) => return Ok(img),
            Err(e) => {
                if e.downcast_ref::<reqwest::Error>()
                    .and_then(|e| e.status())
                    .is_some_and(|s| s.as_u16() == 429)
                {
                    return Err(e);
                }
                last = e
            }
        }
    }
    Err(last)
}
type Request = (String, Vec<String>, String, u32);
pub struct Media {
    palettes: HashMap<String, Vec<[u8; 3]>>,
    sample: Option<(String, std::sync::Arc<ColorImage>)>,
    tx: Sender<Request>,
    queued: Receiver<Request>,
    preview: Sender<Request>,
    rx: Receiver<(String, Result<ColorImage>)>,
    pending: HashSet<String>,
    cache: HashMap<String, (u64, Result<TextureHandle, String>)>,
    clock: u64,
}
impl Media {
    pub fn new(c: Client, ctx: Context) -> Self {
        // Keep one separate large-image worker. Additional thumbnail workers
        // only help when the host can decode several images concurrently.
        let threads = std::thread::available_parallelism().map_or(4, usize::from);
        Self::with_workers(c, ctx, if threads >= 8 { 6 } else { 4 })
    }
    fn with_workers(c: Client, ctx: Context, workers: usize) -> Self {
        let (tx, jobs) = bounded::<Request>(12);
        let (preview, large) = bounded::<Request>(1);
        let (done, rx) = bounded(6);
        // Reserve one worker for a user-requested preview. Large decodes never overlap.
        for i in 0..=workers {
            let jobs = if i == workers {
                large.clone()
            } else {
                jobs.clone()
            };
            let done = done.clone();
            let ctx = ctx.clone();
            let c = c.clone();
            std::thread::spawn(move || {
                while let Ok((key, urls, link, size)) = jobs.recv() {
                    let result = fetch(&c, &urls, &link, size);
                    if done.send((key, result)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self {
            tx,
            queued: jobs,
            preview,
            rx,
            palettes: Default::default(),
            sample: None,
            pending: HashSet::new(),
            cache: HashMap::new(),
            clock: 0,
        }
    }
    pub fn prepare_picker(&mut self, p: &Post) {
        if self.pixels(p).is_none() {
            self.request(p, true, Self::key(p, 1400));
        }
    }
    pub fn clear_search_cache(&mut self) {
        self.cache.clear();
        self.palettes.clear();
        self.sample = None;
        self.queued.try_iter().for_each(drop);
        self.pending.clear();
    }

    pub fn release_pixels(&mut self) {
        self.sample = None;
    }
    fn key(p: &Post, size: u32) -> String {
        format!(
            "{size}/{}/{}/{}/{}/{}",
            p.site, p.id, p.thumb, p.sample, p.url
        )
    }
    pub fn colors(&self, p: &Post, big: bool) -> Option<&[[u8; 3]]> {
        self.palettes
            .get(&Self::key(p, if big { 1400 } else { 256 }))
            .map(Vec::as_slice)
    }
    pub fn pixels(&self, p: &Post) -> Option<&ColorImage> {
        self.sample
            .as_ref()
            .filter(|(k, _)| k == &Self::key(p, 1400))
            .map(|(_, v)| v.as_ref())
    }
    pub fn texture(&mut self, p: &Post, big: bool) -> Option<TextureHandle> {
        let k = Self::key(p, if big { 1400 } else { 256 });
        if let Some((age, result)) = self.cache.get_mut(&k) {
            self.clock += 1;
            *age = self.clock;
            return result.as_ref().ok().cloned();
        }
        self.request(p, big, k);
        if big { self.cached_thumb(p) } else { None }
    }
    fn cached_thumb(&self, p: &Post) -> Option<TextureHandle> {
        self.cache.get(&Self::key(p, 256))?.1.as_ref().ok().cloned()
    }
    fn request(&mut self, p: &Post, big: bool, k: String) {
        if self.pending.contains(&k) {
            return;
        }
        let urls = candidates(p, big);
        if (if big { &self.preview } else { &self.tx })
            .try_send((
                k.clone(),
                urls,
                p.link.clone(),
                if big { 1400 } else { 256 },
            ))
            .is_ok()
        {
            self.pending.insert(k);
        }
    }
    pub fn scan(&mut self, p: &Post) -> Option<Vec<[u8; 3]>> {
        let key = Self::key(p, 256);
        if self.cache.contains_key(&key) {
            return Some(self.palettes.get(&key).cloned().unwrap_or_default());
        }
        self.request(p, false, key);
        None
    }
    pub fn retry(&mut self) {
        self.cache.retain(|_, (_, r)| r.is_ok());
    }
    pub fn poll(&mut self, ctx: &Context) -> usize {
        // Only the currently visible tiles will be submitted again by draw().
        // In-flight requests continue and remain deduplicated.
        for (key, _, _, _) in self.queued.try_iter() {
            self.pending.remove(&key);
        }
        let mut failures = 0;
        while let Ok((k, r)) = self.rx.try_recv() {
            // A worker can finish after the last search tab closed.
            if !self.pending.remove(&k) {
                continue;
            }
            if r.is_err() && !k.starts_with("zoom/") {
                failures += 1
            }
            let r = r.map(std::sync::Arc::new);
            if let Ok(img) = &r {
                self.palettes
                    .insert(k.clone(), crate::discovery::palette(img));
                if k.starts_with("1400/") {
                    self.sample = Some((k.clone(), img.clone()));
                }
            }
            let tex = r
                .map(|img| ctx.load_texture("post", ImageData::Color(img), TextureOptions::LINEAR))
                .map_err(|e| e.to_string());
            self.cache.insert(k, (self.clock, tex));
        }
        while self.cache.len() > 160
            || self
                .cache
                .values()
                .map(|(_, r)| r.as_ref().map_or(0, TextureHandle::byte_size))
                .sum::<usize>()
                > 32 << 20
        {
            if let Some(old) = self
                .cache
                .iter()
                .min_by_key(|(_, v)| v.0)
                .map(|(k, _)| k.clone())
            {
                self.cache.remove(&old);
                self.palettes.remove(&old);
                if self.sample.as_ref().is_some_and(|(k, _)| k == &old) {
                    self.sample = None;
                }
            }
        }
        failures
    }
    // Use the existing thumbnail immediately. Only one optional sample can be in flight.
    pub fn hover(&mut self, ui: &mut Ui, p: &Post) {
        let side = (ui.ctx().content_rect().height() * 0.52).clamp(160., 440.);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
        if !p.sample.is_empty() && p.sample != p.thumb && p.sample != p.url {
            let key = format!("zoom/{}", p.sample);
            if let Some((age, Ok(texture))) = self.cache.get_mut(&key) {
                self.clock += 1;
                *age = self.clock;
                let size = texture.size_vec2();
                ui.painter().image(
                    texture.id(),
                    Rect::from_center_size(rect.center(), size * (side / size.max_elem())),
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
                return;
            }
            if !self.cache.contains_key(&key)
                && !self.pending.iter().any(|k| k.starts_with("zoom/"))
                && self
                    .tx
                    .try_send((
                        key.clone(),
                        vec![p.sample.clone()],
                        p.link.clone(),
                        HOVER_SIZE,
                    ))
                    .is_ok()
            {
                self.pending.insert(key);
            }
        }
        self.draw(ui, p, rect, false, false);
    }
    pub fn draw(&mut self, ui: &Ui, p: &Post, rect: Rect, big: bool, fill: bool) {
        let size = if big { 1400 } else { 256 };
        let k = format!(
            "{size}/{}/{}/{}/{}/{}",
            p.site, p.id, p.thumb, p.sample, p.url
        );
        self.clock += 1;
        let fallback = if big && !self.cache.contains_key(&k) {
            self.cached_thumb(p)
        } else {
            None
        };
        let mut msg = "Loading...";
        if p.thumb.is_empty() && p.sample.is_empty() && p.url.is_empty() {
            msg = "No thumbnail"
        } else if let Some((age, r)) = self.cache.get_mut(&k) {
            *age = self.clock;
            match r {
                Ok(t) => {
                    let s = t.size_vec2();
                    let ratio = rect.size() / s;
                    let scale = if fill && !big {
                        ratio.x.max(ratio.y)
                    } else {
                        ratio.x.min(ratio.y)
                    };
                    let size = rect.size().min(s * scale);
                    ui.painter().image(
                        t.id(),
                        Rect::from_center_size(rect.center(), size),
                        Rect::from_center_size(pos2(0.5, 0.5), size / (s * scale)),
                        Color32::WHITE,
                    );
                    return;
                }
                Err(e) => msg = if big { e } else { "No preview" },
            }
        } else if !self.pending.contains(&k)
            && (if big { &self.preview } else { &self.tx })
                .try_send((k.clone(), candidates(p, big), p.link.clone(), size))
                .is_ok()
        {
            self.pending.insert(k);
        }
        if let Some(t) = fallback {
            let scale = rect.size() / t.size_vec2();
            ui.painter().image(
                t.id(),
                Rect::from_center_size(rect.center(), t.size_vec2() * scale.x.min(scale.y)),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
            return;
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(12.),
            ui.visuals().weak_text_color(),
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Local latency benchmark"]
    fn thumbnail_batch_latency() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/image.png", server.local_addr().unwrap());
        let mut data = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(256, 192)
            .write_to(&mut data, image::ImageFormat::Png)
            .unwrap();
        std::thread::scope(|scope| {
            let bytes = data.get_ref();
            scope.spawn(move || {
                for client in server.incoming().take(72) {
                    let mut client = client.unwrap();
                    scope.spawn(move || {
                        let mut buf = [0; 4096];
                        let _ = client.read(&mut buf).unwrap();
                        std::thread::sleep(Duration::from_millis(100));
                        write!(
                            client,
                            "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                            bytes.len()
                        )
                        .unwrap();
                        client.write_all(bytes).unwrap();
                    });
                }
            });
            for workers in [4, 6, 4, 6, 4, 6] {
                let m = Media::with_workers(
                    Client::builder()
                        .no_proxy()
                        .timeout(Duration::from_secs(3))
                        .build()
                        .unwrap(),
                    Context::default(),
                    workers,
                );
                let start = std::time::Instant::now();
                for i in 0..12 {
                    m.tx.send((i.to_string(), vec![url.clone()], url.clone(), 256))
                        .unwrap();
                }
                for _ in 0..12 {
                    m.rx.recv_timeout(Duration::from_secs(4))
                        .unwrap()
                        .1
                        .unwrap();
                }
                println!("{workers} workers: {} ms", start.elapsed().as_millis());
            }
        });
    }
    #[test]
    fn preview_uses_cached_thumbnail_while_loading() {
        let ctx = Context::default();
        let mut m = Media::new(Client::new(), ctx.clone());
        let p = Post::default();
        let thumb = ctx.load_texture(
            "thumb",
            ColorImage::filled([4, 4], Color32::RED),
            TextureOptions::LINEAR,
        );
        m.cache.insert(Media::key(&p, 256), (0, Ok(thumb.clone())));
        assert_eq!(m.texture(&p, true).unwrap().id(), thumb.id());
        assert!(m.pending.contains(&Media::key(&p, 1400)));
        let full = ctx.load_texture(
            "full",
            ColorImage::filled([8, 8], Color32::BLUE),
            TextureOptions::LINEAR,
        );
        m.cache.insert(Media::key(&p, 1400), (1, Ok(full.clone())));
        assert_eq!(m.texture(&p, true).unwrap().id(), full.id());
    }
    #[test]
    fn cleared_cache_ignores_late_results() {
        let ctx = Context::default();
        let mut media = Media::new(Client::new(), ctx.clone());
        let (tx, rx) = crossbeam_channel::unbounded();
        media.rx = rx;
        for key in ["1400/first", "1400/late"] {
            media.pending.insert(key.into());
            tx.send((key.into(), Ok(ColorImage::filled([8, 8], Color32::RED))))
                .unwrap();
            if key.ends_with("first") {
                media.poll(&ctx);
                assert!(media.sample.is_some());
            }
        }
        media.clear_search_cache();
        media.poll(&ctx);
        assert!(media.cache.is_empty() && media.palettes.is_empty() && media.sample.is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "Linux RSS benchmark with synthetic thumbnails"]
    fn linux_thumbnail_churn() {
        let ctx = Context::default();
        let mut media = Media::new(Client::new(), ctx.clone());
        let (tx, rx) = crossbeam_channel::unbounded();
        media.rx = rx;
        use egui_software_backend::{ColorFieldOrder, EguiSoftwareRender};
        let mut renderer = EguiSoftwareRender::new(ColorFieldOrder::Bgra);
        let initial = ctx.run_ui(Default::default(), |_| {});
        renderer.render_to_canvas(64, 64, &[], &initial.textures_delta, 1.);
        drop(initial);
        for page in 1..=150 {
            for tile in 0..40 {
                let image = ColorImage::filled([256, 192], Color32::from_rgb(page, tile, 80));
                let key = format!("{page}/{tile}");
                media.pending.insert(key.clone());
                tx.send((key, Ok(image))).unwrap();
            }
            media.clock += 1;
            media.poll(&ctx);
            let delta = ctx.tex_manager().write().take_delta();
            renderer.render_to_canvas(64, 64, &[], &delta, 1.);
            drop(delta);
            assert_eq!(media.cache.len(), (usize::from(page) * 40).min(160));
            assert_eq!(media.palettes.len(), media.cache.len());
            if page % 25 == 0 {
                let status = std::fs::read_to_string("/proc/self/status").unwrap();
                println!(
                    "{page} pages {}",
                    status.lines().find(|s| s.starts_with("VmRSS")).unwrap()
                );
            }
        }
    }

    #[test]
    fn hover_limits_pending_samples_and_never_requests_a_second_original() {
        let (tx, jobs) = bounded(12);
        let mut media = Media {
            tx,
            queued: jobs.clone(),
            preview: bounded(1).0,
            rx: bounded(1).1,
            palettes: Default::default(),
            sample: None,
            pending: Default::default(),
            cache: Default::default(),
            clock: 0,
        };
        let ctx = Context::default();
        let _ = ctx.run_ui(RawInput::default(), |ui| {
            for n in 0..3 {
                let p = Post {
                    sample: format!("sample{n}"),
                    thumb: format!("thumb{n}"),
                    url: "original".into(),
                    ext: "jpg".into(),
                    ..Default::default()
                };
                media.hover(ui, &p);
            }
        });
        let requests = jobs
            .try_iter()
            .filter(|r| r.3 == HOVER_SIZE)
            .collect::<Vec<_>>();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].1, ["sample0"]);
    }
    #[test]
    fn thumbnail_preserves_aspect_ratio() {
        let mut png = std::io::Cursor::new(vec![]);
        image::DynamicImage::new_rgb8(300, 150)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        assert_eq!(decode(png.into_inner(), 100).unwrap().size, [100, 50]);
    }
    #[test]
    fn invalid_preview_fails() {
        assert!(decode(vec![1, 2, 3], 128).is_err());
    }

    #[test]
    fn fallback_order_excludes_video_and_duplicates() {
        let mut p = Post {
            thumb: "thumb".into(),
            sample: "medium".into(),
            url: "original".into(),
            ext: "png".into(),
            ..Default::default()
        };
        assert_eq!(candidates(&p, false), ["thumb", "medium", "original"]);
        assert_eq!(candidates(&p, true), ["original", "medium", "thumb"]);
        p.width = "4000".into();
        assert_eq!(candidates(&p, true), ["medium", "original", "thumb"]);
        assert_eq!(p.url, "original");
        p.ext = "webm".into();
        p.sample = p.thumb.clone();
        assert_eq!(candidates(&p, true), ["thumb"]);
    }
}
