use super::*;
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

pub fn unpack(bytes: &[u8]) -> Result<Vec<Post>> {
    Ok(serde_json::from_reader(std::io::BufReader::new(
        ZlibDecoder::new(bytes),
    ))?)
}
impl Tab {
    pub(super) fn nap(&mut self) -> Result<()> {
        if self.raw.is_empty()
            || self.pending != 0
            || self.has_browser()
            || self.reverse.is_some()
            || self.selection_count() != 0
            || self.preview.is_some()
        {
            return Ok(());
        }
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        serde_json::to_writer(&mut encoder, &self.raw)?;
        let mut packed = encoder.finish()?;
        packed.shrink_to_fit();
        self.sleep = Some(packed);
        self.raw = vec![];
        self.posts = vec![];
        Ok(())
    }
    pub fn wake(&mut self, s: &Settings, db: &Connection) -> Result<()> {
        self.idle = None;
        if let Some(bytes) = &self.sleep {
            self.raw = unpack(bytes)?;
            self.sleep = None;
            self.refresh(s, db);
            self.stream.restore_offset = Some(self.stream.offset);
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Desk {
    pub group: String,
    pub next: Option<Instant>,
    pub news: HashMap<String, HashSet<String>>,
    pub failures: HashSet<String>,
    queue: VecDeque<String>,
    source_index: usize,
    worker: Option<Receiver<Check>>,
}
struct Check {
    q: String,
    site: String,
    rows: Option<Vec<Post>>,
}
fn compare(db: &Connection, q: &str, site: &str, keys: &[String]) -> Result<Vec<String>> {
    use rusqlite::OptionalExtension;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS watch_baseline(q TEXT,site TEXT,ids TEXT,PRIMARY KEY(q,site))",
    )?;
    let old: Option<String> = db
        .query_row(
            "SELECT ids FROM watch_baseline WHERE q=? AND site=?",
            [q, site],
            |r| r.get(0),
        )
        .optional()?;
    let mut fresh = vec![];
    if let Some(json) = old {
        let previous: Vec<String> = serde_json::from_str(&json)?;
        fresh.extend(keys.iter().filter(|k| !previous.contains(k)).cloned());
    }
    db.execute(
        "INSERT OR REPLACE INTO watch_baseline VALUES(?,?,?)",
        [q, site, &serde_json::to_string(keys)?],
    )?;
    Ok(fresh)
}
impl App {
    pub fn maintain_workspace(&mut self, ctx: &Context) {
        let now = Instant::now();
        let mut slept = false;
        for (i, t) in self.tabs.iter_mut().enumerate() {
            if i == self.tab {
                t.idle = None;
                continue;
            }
            if t.sleep.is_some()
                || t.raw.is_empty()
                || t.reverse.is_some()
                || t.pending != 0
                || t.selection_count() != 0
                || t.preview.is_some()
            {
                continue;
            }
            let age = now.duration_since(*t.idle.get_or_insert(now));
            let wait = Duration::from_secs(90).saturating_sub(age);
            if wait.is_zero() && !slept {
                slept = true;
                let _ = t.nap();
            } else {
                ctx.request_repaint_after(wait);
            }
        }
        if let Some(rx) = &self.desk.worker {
            match rx.try_recv() {
                Ok(Check { q, site, rows }) => {
                    self.desk.worker = None;
                    if self.s.watches.contains(&q)
                        && self.s.boards.iter().any(|b| b.enabled && b.name == site)
                    {
                        if let Some(rows) = rows {
                            let filter = Filter::default();
                            let keys: Vec<_> = rows
                                .iter()
                                .filter(|p| filter.accepts(p, &self.s, &self.db))
                                .take(25)
                                .map(Post::key)
                                .collect();
                            match compare(&self.db, &q, &site, &keys) {
                                Ok(fresh) => {
                                    if !fresh.is_empty() {
                                        let news = self.desk.news.entry(q).or_default();
                                        news.extend(
                                            fresh
                                                .into_iter()
                                                .take(500usize.saturating_sub(news.len())),
                                        );
                                        self.status = "New matches in Favorites".into();
                                    }
                                }
                                Err(_) => {
                                    self.desk.failures.insert(q);
                                }
                            }
                        } else {
                            self.desk.failures.insert(q);
                            self.record(format!("Favorite check failed on {site}"), true);
                        }
                    }
                }
                Err(crossbeam_channel::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_secs(2));
                    return;
                }
                Err(_) => self.desk.worker = None,
            }
        }
        if self.s.watches.is_empty() {
            self.desk.queue.clear();
            self.desk.source_index = 0;
            self.desk.next = None;
            return;
        }
        if self.desk.queue.is_empty() {
            if let Some(next) = self.desk.next
                && next > now
            {
                ctx.request_repaint_after(next - now);
                return;
            }
            self.desk.failures.clear();
            if !self.s.boards.iter().any(|b| b.enabled) {
                self.desk.failures.extend(self.s.watches.iter().cloned());
            }
            self.desk.queue.extend(self.s.watches.iter().cloned());
            self.desk.next = Some(now + Duration::from_secs(1800));
        }
        if self.inflight != 0 || self.batching {
            ctx.request_repaint_after(Duration::from_secs(2));
            return;
        }
        while let Some(query) = self.desk.queue.front() {
            if !self.s.watches.contains(query) || self.desk.source_index >= self.s.boards.len() {
                self.desk.queue.pop_front();
                self.desk.source_index = 0;
                continue;
            }
            let board = &self.s.boards[self.desk.source_index];
            self.desk.source_index += 1;
            if !board.enabled {
                continue;
            }
            let q = query.clone();
            let site = board.name.clone();
            if self.health.cooling(&site) {
                self.desk.failures.insert(q);
                continue;
            }
            let board = board.clone();
            let (tx, rx) = crossbeam_channel::bounded(1);
            self.desk.worker = Some(rx);
            let c = self.c.clone();
            let context = ctx.clone();
            let block = self.s.block.clone();
            let require = self.s.require.clone();
            std::thread::spawn(move || {
                let rows = search(&c, &board, &q, 1, 25).ok().map(|rows| {
                    let mut posts = vec![];
                    merge(&mut posts, rows, &block, &require);
                    posts.truncate(25);
                    posts
                });
                let _ = tx.send(Check { q, site, rows });
                context.request_repaint();
            });
            ctx.request_repaint_after(Duration::from_secs(2));
            return;
        }
        ctx.request_repaint_after(Duration::from_secs(1800));
    }
}
pub fn category(p: &Post, tag: &str, dark: bool) -> (&'static str, Color32) {
    let has = |s: &str| s.split_whitespace().any(|v| v.eq_ignore_ascii_case(tag));
    let kind = if has(&p.artist) {
        "Artist"
    } else if has(&p.character) {
        "Character"
    } else if has(&p.copyright) {
        "Series"
    } else if has(&p.meta_tags) {
        "Metadata"
    } else {
        common_kind(tag)
    };
    tag_color(kind, dark)
}
// Ranked tag names from Danbooru /tags.json, search[order]=count,
// search[category]=1,3,4,5. Lookups never send the user's tags to another board.
fn indexed_kind(word: &str) -> Option<&'static str> {
    static INDEX: std::sync::LazyLock<[Vec<&'static str>; 4]> = std::sync::LazyLock::new(|| {
        [
            include_str!("../assets/kinds4.txt"),
            include_str!("../assets/kinds3.txt"),
            include_str!("../assets/kinds1.txt"),
            include_str!("../assets/kinds5.txt"),
        ]
        .map(|s| s.lines().collect())
    });
    INDEX
        .iter()
        .zip(["Character", "Series", "Artist", "Metadata"])
        .find_map(|(tags, kind)| tags.binary_search(&word).is_ok().then_some(kind))
}
pub fn common_kind(word: &str) -> &'static str {
    match word {
        "ai_generated" | "ai_assisted" | "ai-generated" => "AI",
        "highres" | "absurdres" | "lowres" | "translated" | "animated" | "commentary_request" => {
            "Metadata"
        }
        "hatsune_miku" | "hakurei_reimu" | "millie_parfait" | "kagamine_rin"
        | "kirisame_marisa" => "Character",
        "vocaloid" | "touhou" | "genshin_impact" | "nijisanji" | "kantai_collection"
        | "blue_archive" | "honkai:_star_rail" => "Series",
        "wlop" | "umishima_senbon" => "Artist",
        _ => indexed_kind(word).unwrap_or_else(|| {
            if word.ends_with("_hair")
                || word.ends_with("_eyes")
                || word.ends_with("_ears")
                || matches!(
                    word,
                    "ponytail" | "twintails" | "bangs" | "braid" | "freckles"
                )
            {
                "Appearance"
            } else if [
                "_dress", "_shirt", "_skirt", "_sweater", "_jacket", "_hoodie", "_hat", "_ribbon",
            ]
            .iter()
            .any(|suffix| word.ends_with(suffix))
                || matches!(
                    word,
                    "sweater"
                        | "hoodie"
                        | "dress"
                        | "kimono"
                        | "school_uniform"
                        | "gloves"
                        | "scarf"
                        | "hat"
                        | "boots"
                        | "jacket"
                        | "skirt"
                        | "ribbon"
                )
            {
                "Clothing"
            } else if word.ends_with("_background")
                || matches!(
                    word,
                    "indoors"
                        | "outdoors"
                        | "mountain"
                        | "forest"
                        | "night"
                        | "sunset"
                        | "clouds"
                        | "rain"
                        | "snow"
                        | "beach"
                        | "ocean"
                        | "city"
                        | "landscape"
                        | "scenery"
                        | "day"
                        | "water"
                        | "tree"
                        | "grass"
                        | "flower"
                        | "flowers"
                )
            {
                "Setting"
            } else if matches!(
                word,
                "smile"
                    | "blush"
                    | "grin"
                    | "closed_eyes"
                    | "open_mouth"
                    | "looking_at_viewer"
                    | "wink"
                    | "laughing"
                    | "crying"
                    | "frown"
            ) {
                "Expression"
            } else if matches!(
                word,
                "cat"
                    | "dog"
                    | "animal"
                    | "bird"
                    | "rabbit"
                    | "fox"
                    | "wolf"
                    | "kitten"
                    | "dragon"
                    | "butterfly"
            ) {
                "Animal"
            } else {
                "Tag"
            }
        }),
    }
}
pub fn tag_color(kind: &str, dark: bool) -> (&'static str, Color32) {
    let (name, light, night) = match kind {
        "Appearance" => ("Appearance", [18, 112, 117], [97, 224, 219]),
        "Expression" => ("Expression", [159, 64, 100], [255, 169, 199]),
        "Clothing" => ("Clothing", [92, 75, 172], [174, 176, 255]),
        "Setting" => ("Setting", [84, 116, 25], [193, 221, 125]),
        "Animal" => ("Animal", [155, 72, 23], [255, 178, 122]),
        "Artist" => ("Artist", [165, 40, 48], [255, 145, 141]),
        "Character" => ("Character", [20, 103, 58], [125, 222, 167]),
        "Series" => ("Series", [106, 55, 153], [207, 171, 255]),
        "Metadata" => ("Metadata", [147, 73, 7], [255, 191, 104]),
        "AI" => ("AI", [150, 45, 108], [255, 160, 210]),
        _ => ("Tag", [28, 91, 145], [138, 201, 246]),
    };
    let [r, g, b] = if dark { night } else { light };
    (name, Color32::from_rgb(r, g, b))
}
pub fn details(ui: &mut Ui, p: &Post, icons: &icons::Icons) {
    ui.push_id("image-details", |ui| {
        ui.collapsing("Image information", |ui| {
            ScrollArea::vertical().max_height(132.).show(ui, |ui| {
                Grid::new("properties")
                    .num_columns(2)
                    .spacing([16., 4.])
                    .show(ui, |ui| {
                        for (label, value) in [
                            ("Artist", &p.artist),
                            ("Author", &p.author),
                            ("Series", &p.copyright),
                            ("Characters", &p.character),
                            ("Posted", &p.date),
                            ("Score", &p.score),
                            ("Format", &p.ext),
                            ("MD5", &p.md5),
                        ] {
                            if !value.is_empty() {
                                ui.weak(label);
                                ui.add(Label::new(value).truncate()).on_hover_text(value);
                                ui.end_row();
                            }
                        }
                        if let (Ok(mut w), Ok(mut h)) =
                            (p.width.parse::<u32>(), p.height.parse::<u32>())
                            && w > 0
                            && h > 0
                        {
                            let (x, y) = (w, h);
                            while h != 0 {
                                (w, h) = (h, w % h)
                            }
                            ui.weak("Aspect ratio");
                            ui.label(format!("{}:{}", x / w, y / w));
                            ui.end_row();
                        }
                        ui.weak("Tags");
                        ui.label(p.tags.split_whitespace().count().to_string());
                        ui.end_row();
                    });
                if !p.md5.is_empty() && ui.small_button("Copy MD5").clicked() {
                    ui.ctx().copy_text(p.md5.clone());
                }
            });
        });
    });
    if p.duplicate_sources.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("{} sources", p.duplicate_sources.len()));
            for site in &p.duplicate_sources {
                let (r, _) = ui.allocate_exact_size(vec2(15., 15.), Sense::hover());
                icons.paint(ui, site, r);
                if let Some((_, link)) = p.mirrors.iter().find(|(s, _)| s == site)
                    && reqwest::Url::parse(link).is_ok_and(|u| {
                        u.scheme() == "https" && u.username().is_empty() && u.password().is_none()
                    })
                {
                    if ui
                        .link(site)
                        .on_hover_text("Open this source post")
                        .clicked()
                    {
                        let _ = open::that(link);
                    }
                } else {
                    ui.label(site);
                }
            }
            ui.weak(format!("Selected: {}", p.site));
        });
    }
}

