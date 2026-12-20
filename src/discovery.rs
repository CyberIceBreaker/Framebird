use super::*;
use std::collections::HashMap;

pub fn palette(img: &ColorImage) -> Vec<[u8; 3]> {
    let mut bins = [[0u32; 4]; 512];
    let step = (img.pixels.len() / 4096).max(1);
    for c in img.pixels.iter().step_by(step) {
        if c.a() < 160 {
            continue;
        }
        let [r, g, b, _] = c.to_srgba_unmultiplied();
        let bin = &mut bins[((r >> 5) as usize) * 64 + ((g >> 5) as usize) * 8 + (b >> 5) as usize];
        bin[0] += 1;
        bin[1] += r as u32;
        bin[2] += g as u32;
        bin[3] += b as u32;
    }
    let mut result: Vec<[u8; 3]> = vec![];
    bins.sort_unstable_by_key(|v| std::cmp::Reverse(v[0]));
    for [n, r, g, b] in bins {
        if n == 0 || result.len() == 6 {
            break;
        }
        let rgb = [(r / n) as u8, (g / n) as u8, (b / n) as u8];
        if result
            .iter()
            .all(|prev| prev.iter().zip(rgb).any(|(a, b)| a.abs_diff(b) > 38))
        {
            result.push(rgb)
        }
    }
    result
}
pub fn scan(
    t: &mut Tab,
    media: &mut media::Media,
    ui: &mut Ui,
    s: &Settings,
    db: &Connection,
) -> bool {
    if t.filter.color.is_none() {
        return false;
    }
    let mut base = t.filter.clone();
    base.color = None;
    let mut waiting = 0;
    let mut changed = false;
    for p in &mut t.raw {
        if p.sampled || !base.accepts(p, s, db) {
            continue;
        }
        if let Some(rgb) = media.scan(p) {
            p.palette = rgb;
            p.sampled = true;
            changed = true;
        } else {
            waiting += 1;
            if waiting == 4 {
                break;
            }
        }
    }
    if changed {
        t.refresh(s, db)
    }
    if waiting > 0 {
        ui.weak(format!(
            "Matching colors · {} of {}",
            t.raw.iter().filter(|p| p.sampled).count(),
            t.raw.len()
        ));
    }
    waiting > 0
}
#[derive(Default)]
pub struct Feed {
    draft: String,
    posts: Vec<Post>,
    message: String,
    inbox: Option<Receiver<Result<Vec<Post>>>>,
    round: usize,
}
fn topics(s: &Settings) -> Vec<(String, u32)> {
    let mut weights = HashMap::<String, u32>::new();
    for (tags, weight) in [(s.interests.as_slice(), 25), (s.favorites.as_slice(), 10)] {
        for q in tags {
            if !q.trim().is_empty() && !q.contains("://") {
                *weights.entry(q.clone()).or_default() += weight
            }
        }
    }
    for tags in s.likes.values() {
        for tag in tags {
            *weights.entry(tag.clone()).or_default() += 2;
        }
    }
    let mut list: Vec<_> = weights.into_iter().collect();
    list.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    list.truncate(48);
    list
}
pub fn like(ui: &mut Ui, s: &mut Settings, p: &Post) -> bool {
    let key = p.key();
    let liked = s.likes.contains_key(&key);
    if !ui
        .selectable_label(liked, if liked { "Liked" } else { "Like" })
        .on_hover_text("Use these tags for local recommendations")
        .clicked()
    {
        return false;
    }
    if liked {
        s.likes.remove(&key);
    } else {
        let mut tags = vec![];
        for v in [&p.artist, &p.character, &p.copyright, &p.tags] {
            for tag in v.split_whitespace() {
                if tags.len() >= 16 {
                    break;
                }
                if tag.len() <= 80
                    && !tag.contains([':', '/', '='])
                    && !tag.starts_with(['-', '~'])
                    && !matches!(
                        tag,
                        "solo" | "1girl" | "1boy" | "highres" | "absurdres" | "no_humans"
                    )
                    && !tags.iter().any(|t| t == tag)
                {
                    tags.push(tag.to_owned());
                }
            }
        }
        s.likes.insert(key, tags);
    }
    true
}
impl App {
    pub fn for_you(&mut self, ui: &mut Ui) {
        ui.heading("For You");
        ui.weak("Your interests, favorites and liked tags stay on this device. Only searches you start go to enabled sources.");
        let mut go = None;
        ui.horizontal_wrapped(|ui| {
            let edit = ui.add(
                TextEdit::singleline(&mut self.discovery.draft)
                    .hint_text("Add an interest, e.g. forest or mecha_suit")
                    .desired_width(300.)
                    .char_limit(96),
            );
            if ui.button("Add interest").clicked()
                || edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
            {
                let tag = self.discovery.draft.trim().to_lowercase().replace(' ', "_");
                if !tag.is_empty()
                    && !tag.contains([':', '/', '='])
                    && !self.s.interests.contains(&tag)
                {
                    self.s.interests.push(tag);
                    self.discovery.draft.clear();
                    self.dirty = true;
                }
            }
            if !self.s.likes.is_empty()
                && ui
                    .button(format!("Clear likes ({})", self.s.likes.len()))
                    .clicked()
            {
                self.s.likes.clear();
                self.dirty = true;
            }
        });
        ui.horizontal_wrapped(|ui| {
            self.s.interests.retain(|tag| {
                let remove = ui.button(format!("{tag}  ×")).clicked();
                self.dirty |= remove;
                !remove
            });
        });
        ui.separator();
        let list = topics(&self.s);
        if list.is_empty() {
            ui.label("Add interests above or like an image in its preview to get started.");
            return;
        }
        ui.horizontal(|ui| {
            ui.heading("Picked for you");
            if primary(ui, "Surprise me").clicked() {
                let total: u64 = list.iter().map(|(_, w)| u64::from(*w)).sum();
                let mut n = framebird::filter::shuffle_seed() % total;
                for (q, w) in &list {
                    if n < u64::from(*w) {
                        go = Some(q.clone());
                        break;
                    }
                    n -= u64::from(*w);
                }
            }
            if ui
                .add_enabled(self.discovery.inbox.is_none(), Button::new("Load picks"))
                .on_hover_text("Search up to three topics on enabled sources")
                .clicked()
            {
                self.discovery.posts.clear();
                self.fetch_picks(ui, &list);
            }
            if ui.button("Refresh picks").clicked() {
                self.discovery.posts.clear();
                self.discovery.inbox = None;
                self.discovery.round = self.discovery.round.wrapping_add(8);
            }
        });
        ScrollArea::vertical().show(ui, |ui| {
            self.artwork_picks(ui, &list);
            for (q, _) in list
                .iter()
                .cycle()
                .skip(self.discovery.round % list.len())
                .take(list.len().min(12))
            {
                let why = if self.s.interests.contains(q) {
                    "Your interest"
                } else if self.s.favorites.contains(q) {
                    "Favorite"
                } else {
                    "From liked artwork"
                };
                ui.horizontal(|ui| {
                    if ui.add_sized([220., 32.], Button::new(q)).clicked() {
                        go = Some(q.clone())
                    }
                    ui.weak(why);
                });
            }
        });
        if let Some(query) = go {
            let filter = self.tabs[self.tab].filter.clone();
            self.tabs.push(Tab {
                query,
                filter,
                ..Default::default()
            });
            self.tab = self.tabs.len() - 1;
            self.view = 0;
            self.search(ui.ctx(), 1);
        }
    }
}
impl App {
    fn fetch_picks(&mut self, ui: &Ui, list: &[(String, u32)]) {
        let rating = self.tabs[self.tab].filter.rating.clone();
        let boards: Vec<_> = self
            .s
            .boards
            .iter()
            .filter(|b| {
                b.enabled && !self.health.cooling(&b.name) && catalog::supports_rating(b, &rating)
            })
            .cloned()
            .collect();
        if boards.is_empty() {
            self.discovery.message = "Select an available source for this rating.".into();
            return;
        }
        let seed = framebird::filter::shuffle_seed();
        let queries: Vec<_> = list
            .iter()
            .cycle()
            .skip(self.discovery.round % list.len())
            .take(3.min(list.len()))
            .map(|(q, _)| q.clone())
            .collect();
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.discovery.inbox = Some(rx);
        self.discovery.message.clear();
        let c = self.c.clone();
        let ctx = ui.ctx().clone();
        std::thread::spawn(move || {
            for (i, term) in queries.into_iter().enumerate() {
                let b = &boards[(seed as usize % boards.len() + i) % boards.len()];
                let query = catalog::query_for(b, &term, &rating);
                let result = search(&c, b, &query, 1, 16).map(|mut rows| {
                    rows.truncate(16);
                    rows
                });
                if tx.send(result).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
            drop(tx);
            ctx.request_repaint();
        });
    }
    fn artwork_picks(&mut self, ui: &mut Ui, list: &[(String, u32)]) {
        if let Some(rx) = self.discovery.inbox.clone() {
            loop {
                match rx.try_recv() {
                    Ok(Ok(rows)) => merge(
                        &mut self.discovery.posts,
                        rows,
                        &self.s.block,
                        &self.s.require,
                    ),
                    Ok(Err(_)) => self.discovery.message = "Some sources were unavailable.".into(),
                    Err(crossbeam_channel::TryRecvError::Empty) => {
                        ui.spinner();
                        break;
                    }
                    Err(_) => {
                        self.discovery.inbox = None;
                        if self.discovery.posts.is_empty() && self.discovery.message.is_empty() {
                            self.discovery.message =
                                "No results. Try another topic or source.".into();
                        }
                        break;
                    }
                }
            }
        }
        if !self.discovery.message.is_empty() {
            ui.weak(&self.discovery.message);
        }
        let filter = &self.tabs[self.tab].filter;
        if filter.color.is_some() {
            let mut base = filter.clone();
            base.color = None;
            let mut waiting = 0;
            for p in &mut self.discovery.posts {
                if p.sampled || !base.accepts(p, &self.s, &self.db) {
                    continue;
                }
                if let Some(rgb) = self.media.scan(p) {
                    p.palette = rgb;
                    p.sampled = true;
                } else {
                    waiting += 1;
                    if waiting >= 4 {
                        break;
                    }
                }
            }
            if waiting > 0 {
                ui.weak("Matching colors…");
            }
        }
        let mut seen = HashSet::new();
        let mut ranked = vec![];
        for (idx, p) in self
            .discovery
            .posts
            .iter()
            .chain(self.tabs[self.tab].posts.iter().take(180))
            .enumerate()
        {
            if self.s.likes.contains_key(&p.key())
                || !filter.accepts(p, &self.s, &self.db)
                || !seen.insert(p.key())
            {
                continue;
            }
            let score: u32 = p
                .tags
                .split_whitespace()
                .take(128)
                .filter_map(|v| {
                    list.iter()
                        .find(|(q, _)| q.eq_ignore_ascii_case(v))
                        .map(|(_, w)| *w)
                })
                .sum();
            if score > 0 || idx < self.discovery.posts.len() {
                ranked.push((score, p));
            }
        }
        ranked.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        let cols = (ui.available_width() / 150.).floor().max(1.) as usize;
        let mut show = None;
        for (row, chunk) in ranked.chunks(cols).take(3).enumerate() {
            ui.horizontal(|ui| {
                for (col, (_, p)) in chunk.iter().enumerate() {
                    let (r, res) = ui.allocate_exact_size(vec2(138., 120.), Sense::click());
                    if ui.is_rect_visible(r) {
                        self.media.draw(ui, p, r, false, true);
                    }
                    if res
                        .on_hover_text(format!("{} · Open preview", p.site))
                        .clicked()
                    {
                        show = Some(row * cols + col);
                    }
                }
            });
        }
        if let Some(i) = show {
            let raw = ranked
                .into_iter()
                .take(cols * 3)
                .map(|(_, p)| p.clone())
                .collect::<Vec<_>>();
            self.generation += 1;
            self.tabs.push(Tab {
                generation: self.generation,
                term: "For You".into(),
                posts: raw.clone(),
                raw,
                preview: Some(i),
                filter: filter.clone(),
                ..Default::default()
            });
            self.tab = self.tabs.len() - 1;
            self.view = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn color_and_ai_filters() {
        let img = ColorImage::new(
            [3, 1],
            vec![Color32::RED, Color32::RED, Color32::TRANSPARENT],
        );
        let p = Post {
            tags: "sky ai-generated".into(),
            palette: palette(&img),
            ..Default::default()
        };
        assert_eq!(p.palette, vec![[255, 0, 0]]);
        let s = Settings::default();
        let db = Connection::open_in_memory().unwrap();
        let mut f = Filter {
            color: Some([250, 5, 5]),
            ai: 1,
            ..Default::default()
        };
        assert!(f.accepts(&p, &s, &db));
        f.ai = 2;
        assert!(!f.accepts(&p, &s, &db));
        f.ai = 0;
        f.color = Some([0, 0, 255]);
        assert!(!f.accepts(&p, &s, &db));
        let legacy: Filter = serde_json::from_str("{}").unwrap();
        assert!(legacy.accepts(&p, &s, &db));
    }
    #[test]
    fn random_is_stable_until_shuffle() {
        let rows: Vec<_> = (0..32)
            .map(|i| Post {
                id: i.to_string(),
                ..Default::default()
            })
            .collect();
        let ids = |seed, sort| {
            let mut v = rows.clone();
            Filter {
                seed,
                sort,
                ..Default::default()
            }
            .order(&mut v);
            v.into_iter().map(|p| p.id).collect::<Vec<_>>()
        };
        assert_eq!(ids(5, 0), ids(5, 0));
        assert_ne!(ids(5, 0), ids(6, 0));
        assert_eq!(ids(5, 4), ids(0, 0));
    }
    #[test]
    fn picks_combine_explicit_and_learned_interests() {
        let mut s = Settings::default();
        s.interests.push("forest".into());
        s.favorites.push("sky".into());
        s.likes
            .insert("abc".into(), vec!["robot".into(), "forest".into()]);
        assert_eq!(
            topics(&s),
            [
                ("forest".into(), 27),
                ("sky".into(), 10),
                ("robot".into(), 2)
            ]
        );
    }
}
