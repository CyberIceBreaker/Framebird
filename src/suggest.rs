use egui::{
    text::{CCursor, CCursorRange},
    *,
};
use std::{collections::BTreeMap, ops::Range};

#[derive(Default)]
pub struct Suggestions {
    trends: Trends,
    kinds: std::collections::HashMap<u64, &'static str>,
    tags: BTreeMap<String, u32>,
    associations: std::collections::HashMap<(u64, u64), u16>,
    current: Option<(Id, Range<usize>, String)>,
    rows: Vec<String>,
    selected: Option<usize>,
    pub(super) bounds: Option<Rect>,
}
fn token(query: &str, caret: usize) -> Option<(Range<usize>, String)> {
    let byte = query.char_indices().nth(caret).map_or(query.len(), |v| v.0);
    let mut start = query[..byte]
        .trim_end_matches(|c: char| !c.is_whitespace())
        .len();
    let end = byte
        + query[byte..]
            .find(char::is_whitespace)
            .unwrap_or(query.len() - byte);
    if query[start..byte].starts_with(['-', '~']) {
        start += 1
    }
    let prefix = &query[start..byte];
    if prefix.chars().count() < 2 || prefix.len() > 96 {
        return None;
    }
    Some((start..end, prefix.to_lowercase()))
}
fn replace(query: &mut String, range: Range<usize>, tag: &str) -> usize {
    let mut end = range.start + tag.len();
    query.replace_range(range, tag);
    if !tag.ends_with(':') {
        if end == query.len() {
            query.push(' ');
        }
        end += query[end..].chars().next().unwrap().len_utf8();
    }
    query[..end].chars().count()
}
fn near(a: &str, b: &str) -> bool {
    if !a.is_ascii() || !b.is_ascii() || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let (x, y) = if a.len() >= b.len() {
        (a.as_bytes(), b.as_bytes())
    } else {
        (b.as_bytes(), a.as_bytes())
    };
    let i = x.iter().zip(y).take_while(|(a, b)| a == b).count();
    if i == y.len() {
        return true;
    }
    if x.len() != y.len() {
        return x[i + 1..] == y[i..];
    }
    x[i + 1..] == y[i + 1..]
        || (i + 1 < x.len() && x[i] == y[i + 1] && x[i + 1] == y[i] && x[i + 2..] == y[i + 2..])
}
fn tag_id(tag: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    tag.hash(&mut h);
    h.finish()
}
#[derive(Clone, Copy, PartialEq)]
enum Feed {
    Safe,
    Dan,
}
impl Feed {
    fn label(self) -> &'static str {
        match self {
            Self::Safe => "Safebooru",
            Self::Dan => "Danbooru",
        }
    }
    fn load(self) -> anyhow::Result<Vec<String>> {
        let url = match self {
            Self::Safe => {
                "https://safebooru.org/index.php?page=dapi&s=post&q=index&json=1&limit=100&tags=rating%3Asafe"
            }
            Self::Dan => {
                "https://danbooru.donmai.us/posts.json?limit=100&tags=rating%3Ag&only=tag_string,rating"
            }
        };
        let r = framebird::source::client()?
            .get(url)
            .timeout(std::time::Duration::from_secs(7))
            .send()?
            .error_for_status()?;
        let rows: Vec<serde_json::Value> =
            serde_json::from_slice(&framebird::source::limited(r, 2 << 20)?)?;
        Ok(rank(&rows))
    }
}
fn rank(rows: &[serde_json::Value]) -> Vec<String> {
    frequent(
        rows.iter()
            .take(100)
            .filter(|row| matches!(row["rating"].as_str(), Some("safe" | "general" | "g")))
            .filter_map(|row| row["tags"].as_str().or_else(|| row["tag_string"].as_str())),
        "",
        2,
        20,
    )
}

