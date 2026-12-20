use egui::{
    text::{CCursor, CCursorRange},
    *,
};
use std::{collections::BTreeMap, ops::Range};

#[derive(Default)]
pub struct Suggestions {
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
impl Suggestions {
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
    fn matches(&self, prefix: &str, query: &str) -> Vec<String> {
        let mut found: Vec<_> = self
            .tags
            .range(prefix.to_owned()..)
            .take_while(|(name, _)| name.starts_with(prefix))
            .filter(|(name, _)| {
                name.as_str() != prefix
                    && !query.split_whitespace().any(|word| {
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
    ) -> Response {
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
            [width, 34.],
            TextEdit::singleline(query)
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
        let active = state
            .cursor
            .char_range()
            .filter(|c| c.is_empty())
            .and_then(|c| token(query, c.primary.index))
            .map(|(r, s)| (id, r, s));
        if !edit.has_focus() && !pointer_inside && accept.is_none() {
            self.current = None;
            self.rows.clear();
            self.bounds = None;
            return edit;
        }
        if active != self.current || edit.changed() {
            self.rows = active.as_ref().map_or_else(Vec::new, |(_, _, s)| {
                self.matches(s, &format!("{prefix} {query}"))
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
            return edit;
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
            let width = edit.rect.width().min(410.);
            let menu = Popup::from_response(&edit)
                .open(true)
                .width(width)
                .show(|ui| {
                    ui.set_width(width - 16.);
                    ui.spacing_mut().item_spacing.y = 2.;
                    ui.spacing_mut().button_padding.y = 4.;
                    ui.horizontal(|ui| {
                        ui.strong("Tags");
                        ui.weak("↑ ↓  Select     Tab  Complete     Esc  Close");
                    });
                    ui.separator();
                    for (i, name) in self.rows.iter().enumerate() {
                        let row = ui.add_sized(
                            [ui.available_width(), 25.],
                            Button::selectable(self.selected == Some(i), name).truncate(),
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
        edit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
