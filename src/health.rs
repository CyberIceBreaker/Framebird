use crate::Post;
use anyhow::Result;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Ready,
    Empty,
    Authentication,
    RateLimited,
    Temporary,
    Failed,
    Query,
}

pub fn classify(message: &str) -> Category {
    let m = message.to_ascii_lowercase();
    if [
        "requires numeric tag",
        "cannot search",
        "requires a query",
        "requires a search",
        "enter a single hashtag",
    ]
    .iter()
    .any(|v| m.contains(v))
    {
        Category::Query
    } else if ["429", "rate limit", "too many requests"]
        .iter()
        .any(|s| m.contains(s))
    {
        Category::RateLimited
    } else if [
        "401",
        "403",
        "unauthorized",
        "api key",
        "access token",
        "sign in",
        "log in",
        "logged in",
        "login required",
        "requires an account",
        "access denied",
        "credential",
        "authentication",
    ]
    .iter()
    .any(|s| m.contains(s))
    {
        Category::Authentication
    } else if [
        "500",
        "502",
        "503",
        "504",
        "timeout",
        "timed out",
        "connect",
        "temporar",
        "connection reset",
    ]
    .iter()
    .any(|s| m.contains(s))
    {
        Category::Temporary
    } else {
        Category::Failed
    }
}
#[derive(Clone)]
struct Entry {
    category: Category,
    elapsed: Option<Duration>,
    until: Option<Instant>,
    failures: u32,
    preview: Option<bool>,
}
#[derive(Default)]
pub struct Monitor {
    entries: HashMap<String, Entry>,
}
#[derive(Debug, PartialEq)]
enum Badge {
    Lock,
    Warning,
}

impl Monitor {
    pub fn forget(&mut self, name: &str) {
        self.entries.remove(name);
    }
    fn badge(&self, b: &crate::Board) -> Option<Badge> {
        match self.entries.get(&b.name) {
            Some(e) => match e.category {
                Category::Authentication => Some(Badge::Lock),
                Category::Failed | Category::RateLimited | Category::Temporary => {
                    Some(Badge::Warning)
                }
                Category::Ready if e.preview == Some(false) => Some(Badge::Warning),
                _ => None,
            },
            None if b.account_required() => Some(Badge::Lock),
            None => None,
        }
    }
    pub fn indicator(&self, ui: &mut egui::Ui, b: &crate::Board) {
        use egui::*;
        let Some(badge) = self.badge(b) else { return };
        let (rect, response) = ui.allocate_exact_size(vec2(14., 16.), Sense::hover());
        let c = rect.center();
        let paint = ui.painter();
        match badge {
            Badge::Lock => {
                let color = if ui.visuals().dark_mode {
                    Color32::from_rgb(235, 185, 96)
                } else {
                    Color32::from_rgb(144, 85, 0)
                };
                paint.circle_stroke(c - vec2(0., 3.), 3., Stroke::new(1.6_f32, color));
                paint.rect_filled(
                    Rect::from_center_size(c + vec2(0., 2.5), vec2(11., 8.)),
                    2.,
                    color,
                );
                paint.circle_filled(c + vec2(0., 2.), 1.3, ui.visuals().panel_fill);
                response.on_hover_text(format!(
                    "Account, API key or site access required. Use More → Account or Test.\n{}",
                    b.hint()
                ));
            }
            Badge::Warning => {
                let color = ui.visuals().error_fg_color;
                paint.circle_stroke(c, 6., Stroke::new(1.5_f32, color));
                paint.line_segment(
                    [c - vec2(0., 3.5), c + vec2(0., 1.)],
                    Stroke::new(1.8_f32, color),
                );
                paint.circle_filled(c + vec2(0., 3.2), 1., color);
                response.on_hover_text(self.label(&b.name).unwrap_or_default());
            }
        }
    }