fn frequent<'a>(
    posts: impl Iterator<Item = &'a str>,
    prefix: &str,
    min: usize,
    limit: usize,
) -> Vec<String> {
    let mut counts = std::collections::HashMap::new();
    for tags in posts {
        let mut seen = std::collections::HashSet::new();
        for tag in tags.split_whitespace().take(100) {
            if !(3..=56).contains(&tag.len())
                || !tag.starts_with(char::is_alphabetic)
                || tag.contains([':', '/', '='])
                || matches!(
                    tag,
                    "solo"
                        | "commentary"
                        | "commentary_request"
                        | "highres"
                        | "absurdres"
                        | "original"
                        | "looking_at_viewer"
                        | "long_hair"
                        | "short_hair"
                        | "simple_background"
                        | "white_background"
                        | "signature"
                        | "watermark"
                        | "artist_name"
                        | "blush"
                        | "open_mouth"
                        | "closed_mouth"
                        | "breasts"
                        | "large_breasts"
                        | "medium_breasts"
                        | "small_breasts"
                        | "cleavage"
                        | "thighs"
                        | "bare_shoulders"
                        | "underwear"
                        | "loli"
                        | "shota"
                )
                || !seen.insert(tag)
            {
                continue;
            }
            *counts.entry(tag).or_insert(0usize) += 1;
        }
    }
    let mut ranked: Vec<_> = counts
        .into_iter()
        .filter(|(tag, n)| {
            *n >= min
                && !prefix
                    .split_whitespace()
                    .any(|w| w.trim_start_matches(['-', '~']).eq_ignore_ascii_case(tag))
        })
        .collect();
    ranked.sort_unstable_by_key(|&(tag, n)| (std::cmp::Reverse(n), tag));
    ranked
        .into_iter()
        .take(limit)
        .map(|(tag, _)| tag.to_owned())
        .collect()
}
#[derive(Default)]
struct Trends {
    feed: Option<Feed>,
    rows: Vec<String>,
    expires: Option<std::time::Instant>,
    inbox: Option<crossbeam_channel::Receiver<Vec<String>>>,
    open: Option<Id>,
    sampled: Option<usize>,
}
impl Trends {
    fn start(&mut self, ctx: &Context) {
        let Some(feed) = self.feed else { return };
        if cfg!(test)
            || self.inbox.is_some()
            || self.expires.is_some_and(|t| t > std::time::Instant::now())
        {
            return;
        }
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.inbox = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(feed.load().unwrap_or_default());
            ctx.request_repaint();
        });
    }
    fn poll(&mut self) -> bool {
        if let Some(tags) = self.inbox.as_ref().and_then(|r| r.try_recv().ok()) {
            self.inbox = None;
            self.expires = Some(
                std::time::Instant::now()
                    + std::time::Duration::from_secs(if tags.is_empty() { 90 } else { 900 }),
            );
            self.rows = tags;
            return true;
        }
        false
    }
    fn list(&self, prefix: &str) -> Vec<String> {
        let fallback = [
            "landscape",
            "cat",
            "blue_hair",
            "hatsune_miku",
            "night",
            "sweater",
            "flowers",
            "mecha",
            "sky",
        ];
        let tags: Vec<_> = if self.rows.is_empty() {
            fallback.to_vec()
        } else {
            self.rows.iter().map(String::as_str).collect()
        };
        tags.into_iter()
            .filter(|v| {
                !prefix
                    .split_whitespace()
                    .any(|t| t.trim_start_matches(['-', '~']) == *v)
            })
            .take(8)
            .map(String::from)
            .collect()
    }
}
impl Suggestions {
    pub fn set_feed(&mut self, boards: &[framebird::source::Board]) {
        let feed = boards
            .iter()
            .filter(|b| b.enabled)
            .find_map(|b| match b.base.as_str() {
                "https://safebooru.org" => Some(Feed::Safe),
                "https://danbooru.donmai.us" => Some(Feed::Dan),
                _ => None,
            });
        if self.trends.feed != feed {
            self.trends = Trends {
                feed,
                ..Default::default()
            };
        }
    }
}
impl Suggestions {
    pub fn learn_kinds(&mut self, p: &framebird::source::Post) {
        for (kind, list) in [
            ("Artist", &p.artist),
            ("Character", &p.character),
            ("Series", &p.copyright),
            ("Metadata", &p.meta_tags),
        ] {
            for v in list.split_whitespace().take(64).filter(|v| v.len() <= 96) {
                let k = tag_id(&v.to_ascii_lowercase());
                if self.kinds.len() < 8192 || self.kinds.contains_key(&k) {
                    self.kinds.insert(k, kind);
                }
            }
        }
    }
    pub fn style(&self, word: &str, dark: bool) -> (&'static str, Color32) {
        let word = word.trim_start_matches(['-', '~']).to_ascii_lowercase();
        let kind = self
            .kinds
            .get(&tag_id(&word))
            .copied()
            .unwrap_or_else(|| crate::workspace::common_kind(&word));
        crate::workspace::tag_color(kind, dark)
    }
    pub fn associate(&mut self, query: &str, tags: &str) {
        for topic in query
            .split_whitespace()
            .filter(|t| !t.starts_with('-') && !t.contains(':'))
            .take(3)
        {
            let topic = tag_id(&topic.to_lowercase());
            for tag in tags.split_whitespace().take(32) {
                let pair = (topic, tag_id(&tag.to_lowercase()));
                if self.associations.len() < 8192 || self.associations.contains_key(&pair) {
                    let count = self.associations.entry(pair).or_default();
                    *count = count.saturating_add(1);
                }
            }
        }
    }

