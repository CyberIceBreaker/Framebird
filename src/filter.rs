use crate::{
    source::Post,
    store::{Settings, filename},
};
use rusqlite::Connection;
#[derive(Default, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Filter {
    pub seed: u64,
    pub ai: u8,
    pub color: Option<[u8; 3]>,
    pub tolerance: u8,
    pub text: String,
    pub rating: String,
    pub ext: String,
    pub min_width: u32,
    pub min_height: u32,
    pub hide_saved: bool,
    pub sort: usize,
}
fn compare<T: PartialOrd>(actual: T, expr: &str, parse: impl Fn(&str) -> Option<T>) -> bool {
    if let Some((a, b)) = expr.split_once("..") {
        if a.is_empty() && b.is_empty() {
            return false;
        }
        return (a.is_empty() || parse(a).is_some_and(|v| actual >= v))
            && (b.is_empty() || parse(b).is_some_and(|v| actual <= v));
    }
    for op in [">=", "<=", ">", "<", "=", ""] {
        if let Some(val) = expr.strip_prefix(op) {
            return parse(val).is_some_and(|v| match op {
                ">=" => actual >= v,
                "<=" => actual <= v,
                ">" => actual > v,
                "<" => actual < v,
                _ => actual == v,
            });
        }
    }
    false
}
fn number(value: &str, expr: &str) -> bool {
    value
        .parse::<f64>()
        .ok()
        .is_some_and(|v| compare(v, expr, |s| s.parse().ok()))
}
fn rating(v: &str) -> &str {
    match v {
        "s" | "safe" => "safe",
        "g" | "general" => "general",
        "q" | "questionable" => "questionable",
        "e" | "explicit" => "explicit",
        "sensitive" => "sensitive",
        _ => v,
    }
}
fn words(s: &str, v: &str) -> bool {
    s.split_whitespace().any(|tag| tag.eq_ignore_ascii_case(v))
}
fn saved(p: &Post, db: &Connection) -> bool {
    db.prepare_cached("SELECT EXISTS(SELECT 1 FROM jobs WHERE k=? AND state='Saved')")
        .and_then(|mut q| q.query_row([p.key()], |r| r.get(0)))
        .unwrap_or(false)
}
fn matches(p: &Post, line: &str, s: &Settings, db: &Connection) -> bool {
    line.split_whitespace().all(|raw| {
        let term = raw.strip_prefix('-').unwrap_or(raw);
        let neg = raw.starts_with('-');
        let hit = if let Some((key, v)) = term.split_once(':') {
            match key {
                "rating" => rating(&p.rating) == rating(v),
                "score" => number(&p.score, v),
                "id" => number(&p.id, v) || p.id == v,
                "width" => number(&p.width, v),
                "height" => number(&p.height, v),
                "date" => p.date.get(..10).is_some_and(|d| {
                    d.as_bytes()[4] == b'-' && compare(d.to_owned(), v, |t| Some(t.to_owned()))
                }),
                "ext" | "type" => p.ext.eq_ignore_ascii_case(v),
                "site" | "websitename" => p.site.eq_ignore_ascii_case(v),
                "website" => p
                    .link
                    .split('/')
                    .nth(2)
                    .is_some_and(|x| x.eq_ignore_ascii_case(v)),
                "md5" => p.md5.eq_ignore_ascii_case(v),
                "artist" => words(&p.artist, v),
                "author" => words(&p.author, v),
                "copyright" => words(&p.copyright, v),
                "character" => words(&p.character, v),
                "framebird" | "grabber" => match v {
                    "favorited" => s
                        .favorites
                        .iter()
                        .any(|f| !f.is_empty() && f.split_whitespace().all(|t| words(&p.tags, t))),
                    "inMd5List" => p.md5.len() == 32 && saved(p, db),
                    "alreadyExists" | "downloaded" => {
                        (v == "downloaded" && saved(p, db))
                            || filename(p, &s.pattern).is_ok_and(|path| {
                                std::path::Path::new(&s.folder).join(path).is_file()
                            })
                    }
                    _ => false,
                },
                _ => words(&p.tags, term),
            }
        } else {
            words(&p.tags, term)
        };
        hit != neg
    })
}
pub fn ai_tagged(p: &Post) -> bool {
    p.tags
        .split_whitespace()
        .chain(p.meta_tags.split_whitespace())
        .any(|t| {
            matches!(
                t.to_ascii_lowercase().as_str(),
                "ai_generated"
                    | "ai-generated"
                    | "ai_art"
                    | "ai_assisted"
                    | "ai-assisted"
                    | "ai-generated_art"
                    | "ai_generation"
            )
        })
}
pub fn shuffle_seed() -> u64 {
    use std::hash::BuildHasher;
    std::collections::hash_map::RandomState::new().hash_one(1u8) | 1
}
impl Filter {
    pub fn matches_palette(&self, p: &Post) -> bool {
        self.color.is_none_or(|target| {
            p.palette.iter().any(|rgb| {
                let distance: i32 = target
                    .iter()
                    .zip(rgb)
                    .map(|(&a, &b)| (a as i32 - b as i32).pow(2))
                    .sum();
                distance <= (i32::from(self.tolerance) + 24).pow(2)
            })
        })
    }

    pub fn accepts_rating(&self, p: &Post) -> bool {
        self.rating.is_empty()
            || self.rating.split(',').any(|selected| {
                if selected == "unrated" {
                    p.rating.is_empty() || p.rating == "unrated"
                } else {
                    !selected.is_empty() && selected == rating(&p.rating)
                }
            })
    }
    pub fn accepts(&self, p: &Post, s: &Settings, db: &Connection) -> bool {
        self.accepts_rating(p)
            && (self.ai == 0 || ai_tagged(p) == (self.ai == 1))
            && self.matches_palette(p)
            && (self.ext.is_empty() || p.ext == self.ext)
            && p.width.parse::<u32>().unwrap_or(0) >= self.min_width
            && p.height.parse::<u32>().unwrap_or(0) >= self.min_height
            && (!self.hide_saved || !saved(p, db))
            && matches(p, &self.text, s, db)
            && !s
                .blacklist
                .lines()
                .any(|line| !line.trim().is_empty() && matches(p, line, s, db))
    }
    pub fn order(&self, posts: &mut [Post]) {
        match self.sort {
            0 if self.seed != 0 => posts.sort_by_cached_key(|p| {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (self.seed, &p.site, &p.id, &p.md5).hash(&mut h);
                h.finish()
            }),
            1 => posts.sort_by_cached_key(|p| {
                std::cmp::Reverse(p.score.parse::<i64>().unwrap_or(i64::MIN))
            }),
            2 => posts.sort_by_cached_key(|p| {
                std::cmp::Reverse(
                    u64::from(p.width.parse::<u32>().unwrap_or_default())
                        * u64::from(p.height.parse::<u32>().unwrap_or_default()),
                )
            }),
            3 => posts.sort_by(|a, b| a.site.cmp(&b.site)),
            _ => {}
        }
    }
}