    pub fn record(&mut self, name: String, result: &Result<Vec<Post>>, elapsed: Option<Duration>) {
        let category = match result {
            Ok(posts) if posts.is_empty() => Category::Empty,
            Ok(_) => Category::Ready,
            Err(e) => classify(&format!("{e:#}")),
        };
        let failed = !matches!(category, Category::Ready | Category::Empty);
        let failures = if failed {
            self.entries
                .get(&name)
                .map_or(1, |e| e.failures.saturating_add(1))
        } else {
            0
        };
        let seconds = match category {
            Category::RateLimited => 60u64.saturating_mul(u64::from(failures.min(5))),
            Category::Temporary => 5u64.saturating_mul(u64::from(failures.min(6))),
            Category::Authentication | Category::Query | Category::Failed => 0,
            _ => 0,
        };
        self.entries.insert(
            name,
            Entry {
                category,
                elapsed,
                until: (seconds > 0).then(|| Instant::now() + Duration::from_secs(seconds)),
                failures,
                preview: None,
            },
        );
    }
    pub fn preview(&mut self, name: &str, ok: bool) {
        if let Some(entry) = self.entries.get_mut(name) {
            entry.preview = Some(ok);
        }
    }
    pub fn cooling(&self, name: &str) -> bool {
        self.entries
            .get(name)
            .and_then(|e| e.until)
            .is_some_and(|until| until > Instant::now())
    }
    pub fn priority(&self, name: &str) -> u8 {
        match self.entries.get(name) {
            None => 1,
            Some(e) if e.until.is_some_and(|t| t > Instant::now()) => 3,
            Some(e) if !matches!(e.category, Category::Ready | Category::Empty) => 2,
            Some(e) if e.elapsed.is_some_and(|d| d > Duration::from_secs(3)) => 2,
            Some(_) => 0,
        }
    }
    pub fn label(&self, name: &str) -> Option<String> {
        let e = self.entries.get(name)?;
        let status = match e.category {
            Category::Ready => match e.preview {
                Some(true) => "Healthy · preview OK",
                Some(false) => "Results · preview failed",
                None => "Results available",
            },
            Category::Query => "Check search format",
            Category::Empty => "No results",
            Category::Authentication => "Access or account required",
            Category::RateLimited => "Rate limited",
            Category::Temporary => "Temporary failure",
            Category::Failed => "Request failed",
        };
        let mut label = status.to_owned();
        if let Some(d) = e.elapsed {
            label.push_str(&format!(" · {} ms", d.as_millis()));
        }
        if let Some(t) = e.until {
            let remaining = t.saturating_duration_since(Instant::now()).as_secs();
            if remaining > 0 {
                label.push_str(&format!(" · cooldown {remaining}s"));
            }
        }
        Some(label)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn badges_follow_checks() {
        let b = crate::Board::custom("https://example.org", "Pixiv").unwrap();
        let mut h = Monitor::default();
        assert_eq!(h.badge(&b), Some(Badge::Lock));
        h.record(b.name.clone(), &Ok(vec![Post::default()]), None);
        assert_eq!(h.badge(&b), None);
        h.preview(&b.name, false);
        assert_eq!(h.badge(&b), Some(Badge::Warning));
        for (reason, badge) in [
            ("HTTP 401", Some(Badge::Lock)),
            ("HTTP 503", Some(Badge::Warning)),
            ("requires a query", None),
        ] {
            h.record(b.name.clone(), &Err(anyhow::anyhow!(reason)), None);
            assert_eq!(h.badge(&b), badge);
        }
        h.record(b.name.clone(), &Ok(vec![]), None);
        assert_eq!(h.badge(&b), None);
    }
    #[test]
    fn categories() {
        assert_eq!(classify("HTTP 429"), Category::RateLimited);
        assert_eq!(classify("HTTP 403"), Category::Authentication);
        assert_eq!(classify("operation timed out"), Category::Temporary);
        assert_eq!(classify("invalid JSON"), Category::Failed);
    }
    #[test]
    fn monitor_tracks_without_error_details() {
        let mut m = Monitor::default();
        assert_eq!(m.priority("a"), 1);
        m.record(
            "a".into(),
            &Err(anyhow::anyhow!("HTTP 429 secret")),
            Some(Duration::from_millis(42)),
        );
        assert_eq!(m.priority("a"), 3);
        assert!(m.cooling("a"));
        assert!(!m.label("a").unwrap().contains("secret"));
        m.record("a".into(), &Ok(vec![]), None);
        assert_eq!(m.priority("a"), 0);
        assert!(m.label("a").unwrap().contains("No results"));
    }
}