impl Desk {
    pub fn busy(&self) -> bool {
        !self.queue.is_empty() || self.worker.is_some()
    }
}
pub fn prune(db: &Connection, s: &Settings) {
    if let Ok(mut stmt) = db.prepare("SELECT DISTINCT q FROM watch_baseline")
        && let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0))
    {
        let stale: Vec<_> = rows.flatten().filter(|q| !s.watches.contains(q)).collect();
        for q in stale {
            let _ = db.execute("DELETE FROM watch_baseline WHERE q=?", [q]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sleeping_tab_releases_vectors_and_rebuilds_the_visible_page() {
        let db = Connection::open_in_memory().unwrap();
        let s = Settings::default();
        let mut t = Tab::default();
        t.stream.pages = vec![(1, 0, 0), (2, 60, 60)];
        t.stream.offset = 245.;
        t.raw = (0..120)
            .map(|id| Post {
                id: id.to_string(),
                site: "Board".into(),
                tags: "blue sky sun mountains ".repeat(12),
                ..Default::default()
            })
            .collect();
        t.refresh(&s, &db);
        let before = serde_json::to_vec(&t.raw).unwrap().len();
        t.selected.insert(0);
        t.nap().unwrap();
        assert!(t.sleep.is_none());
        t.selected.clear();
        t.nap().unwrap();
        assert_eq!(t.raw.capacity() + t.posts.capacity(), 0);
        let packed = t.sleep.as_ref().unwrap().len();
        println!("120 synthetic rows: {before} serialized bytes, {packed} compressed");
        assert!(packed < before / 2);
        t.refresh(&s, &db);
        t.wake(&s, &db).unwrap();
        assert_eq!(t.posts[119].id, "119");
        assert_eq!(t.stream.pages[1].2, 60);
        assert_eq!(t.stream.restore_offset, Some(245.));
    }
    #[test]
    fn watch_baselines_are_per_source_and_clear_when_removed() {
        let db = Connection::open_in_memory().unwrap();
        for site in ["a", "b"] {
            assert!(compare(&db, "sky", site, &["1".into()]).unwrap().is_empty());
        }
        assert_eq!(
            compare(&db, "sky", "a", &["2".into(), "1".into()]).unwrap(),
            ["2"]
        );
        assert!(
            compare(&db, "sky", "a", &["1".into(), "2".into()])
                .unwrap()
                .is_empty()
        );
        prune(&db, &Settings::default());
        assert!(compare(&db, "sky", "a", &["3".into()]).unwrap().is_empty());
    }
    #[test]
    fn automatic_sleep_skips_the_active_tab_and_wakes_offline() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, dir.path()).unwrap();
        a.tabs = vec![Tab::default(), Tab::default()];
        a.tab = 0;
        for t in &mut a.tabs {
            t.raw.push(Post {
                id: "1".into(),
                site: "offline".into(),
                ..Default::default()
            });
            t.refresh(&a.s, &a.db);
            t.idle = Some(Instant::now() - Duration::from_secs(91));
        }
        a.maintain_workspace(&ctx);
        assert!(a.tabs[0].sleep.is_none());
        assert!(a.tabs[1].sleep.is_some());
        a.tab = 1;
        let _ = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 760.))),
                ..Default::default()
            },
            |ui| a.update(ui),
        );
        assert_eq!(a.tabs[1].posts[0].id, "1");
        assert_eq!(a.inflight, 0);
    }
    #[test]
    fn groups_and_watches_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let db = open_profile(dir.path()).unwrap();
        let mut s = config(&db).unwrap();
        s.favorites.push("sky".into());
        s.groups.insert("sky".into(), "Scenes".into());
        s.watches.insert("sky".into());
        save(&db, &s).unwrap();
        drop(db);
        let s = config(&open_profile(dir.path()).unwrap()).unwrap();
        assert_eq!(s.groups["sky"], "Scenes");
        assert!(s.watches.contains("sky"));
    }
    #[test]
    fn bundled_categories_are_sorted_and_respect_provider_labels() {
        for (list, kind) in [
            (include_str!("../assets/kinds1.txt"), "Artist"),
            (include_str!("../assets/kinds3.txt"), "Series"),
            (include_str!("../assets/kinds4.txt"), "Character"),
            (include_str!("../assets/kinds5.txt"), "Metadata"),
        ] {
            let mut prev = "";
            assert!(list.lines().count() > 900);
            for tag in list.lines() {
                assert!(prev < tag);
                prev = tag;
            }
            assert_eq!(indexed_kind(prev), Some(kind));
        }
        let p = Post {
            artist: "hatsune_miku".into(),
            ..Default::default()
        };
        assert_eq!(category(&p, "hatsune_miku", true).0, "Artist");
    }
    #[test]
    fn source_links_and_tag_categories() {
        let mut posts = vec![];
        for i in 1..=2 {
            let p = Post {
                site: format!("Board{i}"),
                link: format!("https://example.org/post?id={i}"),
                md5: "a".repeat(32),
                width: i.to_string(),
                height: "20".into(),
                artist: "writer illustrator".into(),
                character: "pilot".into(),
                copyright: "series".into(),
                ..Default::default()
            };
            merge(&mut posts, vec![p], "", "");
        }
        assert_eq!(posts.len(), 1);
        let p = &posts[0];
        assert_eq!(p.mirrors.len(), 2);
        assert_eq!(p.site, "Board2");
        for (tag, label) in [
            ("illustrator", "Artist"),
            ("pilot", "Character"),
            ("series", "Series"),
            ("sky", "Tag"),
        ] {
            assert_eq!(category(p, tag, true).0, label);
        }
    }
    #[test]
    fn monitor_results_respect_filters_and_ignore_removed_watches() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, dir.path()).unwrap();
        let q = "sky".to_string();
        a.s.watches.insert(q.clone());
        a.s.boards[0].enabled = true;
        let site = a.s.boards[0].name.clone();
        a.s.blacklist = "blocked".into();
        a.desk.next = Some(Instant::now() + Duration::from_secs(600));
        for i in 0..3 {
            let (tx, rx) = crossbeam_channel::bounded(1);
            a.desk.worker = Some(rx);
            if i == 2 {
                a.s.watches.clear();
            }
            tx.send(Check {
                q: q.clone(),
                site: site.clone(),
                rows: Some(vec![
                    Post {
                        id: i.to_string(),
                        site: site.clone(),
                        ..Default::default()
                    },
                    Post {
                        id: format!("block{i}"),
                        site: site.clone(),
                        tags: "blocked".into(),
                        ..Default::default()
                    },
                ]),
            })
            .unwrap();
            a.maintain_workspace(&ctx);
        }
        assert_eq!(a.desk.news[&q].len(), 1);
    }
}
