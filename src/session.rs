use super::*;
use serde::{Deserialize, Serialize};

const MAX_TABS: usize = 8;
const MAX_POSTS: usize = 120;

#[derive(Default, Serialize, Deserialize)]
struct Snapshot {
    active: usize,
    tabs: Vec<SavedTab>,
}
#[derive(Default, Serialize, Deserialize)]
struct SavedTab {
    query: String,
    term: String,
    page: u32,
    filter: Filter,
    favorite: Option<String>,
    unseen: bool,
    raw: Vec<Post>,
    pages: Vec<(u32, usize, usize)>,
    boards: Vec<String>,
    limit: u32,
    next: u32,
    #[serde(default)]
    positions: std::collections::HashMap<String, u32>,
    offset: f32,
    padding: usize,
    gallery: bool,
}
pub(super) fn safe_post(mut p: Post) -> Post {
    // Never persist resolver payloads or URLs carrying credentials or tokens.
    p.identity = Default::default();
    p.resolver.clear();
    p.mirrors.clear();
    for field in [&mut p.url, &mut p.thumb, &mut p.sample, &mut p.link] {
        if let Ok(mut url) = reqwest::Url::parse(field) {
            if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
                field.clear();
            } else {
                url.set_query(None);
                url.set_fragment(None);
                *field = url.to_string();
            }
        } else {
            field.clear();
        }
    }
    p
}
impl App {
    fn session_bytes(&self) -> Result<Vec<u8>> {
        let eligible = |t: &&Tab| t.reverse.is_none() && !t.has_browser();
        let index = self
            .tabs
            .iter()
            .take(self.tab + 1)
            .filter(eligible)
            .count()
            .saturating_sub(1);
        let skip = index.saturating_sub(MAX_TABS - 1);
        let active = index - skip;
        let tabs = self
            .tabs
            .iter()
            .filter(eligible)
            .skip(skip)
            .take(MAX_TABS)
            .map(|t| {
                let mut restored;
                let t = if let Some(data) = &t.sleep {
                    restored = Tab {
                        raw: workspace::unpack(data)?,
                        query: t.query.clone(),
                        term: t.term.clone(),
                        page: t.page,
                        filter: t.filter.clone(),
                        favorite: t.favorite.clone(),
                        unseen: t.unseen,
                        gallery_tab: t.gallery_tab,
                        ..Default::default()
                    };
                    if !restored.raw.is_empty() {
                        restored.stream = t.stream.clone();
                        restored.refresh(&self.s, &self.db);
                    }
                    &restored
                } else {
                    t
                };
                // In very large multi-board pages, keep the visible neighborhood.
                let clipped = t.raw.len() > MAX_POSTS;
                let rows = if clipped { &t.posts } else { &t.raw };
                let (cols, stride) = t.stream.layout.unwrap_or((1, 1.));
                let first = ((t.stream.offset / stride).floor() as usize)
                    .saturating_mul(cols)
                    .saturating_sub(t.stream.padding);
                let start = if clipped {
                    first
                        .saturating_sub(24)
                        .min(rows.len().saturating_sub(MAX_POSTS))
                        / cols
                        * cols
                } else {
                    0
                };
                let end = rows.len().min(start + MAX_POSTS);
                let mut pages = Vec::new();
                let mut next = t.stream.next;
                for &(page, raw, visible) in &t.stream.pages {
                    let at = if clipped { visible } else { raw };
                    if at >= end && clipped {
                        next = page;
                        break;
                    }
                    if at <= start {
                        pages.clear();
                    }
                    pages.push((page, at.saturating_sub(start), 0));
                }
                if clipped
                    && end < rows.len()
                    && let Some(last) = pages.last()
                {
                    next = last.0;
                }
                Ok(SavedTab {
                    query: t.query.chars().take(4096).collect(),
                    term: t.term.chars().take(4096).collect(),
                    page: t.page,
                    filter: t.filter.clone(),
                    favorite: t.favorite.clone(),
                    unseen: t.unseen,
                    raw: rows[start..end].iter().cloned().map(safe_post).collect(),
                    next,
                    positions: t
                        .stream
                        .positions
                        .iter()
                        .map(|(k, v)| (k.clone(), (*v).min(next)))
                        .collect(),
                    pages,
                    boards: t.stream.boards.iter().map(|b| b.name.clone()).collect(),
                    limit: t.stream.limit,
                    offset: (t.stream.offset - (start / cols) as f32 * stride).max(0.),
                    padding: t.stream.padding,
                    gallery: t.gallery_tab,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let bytes = serde_json::to_vec(&Snapshot { active, tabs })?;
        anyhow::ensure!(
            bytes.len() <= 16 * 1024 * 1024,
            "Session exceeds size limit"
        );
        Ok(bytes)
    }
    fn save_session(&self) -> Result<()> {
        if !self.s.restore_tabs {
            self.db
                .execute("DROP TABLE IF EXISTS browser_session", [])?;
            return Ok(());
        }
        let bytes = self.session_bytes()?;
        self.db.execute("CREATE TABLE IF NOT EXISTS browser_session (id INTEGER PRIMARY KEY, data BLOB NOT NULL)", [])?;
        self.db.execute(
            "INSERT OR REPLACE INTO browser_session VALUES (1, ?1)",
            [&bytes],
        )?;
        Ok(())
    }
    pub(super) fn restore_session(&mut self) {
        let bytes: Option<Vec<u8>> = self
            .db
            .query_row(
                "SELECT data FROM browser_session WHERE id=1 AND length(data)<=16777216",
                [],
                |r| r.get(0),
            )
            .ok();
        let Some(snapshot) = bytes.and_then(|b| serde_json::from_slice::<Snapshot>(&b).ok()) else {
            return;
        };
        let mut tabs = Vec::new();
        for saved in snapshot.tabs.into_iter().take(MAX_TABS) {
            if saved.raw.len() > MAX_POSTS
                || saved.pages.iter().any(|p| p.1 > saved.raw.len())
                || saved.pages.windows(2).any(|w| w[0].1 > w[1].1)
            {
                continue;
            }
            self.generation += 1;
            let boards = self
                .s
                .boards
                .iter()
                .filter(|b| b.enabled && saved.boards.contains(&b.name))
                .cloned()
                .collect();
            let mut t = Tab {
                query: saved.query,
                term: saved.term,
                page: saved.page.max(1),
                filter: saved.filter,
                favorite: saved.favorite,
                unseen: saved.unseen,
                raw: saved.raw,
                generation: self.generation,
                gallery_tab: saved.gallery,
                ..Default::default()
            };
            t.stream.pages = saved.pages;
            t.stream.boards = boards;
            t.stream.limit = saved.limit;
            t.stream.next = saved.next;
            t.stream.positions = saved.positions;
            // Never persist continuation tokens. Restart cursor feeds and merge by post ID.
            for b in &t.stream.boards {
                if b.sequential() {
                    t.stream.positions.insert(b.name.clone(), 1);
                }
            }
            t.stream.offset = saved.offset.max(0.);
            t.stream.restore_offset = Some(t.stream.offset);
            t.stream.padding = saved.padding;
            t.refresh(&self.s, &self.db);
            tabs.push(t);
        }
        if !tabs.is_empty() {
            self.tab = snapshot.active.min(tabs.len() - 1);
            self.tabs = tabs;
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        let _ = self.save_session();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_keeps_active_browse_position_and_skips_private_tabs() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        {
            let mut app = App::with_profile(&ctx, dir.path()).unwrap();
            app.tabs.push(Tab {
                reverse: Some(reverse::Results {
                    engine: reverse::Engine::Artwork,
                    input: reverse::Input::File("private.png".into()),
                    error: None,
                }),
                ..Default::default()
            });
            let mut t = Tab {
                query: "forest".into(),
                term: "forest".into(),
                page: 4,
                ..Default::default()
            };
            t.raw = (0..400)
                .map(|n| Post {
                    id: n.to_string(),
                    site: "Test".into(),
                    ..Default::default()
                })
                .collect();
            t.posts = t.raw.clone();
            t.stream.pages.push((4, 0, 0));
            t.stream.layout = Some((4, 100.));
            t.stream.offset = 6000.;
            t.nap().unwrap();
            assert!(t.sleep.is_some());
            app.tabs.push(t);
            app.tab = 2;
        }
        let mut app = App::with_profile(&ctx, dir.path()).unwrap();
        assert_eq!((app.tab, app.tabs.len()), (1, 2));
        let t = &mut app.tabs[1];
        assert_eq!(t.query, "forest");
        assert_eq!(t.raw.len(), MAX_POSTS);
        let row = (t.grid_offset(4, 100.).unwrap() / 100.) as usize;
        assert_eq!(t.posts[row * 4].id, "240");
        app.s.restore_tabs = false;
        drop(app);
        assert_eq!(App::with_profile(&ctx, dir.path()).unwrap().tabs.len(), 1);
    }
    #[test]
    fn strips_private_url_data() {
        let p = safe_post(Post {
            url: "https://example.org/image?token=secret#x".into(),
            resolver: "secret".into(),
            ..Default::default()
        });
        assert_eq!(p.url, "https://example.org/image");
        assert!(p.resolver.is_empty());
    }
}