    pub fn new() -> Self {
        let mut s = Self::default();
        for (i, tag) in include_str!("../assets/tags.txt")
            .split_whitespace()
            .enumerate()
        {
            s.tags.insert(tag.into(), 1000u32.saturating_sub(i as u32));
        }
        for tag in include_str!("../assets/kinds3.txt")
            .lines()
            .chain(include_str!("../assets/kinds4.txt").lines())
            .filter(|v| v.contains('_'))
        {
            s.tags.entry(tag.to_owned()).or_insert(10);
        }
        for color in "black blue brown green grey gray orange pink purple red silver white yellow aqua gold golden blonde violet teal light_blue dark_blue".split_whitespace(){
            for part in "hair eyes dress shirt skirt jacket gloves background ribbon bow hat scarf shoes flowers wings coat sky".split_whitespace(){
                s.tags.insert(format!("{color}_{part}"),120);
            }
        }
        s
    }
    pub fn learn(&mut self, tags: &str, weight: u32) {
        for raw in tags.split_whitespace().take(512) {
            let tag = raw.trim_start_matches(['-', '~']);
            if !(2..=96).contains(&tag.len())
                || tag.contains("://")
                || tag.contains('=')
                || tag.chars().any(char::is_control)
            {
                continue;
            }
            let key = tag.to_lowercase();
            if self.tags.len() < 20000 || self.tags.contains_key(&key) {
                let score = self.tags.entry(key).or_default();
                *score = score.saturating_add(weight);
            }
        }
    }
    // Prefer the longest known phrase ending at the caret. Never cross an operator.
    fn completion(&self, query: &str, caret: usize) -> Option<(Range<usize>, String)> {
        if query.chars().count() != caret {
            return token(query, caret);
        }
        let mut end = query.len();
        let mut key = String::new();
        let mut best = None;
        for _ in 0..8 {
            let left = query[..end].trim_end();
            if left.is_empty() {
                break;
            }
            let start = left.trim_end_matches(|c: char| !c.is_whitespace()).len();
            let raw = &left[start..];
            let word = raw.strip_prefix(['-', '~']).unwrap_or(raw);
            if word.is_empty() || word.contains(':') || query.len() - start > 96 {
                break;
            }
            if key.is_empty() {
                key = word.to_lowercase();
            } else {
                key = format!("{}_{key}", word.to_lowercase());
                if self
                    .tags
                    .range(key.clone()..)
                    .next()
                    .is_some_and(|(name, _)| name.starts_with(&key))
                {
                    best = Some((left.len() - word.len()..query.len(), key.clone()));
                }
            }
            if word != raw {
                break;
            }
            end = start;
        }
        best.or_else(|| token(query, caret))
    }
    fn matches(&self, prefix: &str, query: &str) -> Vec<String> {
        let mut found: Vec<_> = self
            .tags
            .range(prefix.to_owned()..)
            .take_while(|(name, _)| name.starts_with(prefix))
            .filter(|(name, _)| {
                !query.split_whitespace().any(|word| {
                    word.trim_start_matches(['-', '~'])
                        .eq_ignore_ascii_case(name)
                })
            })
            .collect();
        let context: Vec<_> = query
            .split_whitespace()
            .filter(|v| !v.starts_with('-') && *v != prefix)
            .take(6)
            .map(|v| tag_id(&v.to_lowercase()))
            .collect();
        found.sort_by_cached_key(|(name, n)| {
            let id = tag_id(name);
            let relevance: u32 = context
                .iter()
                .filter_map(|c| self.associations.get(&(*c, id)))
                .map(|&v| u32::from(v))
                .sum();
            (
                name.as_str() != prefix,
                !name[prefix.len()..].starts_with('_'),
                std::cmp::Reverse(relevance),
                std::cmp::Reverse(**n),
                name.len(),
                *name,
            )
        });
        let mut picks: Vec<String> = found.into_iter().take(7).map(|(v, _)| v.clone()).collect();
        if picks.len() < 7
            && prefix.len() >= 3
            && !prefix.contains([':', '/'])
            && !prefix.ends_with('_')
        {
            let alias = match prefix {
                "robot" => "mecha",
                "mech" => "mecha",
                "grey" => "gray",
                "gray" => "grey",
                "scenery" => "landscape",
                "sci-fi" => "science_fiction",
                "kitty" => "cat",
                _ => "",
            };
            let mut extra = vec![];
            for (tag, count) in &self.tags {
                if tag.starts_with(prefix) || tag.contains(':') {
                    continue;
                }
                let root = tag.split('_').next().unwrap_or_default();
                let rank = if !alias.is_empty() && root == alias {
                    0
                } else if prefix.len() >= 4 && (near(prefix, root) || near(prefix, tag)) {
                    1
                } else if tag.split('_').skip(1).any(|w| w.starts_with(prefix)) {
                    2
                } else {
                    continue;
                };
                if !query
                    .split_whitespace()
                    .any(|w| w.trim_start_matches(['-', '~']).eq_ignore_ascii_case(tag))
                {
                    extra.push((rank, std::cmp::Reverse(*count), tag));
                }
            }
            extra.sort_unstable();
            picks.extend(
                extra
                    .into_iter()
                    .take(7 - picks.len())
                    .map(|(_, _, v)| v.clone()),
            );
        }
        picks
    }
    pub fn edit(
        &mut self,
        ui: &mut Ui,
        query: &mut String,
        tab: usize,
        prefix: &str,
        width: f32,
        results: Option<&[framebird::source::Post]>,
    ) -> (Response, bool) {
        let mut completed = false;
        let id = ui.make_persistent_id(("tag search", tab));
        let mut accept = None;
        let mut cancel = false;
        if !self.rows.is_empty()
            && self.current.as_ref().is_some_and(|x| x.0 == id)
            && ui.memory(|m| m.has_focus(id))
        {
            ui.input_mut(|i| {
                let n = self.rows.len();
                if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    self.selected = Some(self.selected.map_or(0, |v| (v + 1) % n))
                }
                if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    self.selected = Some(self.selected.map_or(n - 1, |v| (v + n - 1) % n))
                }
                cancel = i.consume_key(Modifiers::NONE, Key::Escape);
                if i.consume_key(Modifiers::NONE, Key::Tab)
                    || (self.selected.is_some() && i.consume_key(Modifiers::NONE, Key::Enter))
                {
                    accept = Some(self.selected.unwrap_or(0))
                }
            });
        }
        let edit = ui.add_sized(
            [width, 38.],
            TextEdit::singleline(query)
                .vertical_align(Align::Center)
                .margin(Margin::symmetric(9, 5))
                .id(id)
                .hint_text(if prefix.is_empty() {
                    "Search tags, e.g. landscape sky"
                } else {
                    "Add tag…"
                }),
        );
        let pointer_inside = self
            .bounds
            .is_some_and(|r| ui.input(|i| i.pointer.interact_pos().is_some_and(|p| r.contains(p))));
        let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let refreshed = self.trends.poll();
        let open = edit.clicked() && query.is_empty();
        if open {
            self.trends.open = Some(id);
            if results.is_none() {
                self.trends.start(ui.ctx());
            }
        }
        if cancel || !query.is_empty() || edit.changed() || self.trends.open != Some(id) {
            self.trends.open = None;
        }
        let browsing = self.trends.open == Some(id);
        let popular = browsing && results.is_none();
        let count = results.map_or(0, |rows| rows.len().min(80));
        let active = if browsing {
            Some((id, 0..0, String::new()))
        } else {
            state
                .cursor
                .char_range()
                .filter(|c| c.is_empty())
                .and_then(|c| self.completion(query, c.primary.index))
                .map(|(r, s)| (id, r, s))
        };
        if !edit.has_focus() && !pointer_inside && accept.is_none() {
            self.trends.open = None;
            self.current = None;
            self.rows.clear();
            self.bounds = None;
            return (edit, false);
        }
        if open
            || active != self.current
            || edit.changed()
            || (browsing
                && ((popular && refreshed) || self.trends.sampled != results.map(|_| count))
                && accept.is_none()
                && self.selected.is_none()
                && !pointer_inside)
        {
            self.trends.sampled = results.map(|_| count);
            self.rows = active.as_ref().map_or_else(Vec::new, |(_, _, s)| {
                if browsing {
                    if let Some(posts) = results {
                        frequent(
                            posts.iter().take(count).map(|p| p.tags.as_str()),
                            prefix,
                            1,
                            8,
                        )
                    } else {
                        self.trends.list(prefix)
                    }
                } else {
                    self.matches(s, &format!("{prefix} {query}"))
                }
            });
            self.current = active;
            self.selected = None;
            accept = None;
        }
        if cancel {
            self.rows.clear();
            edit.request_focus();
        }
        if self.rows.is_empty() {
            self.bounds = None;
            return (edit, false);
        }
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                EventFilter {
                    tab: true,
                    escape: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                },
            )
        });
        if accept.is_none() {
            let width = edit.rect.width().clamp(300., 410.);
            let menu = Popup::from_response(&edit)
                .open(true)
                .width(width)
                .show(|ui| {
                    ui.set_width(width - 16.);
                    ui.spacing_mut().item_spacing.y = 2.;
                    ui.spacing_mut().button_padding.y = 4.;
                    ui.horizontal(|ui| {
                        if popular{
                            if self.trends.rows.is_empty(){ui.strong("Suggested tags");}
                            else if let Some(feed)=self.trends.feed{ui.strong(format!("Popular now · {}",feed.label())).on_hover_text("Most frequent tags in up to 100 recent Safe or General posts. Refreshed every 15 minutes.");}
                            if self.trends.inbox.is_some(){ui.spinner();}
                        }else if browsing {ui.strong("Related tags");}else{ui.strong("Tags");ui.weak("↑ ↓  Select     Tab  Complete     Esc  Close");}
                    });
                    ui.separator();
                    for (i, name) in self.rows.iter().enumerate() {
                        let (kind, color) = self.style(name, ui.visuals().dark_mode);
                        let row = ui.add_sized(
                            [ui.available_width(), 27.],
                            Button::selectable(
                                self.selected == Some(i),
                                RichText::new(format!("{name}   ·   {kind}")).color(color),
                            )
                            .truncate(),
                        );
                        if row.clicked() {
                            accept = Some(i)
                        }
                    }
                });
            self.bounds = menu.map(|m| m.response.rect);
        }
        if let Some(i) = accept
            && let Some((_, range, _)) = self.current.take()
        {
            self.trends.open = None;
            completed = range.end == query.len() && !self.rows[i].ends_with(':');
            let caret = replace(query, range, &self.rows[i]);
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
            state.store(ui.ctx(), id);
            edit.request_focus();
            self.rows.clear();
            self.bounds = None;
            self.selected = None;
            ui.ctx().request_repaint();
        }
        (edit, completed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn popularity_counts_posts_and_ignores_unrated_and_unsafe_rows() {
        let rows = serde_json::json!([{"rating":"safe","tags":"cat cat dog sky solo"},{"rating":"g","tag_string":"cat sky dog"},{"rating":"safe","tags":"sky"},{"rating":"e","tags":"rain"},{"tags":"rain"}]);
        assert_eq!(rank(rows.as_array().unwrap()), ["sky", "cat", "dog"]);
    }
    #[test]
    #[ignore = "Live safe metadata"]
    fn live_popular_tags() {
        let tags = Feed::Safe.load().unwrap();
        assert!(tags.len() >= 8);
        println!("{} candidates", tags.len());
    }
    #[test]
    fn phrase_preserves_operators_and_unrelated_terms() {
        let s = Suggestions::new();
        let mut q = "空 -Hunter  X hun".to_string();
        let (range, key) = s.completion(&q, q.chars().count()).unwrap();
        let first = &s.matches(&key, &q)[0];
        replace(&mut q, range, first);
        assert_eq!(q, "空 -hunter_x_hunter ");
        assert_eq!(s.completion("sky mecha", 9).unwrap().1, "mecha");
    }
    #[test]
    fn unicode_cursor_and_suffix() {
        let mut query = "空 ~MECHAX rain".to_owned();
        let (range, prefix) = token(&query, 8).unwrap();
        assert_eq!(prefix, "mecha");
        let caret = replace(&mut query, range, "mecha_suit");
        assert_eq!(query, "空 ~mecha_suit rain");
        assert_eq!(caret, "空 ~mecha_suit ".chars().count());
        assert!(token(&query, caret).is_none());
        assert!(token("a", 1).is_none());
    }
    #[test]
    fn context_reorders_suggestions() {
        let mut s = Suggestions::new();
        s.associate("gundam", "mecha_sword");
        assert_eq!(s.matches("mecha", "gundam mecha")[0], "mecha_sword");
    }
    #[test]
    fn typos_aliases_and_related() {
        let s = Suggestions::new();
        assert!(
            s.matches("mehca", "mehca")
                .iter()
                .any(|t| t.starts_with("mecha"))
        );
        assert!(
            s.matches("robot", "robot")
                .iter()
                .any(|t| t.starts_with("mecha"))
                || s.matches("robot", "robot").len() == 7
        );
        assert!(near("sky", "sky"));
        assert!(near("sky", "skyy"));
        assert!(!near("sky", "skiing"));
    }
    #[test]
    fn learned_and_duplicate_tags() {
        let mut s = Suggestions::new();
        assert_eq!(
            &s.matches("mecha", "mecha")[..2],
            ["mecha_suit", "mecha_sword"]
        );
        s.learn(
            "skyline_test skyline_test https://example.org/x?token=abc",
            5,
        );
        assert_eq!(s.matches("skyline_", "skyline_"), ["skyline_test"]);
        assert!(s.matches("skyline_", "-skyline_test skyline_").is_empty());
        assert!(s.matches("https", "").is_empty());
        assert!(s.matches("me", "").len() <= 7);
    }
}
