use super::*;
use std::{
    collections::HashMap,
    ops::Range,
    time::{Duration, Instant},
};

use framebird::catalog::query_for;
#[derive(Default, Clone)]
pub struct Stream {
    // (source page, first raw post, first visible post)
    pub pages: Vec<(u32, usize, usize)>,
    pub boards: Vec<Board>,
    pub busy: HashSet<String>,
    pub positions: HashMap<String, u32>,
    pub cursors: HashMap<String, String>,
    pub limit: u32,
    pub next: u32,
    pub held: HashMap<String, Post>,
    pub skipped: usize,
    pub padding: usize,
    pub offset: f32,
    pub layout: Option<(usize, f32)>,
    pub restore_offset: Option<f32>,
    pub last_load: Option<Instant>,
    pub empty_runs: u8,
    pub passive_loads: u8,
    pub paused_at_end: bool,
    pub fingerprints: HashMap<String, u64>,
}
impl Tab {
    pub fn current_range(&self) -> Range<usize> {
        let pages = &self.stream.pages;
        let i = pages
            .iter()
            .position(|p| p.0 == self.page)
            .unwrap_or_default();
        pages.get(i).map_or(0, |p| p.2)..pages.get(i + 1).map_or(self.posts.len(), |p| p.2)
    }
    pub fn selection_count(&self) -> usize {
        self.selected.len() + self.stream.held.len()
    }
    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.stream.held.clear()
    }
    pub fn download_items(&self) -> Vec<Post> {
        if self.selection_count() == 0 {
            return self.posts[self.current_range()].to_vec();
        }
        self.posts
            .iter()
            .enumerate()
            .filter(|(i, _)| self.selected.contains(i))
            .map(|(_, p)| p.clone())
            .chain(self.stream.held.values().cloned())
            .collect()
    }
    pub fn note_source(&mut self, name: &str, rows: &[Post], next: Continuation) {
        let s = &mut self.stream;
        if let Some(page) = s.positions.get_mut(name) {
            *page = page.saturating_add(1);
        }
        if let Some(cursor) = next.cursor {
            s.cursors.insert(name.into(), cursor);
        }
        if next.more == Some(false) || (rows.is_empty() && next.more != Some(true)) {
            s.boards.retain(|b| b.name != name);
            return;
        }
        if rows.is_empty() {
            return;
        }
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        for p in rows {
            p.key().hash(&mut hash)
        }
        let fingerprint = hash.finish();
        let repeated = self
            .stream
            .fingerprints
            .insert(name.to_owned(), fingerprint)
            == Some(fingerprint);
        if repeated {
            self.stream.boards.retain(|b| b.name != name)
        }
    }
    pub fn finish_page(&mut self) {
        if self.gallery_tab {
            return;
        }
        let stream = &mut self.stream;
        let filtered = !self.filter.rating.is_empty();
        let empty_limit = if filtered { 10 } else { 3 };
        // An empty response adds no data. Keep the preceding pages in place.
        if stream.pages.len() > 1 && stream.pages.last().is_some_and(|p| p.1 == self.raw.len()) {
            if self.pending != 0 {
                return;
            }
            stream.pages.pop();
            stream.empty_runs = stream.empty_runs.saturating_add(1);
            stream.paused_at_end = stream.empty_runs >= empty_limit;
            return;
        }
        if self.pending == 0
            && let Some(&(_, _, start)) = stream.pages.last()
        {
            if start == self.posts.len() {
                stream.empty_runs = stream.empty_runs.saturating_add(1)
            } else {
                stream.empty_runs = 0;
            }
        }
        // Do not walk a whole site when a local filter hides everything.
        if stream.empty_runs >= empty_limit {
            stream.paused_at_end = true
        }
        let keep = if filtered {
            64
        } else {
            (64 / stream.limit.max(1)).clamp(3, 64) as usize
        };
        // Sparse pages hold only matching rows. Keep enough of them to fill a grid.
        while stream.pages.len() > keep
            || (filtered && stream.pages.len() > 3 && self.raw.len() - stream.pages[1].1 >= 120)
        {
            let (_, raw_cut, cut) = stream.pages[1];
            for &i in &self.selected {
                if i < cut {
                    let post = &self.posts[i];
                    stream.held.insert(post.key(), post.clone());
                }
            }
            self.selected = self
                .selected
                .iter()
                .filter_map(|i| i.checked_sub(cut))
                .collect();
            self.preview = self.preview.and_then(|i| i.checked_sub(cut));
            self.raw.drain(..raw_cut);
            self.posts.drain(..cut);
            stream.pages.remove(0);
            for (_, raw, visible) in &mut stream.pages {
                *raw -= raw_cut;
                *visible -= cut;
            }
            stream.skipped += cut;
        }
    }
    pub fn grid_offset(&mut self, cols: usize, stride: f32) -> Option<f32> {
        let s = &mut self.stream;
        s.layout = Some((cols, stride));
        if let Some(offset) = s.restore_offset.take() {
            s.padding %= cols;
            return Some(offset);
        }
        if s.skipped == 0 {
            s.padding %= cols;
            return None;
        }
        let removed = s.padding + std::mem::take(&mut s.skipped);
        s.padding = removed % cols;
        s.offset = (s.offset - (removed / cols) as f32 * stride).max(0.);
        Some(s.offset)
    }
    pub fn near_end(
        &mut self,
        offset: f32,
        viewport: f32,
        content: f32,
        cols: usize,
        stride: f32,
    ) -> bool {
        let s = &mut self.stream;
        s.offset = offset;
        let first = ((offset / stride).floor() as usize * cols).saturating_sub(s.padding);
        if let Some(p) = s
            .pages
            .iter()
            .rev()
            .find(|p| p.2 <= first && p.2 < self.posts.len())
        {
            self.page = p.0;
        }
        if self.gallery_tab
            || s.boards.iter().all(|b| s.busy.contains(&b.name))
            || self.preview.is_some()
            || s.boards.is_empty()
            || s.next > 100000
            || s.paused_at_end
        {
            return false;
        }
        let remaining = content - viewport - offset;
        if remaining > stride * 2.0 {
            return false;
        }
        if s.passive_loads >= if self.filter.rating.is_empty() { 3 } else { 24 } {
            s.paused_at_end = true;
            return false;
        }
        remaining <= stride * 2.0 && (offset > 0. || content <= viewport + 1.)
    }
}
impl App {
    pub fn load_more(&mut self, ctx: &Context) {
        let t = &mut self.tabs[self.tab];
        if t.gallery_tab
            || t.stream
                .boards
                .iter()
                .all(|b| t.stream.busy.contains(&b.name))
        {
            return;
        }
        let s = &mut t.stream;
        if let Some(wait) = s
            .last_load
            .and_then(|time| Duration::from_millis(450).checked_sub(time.elapsed()))
        {
            ctx.request_repaint_after(wait);
            return;
        }
        s.boards
            .retain(|b| self.s.boards.iter().any(|x| x.enabled && x.base == b.base));
        if s.boards.is_empty() {
            return;
        }
        s.last_load = Some(Instant::now());
        s.passive_loads = s.passive_loads.saturating_add(1);
        let page = s.next;
        s.next += 1;
        // Late responses join the current display batch. Never advance a busy source.
        if s.pages.last().is_none_or(|p| p.1 != t.raw.len()) {
            s.pages.push((page, t.raw.len(), t.posts.len()));
        }
        for board in &s.boards {
            if !s.busy.insert(board.name.clone()) {
                continue;
            }
            let page = *s.positions.entry(board.name.clone()).or_insert(page);
            t.pending += 1;
            self.waiting.push_back(PendingSearch {
                generation: t.generation,
                board: board.clone(),
                query: query_for(board, &t.term, &t.filter.rating),
                page,
                limit: s.limit,
            });
        }
        self.dispatch(ctx);
        ctx.request_repaint();
    }
}
