#![cfg_attr(windows, windows_subsystem = "windows")]
mod discovery;
mod health;
mod icons;
#[cfg(windows)]
mod image_close;
mod library;
#[cfg(target_os = "linux")]
mod linux;
mod media;
mod panels;
mod reverse;
mod scroll;
mod session;
mod source_manager;
mod suggest;
mod viewer;
mod workspace;
#[cfg(windows)]
mod yandex;
use anyhow::Result;
use crossbeam_channel::{Receiver, Sender, unbounded};
use egui::*;
use framebird::filter::Filter;
use framebird::{accounts::Credentials, adapters, catalog};
use framebird::{source::*, store::*};
use reqwest::blocking::Client;
use rusqlite::Connection;
use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
mod appearance;
mod chips;
use appearance::{accent, primary, shell};
#[derive(Default)]
struct Tab {
    plain: bool,
    chip_end: usize,
    sleep: Option<Vec<u8>>,
    idle: Option<std::time::Instant>,
    #[cfg(windows)]
    web: Option<yandex::Browser>,
    reverse: Option<reverse::Results>,
    raw: Vec<Post>,
    filter: Filter,
    favorite: Option<String>,
    unseen: bool,
    query: String,
    term: String,
    page: u32,
    posts: Vec<Post>,
    selected: HashSet<usize>,
    pending: usize,
    generation: u64,
    stream: scroll::Stream,
    preview: Option<usize>,
    gallery_tab: bool,
    auto_tags: String,
    auto_enabled: bool,
}
impl Tab {
    fn has_browser(&self) -> bool {
        #[cfg(windows)]
        {
            self.web.is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
}
const SEARCH_SLOTS: usize = 7;
enum Event {
    PreviewCheck(String, bool),
    Reverse(u64, reverse::Engine, Result<Vec<Post>>),
    Search(
        u64,
        String,
        Result<Vec<Post>>,
        std::time::Duration,
        Continuation,
    ),
    Batch(String, bool),
    Progress(i64, u64, Option<u64>),
    Saved(i64, Result<String>),
}
struct PendingSearch {
    generation: u64,
    board: Board,
    query: String,
    page: u32,
    limit: u32,
}
struct App {
    viewer: viewer::Viewer,
    discovery: discovery::Feed,
    desk: workspace::Desk,
    reverse: reverse::SearchBox,
    suggestions: suggest::Suggestions,
    filters_open: bool,
    closed_searches: std::collections::VecDeque<(String, Filter)>,
    focus_search: bool,
    icons: icons::Icons,
    log: std::collections::VecDeque<(String, bool)>,
    only_errors: bool,
    log_query: String,
    library: library::Library,
    fav_query: String,
    find_fav: String,
    waiting: std::collections::VecDeque<PendingSearch>,
    source_filter: String,
    only_failed: bool,
    failed: HashSet<String>,
    source_status: std::collections::HashMap<String, String>,
    delete_source: Option<Board>,
    shown_tab: Option<(usize, usize)>,
    editing: Option<Board>,
    account: Credentials,
    test_tags: String,

    custom_url: String,
    custom_kind: String,
    #[cfg(windows)]
    yandex_profile: std::path::PathBuf,
    _lock: std::fs::File,
    batch_pages: u32,
    batch_status: String,
    batching: bool,
    progress: std::collections::HashMap<i64, (u64, Option<u64>)>,
    inflight: usize,
    checking: usize,
    health: health::Monitor,
    db: Connection,
    s: Settings,
    c: Client,
    tabs: Vec<Tab>,
    tab: usize,
    view: usize,
    generation: u64,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    media: media::Media,
    status: String,
    active: usize,
    cancel: Arc<AtomicBool>,
    offset: usize,
    filter: usize,
    dirty: bool,
}
impl App {
    fn new(ctx: &Context) -> Result<Self> {
        Self::with_profile(ctx, &profile_dir()?)
    }
    fn with_profile(ctx: &Context, path: &std::path::Path) -> Result<Self> {
        let lock = lock_profile(path)?;
        let db = open_profile(path)?;
        let s = config(&db)?;
        let c = client()?;
        let (tx, rx) = unbounded();
        db.execute("UPDATE jobs SET state='Waiting' WHERE state='Active'", [])?;
        ctx.all_styles_mut(|style| {
            style.spacing.button_padding = vec2(9., 5.);
            style.spacing.item_spacing = vec2(8., 6.);
            style
                .text_styles
                .insert(TextStyle::Body, FontId::proportional(14.));
            style
                .text_styles
                .insert(TextStyle::Button, FontId::proportional(14.));
        });
        let mut icons = icons::Icons::default();
        icons.load(ctx, &s.boards);
        let mut suggestions = suggest::Suggestions::new();
        for q in s.recent.iter().chain(&s.favorites) {
            suggestions.learn(q, 500);
        }
        let mut a = Self {
            #[cfg(windows)]
            yandex_profile: path.join("YandexWebView"),
            reverse: Default::default(),
            viewer: Default::default(),
            discovery: Default::default(),
            desk: Default::default(),
            suggestions,
            filters_open: false,
            closed_searches: Default::default(),
            focus_search: false,
            icons,
            log: Default::default(),
            only_errors: false,
            log_query: String::new(),
            library: Default::default(),
            fav_query: String::new(),
            find_fav: String::new(),
            waiting: Default::default(),
            source_filter: String::new(),
            only_failed: false,
            failed: HashSet::new(),
            source_status: Default::default(),
            delete_source: None,
            shown_tab: None,
            editing: None,
            account: Default::default(),
            test_tags: String::new(),
            custom_url: String::new(),
            custom_kind: "dan".into(),
            _lock: lock,
            batch_pages: 2,
            batch_status: String::new(),
            batching: false,
            progress: Default::default(),
            inflight: 0,
            checking: 0,
            health: Default::default(),
            db,
            s,
            media: media::Media::new(c.clone(), ctx.clone()),
            c,
            tabs: vec![Tab::default()],
            tab: 0,
            view: 0,
            generation: 0,
            tx,
            rx,
            status: "Ready".into(),
            active: 0,
            cancel: Arc::new(false.into()),
            offset: 0,
            filter: 0,
            dirty: false,
        };
        if a.s.restore_tabs {
            a.restore_session();
        }
        for p in a.tabs.iter().flat_map(|t| &t.raw) {
            a.suggestions.learn_kinds(p);
        }
        a.theme(ctx);
        a.schedule(ctx);
        if let Some(query) = std::env::args().nth(1).filter(|_| !cfg!(test)) {
            if query == "--favorites" {
                a.view = 4;
                return Ok(a);
            }
            if query == "--log" {
                a.view = 5;
                return Ok(a);
            }
            if query == "--sources" {
                a.view = 2;
                return Ok(a);
            }
            if !a.tabs[a.tab].query.is_empty() || !a.tabs[a.tab].raw.is_empty() {
                a.tab = a.tabs.len();
                a.tabs.push(Tab::default());
            }
            a.tabs[a.tab].query = query;
            a.search(ctx, 1)
        }
        Ok(a)
    }
    fn search(&mut self, ctx: &Context, page: u32) {
        if !self.s.boards.iter().any(|b| b.enabled) {
            self.status = "Select at least one source".into();
            return;
        }
        if !self
            .s
            .boards
            .iter()
            .any(|b| b.enabled && !self.health.cooling(&b.name))
        {
            self.status = "Sources are cooling down. See Sources for retry times.".into();
            return;
        }
        self.generation += 1;
        let generation = self.generation;
        let t = &mut self.tabs[self.tab];
        let cursors = if page > 1 && t.term == t.query.trim() && t.stream.limit == self.s.size {
            t.stream
                .cursors
                .iter()
                .filter(|(name, _)| t.stream.positions.get(*name) == Some(&page))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        } else {
            Default::default()
        };
        *t = Tab {
            filter: t.filter.clone(),
            favorite: t.favorite.clone().filter(|f| f == t.query.trim()),
            unseen: t.unseen,
            generation,
            auto_tags: t.auto_tags.clone(),
            auto_enabled: t.auto_enabled,
            page,
            term: t.query.trim().into(),
            query: t.query.trim().to_owned(),
            ..Default::default()
        };
        if page == 1 || t.filter.seed == 0 {
            t.filter.seed = framebird::filter::shuffle_seed();
        }
        let limit = self.s.size;
        t.stream.cursors = cursors;
        t.stream.limit = limit;
        t.stream.next = page + 1;
        t.stream.pages.push((page, 0, 0));
        self.view = 0;
        if !t.term.is_empty() {
            self.s.recent.retain(|q| q != &t.term);
            self.s.recent.insert(0, t.term.clone());
            self.s.recent.truncate(30);
            self.dirty = true;
        }
        for board in self
            .s
            .boards
            .iter()
            .filter(|b| {
                b.enabled
                    && !self.health.cooling(&b.name)
                    && catalog::supports_rating(b, &t.filter.rating)
            })
            .cloned()
        {
            t.pending += 1;
            t.stream.boards.push(board.clone());
            t.stream.busy.insert(board.name.clone());
            t.stream.positions.insert(board.name.clone(), page);
            self.waiting.push_back(PendingSearch {
                generation,
                query: catalog::query_for(&board, &t.term, &t.filter.rating),
                board,
                page,
                limit,
            });
        }
        self.dispatch(ctx);
        self.status = format!("Page {page}");
    }
    fn dispatch(&mut self, ctx: &Context) {
        self.waiting.retain(|job| {
            job.generation == 0 || self.tabs.iter().any(|tab| tab.generation == job.generation)
        });
        let active = self.tabs[self.tab].generation;
        while self.inflight < SEARCH_SLOTS {
            // Keep slots available for interactive work during a catalog sweep.
            let Some(index) = self
                .waiting
                .iter()
                .enumerate()
                .filter(|(_, job)| job.generation != 0 || self.checking < 4)
                .min_by_key(|(_, job)| {
                    (
                        if job.generation == 0 {
                            2
                        } else if job.generation == active {
                            0
                        } else {
                            1
                        },
                        self.health.priority(&job.board.name),
                    )
                })
                .map(|(i, _)| i)
            else {
                break;
            };
            let Some(PendingSearch {
                generation,
                board,
                query,
                page,
                limit,
            }) = self.waiting.remove(index)
            else {
                break;
            };
            self.inflight += 1;
            if generation == 0 {
                self.checking += 1;
            }
            let mut next = Continuation {
                cursor: self
                    .tabs
                    .iter()
                    .find(|t| t.generation == generation && generation != 0)
                    .and_then(|t| t.stream.cursors.get(&board.name))
                    .cloned(),
                more: None,
            };
            let tx = self.tx.clone();
            let c = self.c.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let start = std::time::Instant::now();
                let r = search_page(&c, &board, &query, page, limit, &mut next);
                let elapsed = start.elapsed();
                let preview = if generation == 0 {
                    r.as_ref().ok().and_then(|v| media::check_preview(&c, v))
                } else {
                    None
                };
                let _ = tx.send(Event::Search(
                    generation,
                    board.name.clone(),
                    r,
                    elapsed,
                    next,
                ));
                if let Some(ok) = preview {
                    let _ = tx.send(Event::PreviewCheck(board.name, ok));
                }
                ctx.request_repaint();
            });
        }
    }
    fn schedule(&mut self, ctx: &Context) {
        while !self.s.paused && self.active < self.s.workers as usize {
            let j = match claim(&self.db) {
                Ok(Some(j)) => j,
                Ok(None) => break,
                Err(e) => {
                    self.status = e.to_string();
                    break;
                }
            };
            let c = self.c.clone();
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            let cancel = self.cancel.clone();
            self.active += 1;
            std::thread::spawn(move || {
                let r = download_progress(&c, &j, &cancel, |bytes, total| {
                    let _ = tx.send(Event::Progress(j.id, bytes, total));
                    ctx.request_repaint()
                });
                let _ = tx.send(Event::Saved(j.id, r));
                ctx.request_repaint();
            });
        }
    }
    fn poll(&mut self, ctx: &Context) {
        let failed = self.media.poll(ctx);
        if failed > 0 {
            self.record(
                format!("{failed} preview(s) unavailable after trying alternate URLs"),
                true,
            )
        }
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Event::PreviewCheck(name, ok) => self.health.preview(&name, ok),
                Event::Reverse(generation, engine, result) => {
                    self.finish_reverse(generation, engine, result)
                }
                Event::Batch(msg, done) => {
                    self.record(
                        msg.clone(),
                        msg.contains("failed") || msg.contains("cancelled"),
                    );
                    self.batch_status = msg;
                    self.batching = !done;
                    self.schedule(ctx);
                }
                Event::Search(generation, name, result, elapsed, next) => {
                    if generation == 0 {
                        self.checking -= 1;
                    }
                    if self.s.removed_boards.iter().any(|b| b.name == name) {
                        self.inflight -= 1;
                        if generation != 0
                            && let Some(t) =
                                self.tabs.iter_mut().find(|t| t.generation == generation)
                        {
                            t.stream.busy.remove(&name);
                            t.pending = t.pending.saturating_sub(1);
                            t.finish_page();
                        }
                        self.dispatch(ctx);
                        continue;
                    }
                    self.health.record(name.clone(), &result, Some(elapsed));
                    self.inflight -= 1;
                    self.dispatch(ctx);
                    let desc = describe(&result);
                    let message = if result.is_err() {
                        match panels::safe_reason(&desc) {
                            "See Downloads for details" => {
                                "Request failed. See Sources for details."
                            }
                            reason => reason,
                        }
                    } else {
                        &desc
                    };
                    self.record(format!("{name}   {message}"), result.is_err());
                    if generation == 0
                        || !self
                            .source_status
                            .get(&name)
                            .is_some_and(|v| v == "Testing...")
                    {
                        self.source_status.insert(name.clone(), desc);
                    }
                    if result.is_err() {
                        self.failed.insert(name.clone());
                    } else {
                        self.failed.remove(&name);
                    }
                    if generation == 0 {
                        continue;
                    }
                    let mut automatic = vec![];
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.generation == generation) {
                        t.pending -= 1;
                        t.stream.busy.remove(&name);
                        match result {
                            Ok(mut b) => {
                                t.note_source(&name, &b, next);
                                if !t.gallery_tab && !t.filter.rating.is_empty() {
                                    b.retain(|p| t.filter.accepts_rating(p));
                                }
                                let previous = t.raw.len();
                                merge(&mut t.raw, b, &self.s.block, &self.s.require);
                                if t.auto_enabled && !t.auto_tags.trim().is_empty() {
                                    automatic.extend(
                                        t.raw[previous..]
                                            .iter()
                                            .filter(|p| {
                                                t.visible(p, &self.s, &self.db)
                                                    && t.auto_tags.split_whitespace().any(|k| {
                                                        p.tags
                                                            .split_whitespace()
                                                            .any(|x| x.eq_ignore_ascii_case(k))
                                                    })
                                            })
                                            .cloned(),
                                    );
                                }
                                t.refresh(&self.s, &self.db);
                                for p in &t.raw[previous..] {
                                    if t.visible(p, &self.s, &self.db) {
                                        self.suggestions.learn_kinds(p);
                                        self.suggestions.learn(&p.tags, 5);
                                        self.suggestions.associate(&t.term, &p.tags);
                                    }
                                }
                            }
                            Err(_) => t.stream.boards.retain(|b| b.name != name),
                        }
                        t.finish_page();
                    }
                    if !automatic.is_empty() {
                        self.queue(ctx, automatic)
                    }
                }
                Event::Progress(id, bytes, total) => {
                    self.progress.insert(id, (bytes, total));
                }
                Event::Saved(id, r) => {
                    self.progress.remove(&id);
                    self.active -= 1;
                    let (state, detail) = match r {
                        Ok(path) => ("Saved", path),
                        Err(e) if e.to_string() == "Cancelled" => ("Cancelled", String::new()),
                        Err(e) => ("Failed", e.to_string()),
                    };
                    self.record(
                        format!(
                            "Download #{id}   {state}   {}",
                            if state == "Failed" {
                                panels::safe_reason(&detail)
                            } else {
                                ""
                            }
                        ),
                        state == "Failed",
                    );
                    self.status = format!("{state}  {detail}");
                    if let Err(e) = self.db.execute(
                        "UPDATE jobs SET state=?,detail=? WHERE id=?",
                        rusqlite::params![state, detail, id],
                    ) {
                        self.status = e.to_string()
                    } else if state == "Saved" {
                        for t in &mut self.tabs {
                            if t.filter.hide_saved
                                || t.filter.text.contains("grabber:")
                                || t.filter.text.contains("framebird:")
                                || self.s.blacklist.contains("grabber:")
                                || self.s.blacklist.contains("framebird:")
                            {
                                t.refresh(&self.s, &self.db)
                            }
                        }
                    }
                    self.schedule(ctx);
                }
            }
        }
    }
    fn queue(&mut self, ctx: &Context, items: Vec<Post>) {
        let skipped = items.iter().filter(|p| !p.downloadable()).count();
        self.status = match enqueue(&self.db, &self.s, items.into_iter()) {
            Ok(n) => format!(
                "{n} queued. {skipped} page or gallery links skipped. Existing entries skipped."
            ),
            Err(e) => e.to_string(),
        };
        self.record(self.status.clone(), !self.status.contains("queued"));
        self.schedule(ctx)
    }
    fn batch(&mut self, ctx: &Context) {
        if self.tabs[self.tab].filter.color.is_some() {
            self.status =
                "Color search applies to loaded images. Select matching images to download.".into();
            return;
        }
        let t = &self.tabs[self.tab];
        let q = t.term.clone();
        let start = t.page;
        let count = self.batch_pages;
        let filter = t.filter.clone();
        let fav = t.favorite.clone().filter(|_| t.unseen);
        if self.batching || !self.s.boards.iter().any(|b| b.enabled) {
            return;
        }
        self.batching = true;
        self.batch_status = "Loading pages...".into();
        self.view = 1;
        let s = self.s.clone();
        let tx = self.tx.clone();
        let c = self.c.clone();
        let ctx = ctx.clone();
        let cancel = self.cancel.clone();
        std::thread::spawn(move || {
            let notify = |msg, done| {
                let _ = tx.send(Event::Batch(msg, done));
                ctx.request_repaint();
            };
            let run = || -> Result<String> {
                let db = database()?;
                let mut added = 0;
                let mut errors = 0;
                let mut last = String::new();
                let mut seen = HashSet::new();
                let mut progress = std::collections::HashMap::<String, Continuation>::new();
                for n in 0..count {
                    let mut items = vec![];
                    let mut received = false;
                    for board in &s.boards {
                        if !board.enabled || !catalog::supports_rating(board, &filter.rating) {
                            continue;
                        }
                        anyhow::ensure!(!cancel.load(Ordering::Relaxed), "Batch cancelled");
                        let next = progress.entry(board.name.clone()).or_default();
                        if next.more == Some(false) {
                            continue;
                        }
                        match search_page(
                            &c,
                            board,
                            &catalog::query_for(board, &q, &filter.rating),
                            start + n,
                            s.size,
                            next,
                        ) {
                            Ok(rows) => {
                                received |= !rows.is_empty() || next.more == Some(true);
                                merge(&mut items, rows, &s.block, &s.require)
                            }
                            Err(e) => {
                                errors += 1;
                                last = format!("{}  {e}", board.name)
                            }
                        }
                    }
                    if !received {
                        break;
                    }
                    let tx = db.unchecked_transaction()?;
                    // Acquire the writer before observing cancellation so a concurrent cancel always wins.
                    tx.execute("UPDATE jobs SET state=state WHERE 0", [])?;
                    anyhow::ensure!(!cancel.load(Ordering::Relaxed), "Batch cancelled");
                    added += enqueue_rows(
                        &tx,
                        &s,
                        items.into_iter().filter(|p| {
                            filter.accepts(p, &s, &db)
                                && !panels::viewed(&db, fav.as_deref(), p)
                                && seen.insert(p.key())
                        }),
                    )?;
                    tx.commit()?;
                    notify(
                        format!(
                            "Page {} of {count}   /   {added} queued   /   {errors} errors   {last}",
                            n + 1
                        ),
                        false,
                    );
                    if n + 1 < count {
                        std::thread::sleep(std::time::Duration::from_millis(900))
                    }
                }
                Ok(format!(
                    "Batch complete   /   {added} queued   /   {errors} errors   {last}"
                ))
            };
            notify(run().unwrap_or_else(|e| e.to_string()), true);
        });
    }
    fn reorder_tab(&mut self, from: usize, slot: usize) {
        if from >= self.tabs.len() || slot > self.tabs.len() {
            return;
        }
        let to = slot - usize::from(slot > from);
        if from == to {
            return;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.tab = if self.tab == from {
            to
        } else if from < self.tab && self.tab <= to {
            self.tab - 1
        } else if to <= self.tab && self.tab < from {
            self.tab + 1
        } else {
            self.tab
        };
        self.shown_tab = None;
    }
    fn tab_bar(&mut self, ui: &mut Ui) -> scroll_area::ScrollAreaOutput<()> {
        let mut remove = None;
        let mut drop_at = None;
        let drag_id = ui.make_persistent_id("dragging-search-tab");
        let mut dragging = ui.data(|d| d.get_temp::<usize>(drag_id));
        let reveal = self.shown_tab != Some((self.tab, self.tabs.len())) || self.focus_search;
        self.shown_tab = Some((self.tab, self.tabs.len()));
        let output = ui
            .horizontal(|ui| {
                let gap = ui.spacing().item_spacing.x;
                let width = (ui.available_width() - gap - 101.).max(1.);
                let area = ui
                    .scope(|ui| {
                        ui.style_mut().always_scroll_the_only_direction = true;
                        ui.spacing_mut().scroll.floating = false;
                        ui.spacing_mut().scroll.bar_width = 6.;
                        ScrollArea::horizontal()
                            .id_salt("open-tabs")
                            .animated(false)
                            .max_width(width)
                            .auto_shrink([true, true])
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if dragging.is_some()
                                        && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
                                    {
                                        let clip = ui.clip_rect();
                                        if clip.contains(pos)
                                            && (pos.x < clip.left() + 24.
                                                || pos.x > clip.right() - 24.)
                                        {
                                            ui.scroll_with_delta(vec2(
                                                if pos.x < clip.center().x { 14. } else { -14. },
                                                0.,
                                            ));
                                            ui.ctx().request_repaint();
                                        }
                                    }
                                    for (i, t) in self.tabs.iter().enumerate() {
                                        let title: String = if t.term.is_empty() {
                                            "Browse".into()
                                        } else {
                                            t.term.chars().take(22).collect()
                                        };
                                        let button = ui
                                            .add(
                                                Button::selectable(
                                                    self.tab == i,
                                                    if t.sleep.is_some() {
                                                        format!("zz  {title}")
                                                    } else {
                                                        title
                                                    },
                                                )
                                                .sense(Sense::click_and_drag()),
                                            )
                                            .on_hover_cursor(CursorIcon::Grab);
                                        if button.drag_started() {
                                            dragging = Some(i);
                                            ui.data_mut(|d| d.insert_temp(drag_id, i));
                                        }
                                        #[cfg(test)]
                                        ui.ctx().data_mut(|d| {
                                            d.insert_temp(Id::new(("test tab", i)), button.rect)
                                        });
                                        let mut bounds = button.rect;
                                        if button.clicked() {
                                            self.tab = i;
                                        }
                                        if self.tabs.len() > 1 || t.has_browser() {
                                            let close =
                                                ui.small_button("×").on_hover_text("Close tab");
                                            bounds = bounds.union(close.rect);
                                            if close.clicked() || button.middle_clicked() {
                                                remove = Some(i);
                                            }
                                        }
                                        if let Some(from) = dragging
                                            && let Some(pos) =
                                                ui.input(|i| i.pointer.interact_pos())
                                        {
                                            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                                            if i == from {
                                                ui.painter().rect_stroke(
                                                    bounds,
                                                    3.,
                                                    Stroke::new(1_f32, accent(ui)),
                                                    StrokeKind::Inside,
                                                );
                                            }
                                            if bounds.y_range().expand(12.).contains(pos.y)
                                                && (bounds
                                                    .x_range()
                                                    .expand(gap * 0.5)
                                                    .contains(pos.x)
                                                    || (i == 0 && pos.x < bounds.left())
                                                    || (i + 1 == self.tabs.len()
                                                        && pos.x > bounds.right()))
                                            {
                                                let after = pos.x > bounds.center().x;
                                                drop_at = Some((from, i + usize::from(after)));
                                                ui.painter().vline(
                                                    if after {
                                                        bounds.right() + 2.
                                                    } else {
                                                        bounds.left() + 1.
                                                    },
                                                    bounds.y_range(),
                                                    Stroke::new(3_f32, accent(ui)),
                                                );
                                            }
                                        }
                                        if self.tab == i {
                                            if reveal {
                                                ui.scroll_to_rect(bounds, None);
                                            }
                                            ui.painter().hline(
                                                button.rect.x_range(),
                                                button.rect.top(),
                                                Stroke::new(2_f32, accent(ui)),
                                            );
                                        }
                                    }
                                });
                            })
                    })
                    .inner;
                if ui
                    .add_sized(
                        [96., 32.],
                        Button::new(RichText::new("+  New tab").strong().color(accent(ui))),
                    )
                    .on_hover_text("New search tab (Ctrl+T)")
                    .clicked()
                {
                    self.tab = self.tabs.len();
                    self.tabs.push(Tab::default());
                    self.focus_search = true;
                }
                area
            })
            .inner;
        if remove.is_some() || ui.input(|i| !i.pointer.primary_down() || i.key_pressed(Key::Escape))
        {
            ui.data_mut(|d| d.remove::<usize>(drag_id));
            if let Some(i) = remove {
                self.close_tab(i);
            } else if let Some((from, slot)) = drop_at
                && ui.input(|i| i.pointer.primary_released() && !i.key_pressed(Key::Escape))
            {
                self.reorder_tab(from, slot);
                ui.ctx().request_repaint();
            }
        }
        output
    }
    fn browse(&mut self, ui: &mut Ui) {
        self.tab_bar(ui);
        if let Err(e) = self.tabs[self.tab].wake(&self.s, &self.db) {
            ui.label(format!("Could not restore tab: {e}"));
            return;
        }
        ui.add_space(6.);
        #[cfg(windows)]
        if self.tabs[self.tab].web.is_some() {
            self.focus_search = false;
            let tab = &mut self.tabs[self.tab];
            let search = tab.reverse.as_ref().unwrap();
            ui.horizontal_wrapped(|ui| {
                ui.strong(search.engine.name());
                if let reverse::Input::Item(p) = &search.input {
                    let (r, _) = ui.allocate_exact_size(vec2(55., 38.), Sense::hover());
                    self.media.draw(ui, p, r, false, false);
                }
                ui.label(search.input.label().chars().take(44).collect::<String>());
            });
            let web = tab.web.as_mut().unwrap();
            if web.show(ui) {
                self.close_tab(self.tab);
                return;
            }
            if let Some(posts) = web.take_matches() {
                let generation = tab.generation;
                tab.web = None;
                self.finish_reverse(generation, reverse::Engine::YandexWeb, Ok(posts));
                ui.ctx().request_repaint();
            }
            return;
        }
        let mut page = None;
        let mut gallery = None;
        let mut lookup = None;
        let mut reverse_input = None;
        let mut batch = false;
        let mut more = false;
        let mut queue = vec![];
        let t = &mut self.tabs[self.tab];
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 38.;
            ui.set_min_height(38.);
            self.suggestions.set_feed(&self.s.boards);
            let edit = chips::field(
                ui,
                t,
                &mut self.suggestions,
                self.tab,
                std::mem::take(&mut self.focus_search),
            );
            if ui
                .button("Paste")
                .on_hover_text("Replace search with clipboard text")
                .clicked()
            {
                match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                    Ok(text) => {
                        t.chip_end = 0;
                        t.query = text.split_whitespace().collect::<Vec<_>>().join(" ");
                        let mut state = TextEdit::load_state(ui.ctx(), edit.id).unwrap_or_default();
                        state.cursor.set_char_range(Some(text::CCursorRange::one(
                            text::CCursor::new(t.query.chars().count()),
                        )));
                        state.store(ui.ctx(), edit.id);
                        edit.request_focus();
                    }
                    Err(_) => self.status = "No text available on the clipboard".into(),
                }
            }
            let fav = self.s.favorites.iter().position(|s| s == t.query.trim());
            if ui
                .button(if fav.is_some() { "★" } else { "☆" })
                .on_hover_text("Toggle saved search")
                .clicked()
                && !t.query.trim().is_empty()
            {
                if let Some(i) = fav {
                    let removed = self.s.favorites.remove(i);
                    let _ = self
                        .db
                        .execute("DELETE FROM viewed WHERE favorite=?", [&removed]);
                } else {
                    self.s.favorites.push(t.query.trim().to_owned())
                }
                self.dirty = true
            }
            let active = self.filters_open
                || t.filter.ai != 0
                || t.filter.color.is_some()
                || t.filter.hide_saved
                || !t.filter.rating.is_empty()
                || !t.filter.text.is_empty()
                || !t.filter.ext.is_empty()
                || t.filter.min_width > 0
                || t.filter.min_height > 0;
            if ui
                .add_sized([70., 38.], Button::selectable(active, "Filters"))
                .clicked()
            {
                self.filters_open = !self.filters_open
            }
            if primary(ui, "Search").clicked()
                || edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
            {
                page = Some(1)
            }
        });
        if let Some(matches) = &t.reverse {
            ui.horizontal_wrapped(|ui| {
                ui.strong(matches.engine.name());
                if let reverse::Input::Item(p) = &matches.input {
                    let (r, _) = ui.allocate_exact_size(vec2(55., 38.), Sense::hover());
                    self.media.draw(ui, p, r, false, false);
                }
                ui.label(matches.input.label().chars().take(44).collect::<String>());
                if t.pending == 0 && ui.button("Search again").clicked() {
                    reverse_input = Some(matches.input.clone())
                }
            });
            if let Some(error) = &matches.error {
                ui.label(error);
            } else if matches.engine == reverse::Engine::YandexWeb && t.raw.is_empty() {
                ui.weak("No matches found. Try another image or provider.");
            }
        }
        let old_rating = t.filter.rating.clone();
        self.dirty |= panels::filter_bar(ui, t, &mut self.s, &self.db, self.filters_open);
        let scanning = discovery::scan(t, &mut self.media, ui, &self.s, &self.db);
        if old_rating != t.filter.rating && !t.gallery_tab {
            page = Some(1);
            ui.ctx().request_repaint();
        }
        if let Some(fav) = t.favorite.clone() {
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut t.unseen, "Unviewed only").changed() {
                    t.refresh(&self.s, &self.db);
                }
                if ui.button("Mark page viewed").clicked() {
                    match panels::mark_seen(&self.db, &fav, &t.posts[t.current_range()]) {
                        Ok(()) => t.refresh(&self.s, &self.db),
                        Err(e) => self.status = e.to_string(),
                    }
                }
            });
        }
        ui.separator();
        if t.auto_enabled && !t.auto_tags.trim().is_empty() {
            ui.label(format!("Auto-download enabled for {}", t.auto_tags));
        }
        if t.generation == 0 {
            let enabled = self.s.boards.iter().filter(|b| b.enabled).count();
            ScrollArea::vertical()
                .id_salt("browse-start")
                .show(ui, |ui| {
                    ui.add_space((ui.available_height() * 0.15).min(88.));
                    ui.vertical_centered(|ui| {
                        ui.heading("Browse images");
                        ui.add_space(4.);
                        ui.weak(match enabled {
                            0 => "Choose a source in the sidebar to start browsing.".into(),
                            1 => "Search by tag or explore the latest posts from 1 source.".into(),
                            _ => format!(
                                "Search by tag or explore the latest posts from {enabled} sources."
                            ),
                        });
                        ui.add_space(14.);
                        ui.allocate_ui_with_layout(
                            vec2(278., 34.),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                if enabled == 0 {
                                    if primary(ui, "Choose sources").clicked() {
                                        self.view = 2;
                                    }
                                } else if primary(ui, "Browse latest").clicked() {
                                    t.query.clear();
                                    page = Some(1);
                                }
                                if ui
                                    .add_sized([146., 32.], Button::new("Search by image…"))
                                    .clicked()
                                {
                                    self.reverse.choose();
                                }
                            },
                        );
                        if enabled > 0 && !self.s.recent.is_empty() {
                            ui.add_space(26.);
                            ui.weak("RECENT SEARCHES");
                            ui.add_space(5.);
                            for q in self.s.recent.iter().take(4) {
                                if ui
                                    .add_sized(
                                        [ui.available_width().min(340.), 30.],
                                        Button::new(q).truncate(),
                                    )
                                    .on_hover_text(q)
                                    .clicked()
                                {
                                    t.query = q.clone();
                                    page = Some(1);
                                }
                            }
                        }
                    });
                });
        } else {
            if t.preview.is_none()
                && !t.posts.is_empty()
                && !ui.ctx().egui_wants_keyboard_input()
                && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space))
            {
                t.preview = Some(
                    t.selected
                        .iter()
                        .copied()
                        .min()
                        .unwrap_or_else(|| t.current_range().start.min(t.posts.len() - 1)),
                );
            }
            let height = 46.;
            let mut footer = ui.available_rect_before_wrap();
            footer.min.y = (footer.max.y - height).max(footer.min.y);
            {
                let ui = &mut ui.new_child(UiBuilder::new().id_salt("footer").max_rect(footer));
                ui.painter().rect_filled(footer, 0., shell(ui));
                ui.spacing_mut().item_spacing = vec2(6., 4.);
                ui.painter().hline(
                    footer.x_range(),
                    footer.top(),
                    ui.visuals().widgets.noninteractive.bg_stroke,
                );
                ui.add_space(7.);
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 30.;
                    ui.add_space(4.);
                    if t.gallery_tab {
                        ui.strong(if t.reverse.is_some() {
                            "Image matches"
                        } else {
                            "Gallery"
                        });
                    } else {
                        if ui
                            .add_enabled(t.page > 1, Button::new("‹"))
                            .on_hover_text("Previous page")
                            .clicked()
                        {
                            page = Some(t.page - 1)
                        }
                        let mut jump = t.page;
                        if ui
                            .add(DragValue::new(&mut jump).prefix("Page ").range(1..=100000))
                            .changed()
                        {
                            page = Some(jump)
                        }
                        if ui.button("›").on_hover_text("Next page").clicked() {
                            page = Some(t.page + 1)
                        }
                    }
                    if t.posts.is_empty() && t.stream.held.is_empty() {
                        return;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(4.);
                        let count = t.selection_count();
                        if t.reverse.is_none() {
                            if primary(
                                ui,
                                if count == 0 {
                                    "Download page"
                                } else {
                                    "Download selected"
                                },
                            )
                            .clicked()
                            {
                                queue = t.download_items();
                            }
                            ui.menu_button("Actions", |ui| {
                                if ui.button("Select page").clicked() {
                                    t.selected.extend(t.current_range());
                                    ui.close();
                                }
                                if !t.gallery_tab {
                                    ui.separator();
                                    ui.weak("From current page");
                                    ui.add(
                                        DragValue::new(&mut self.batch_pages)
                                            .range(1..=2500)
                                            .suffix(" pages"),
                                    );
                                    batch = ui
                                        .add_enabled(!self.batching, Button::new("Queue pages"))
                                        .clicked();
                                    if batch {
                                        ui.close();
                                    }
                                }
                            });
                        }
                        if count > 0 {
                            self.library.bulk(ui, &self.db, t, &mut self.status);
                        }
                        if t.selection_count() > 0
                            && t.reverse.is_none()
                            && ui
                                .button(format!("{count} selected  ×"))
                                .on_hover_text("Clear selection")
                                .clicked()
                        {
                            t.clear_selection();
                        }
                        if !t.posts.is_empty()
                            && ui.available_width() > 76.
                            && ui.button("Preview").on_hover_text("Space").clicked()
                        {
                            t.preview =
                                Some(t.selected.iter().copied().min().unwrap_or_else(|| {
                                    t.current_range().start.min(t.posts.len() - 1)
                                }));
                        }
                    });
                });
            }
            if self.s.infinite_scroll
                && t.stream.paused_at_end
                && !t.stream.boards.is_empty()
                && ui.button("Load more results").clicked()
            {
                t.stream.paused_at_end = false;
                t.stream.empty_runs = 0;
                t.stream.passive_loads = 0;
            }
            if t.posts.is_empty() && t.pending == 0 && !t.stream.paused_at_end {
                if let Some(results) = &t.reverse {
                    if results.error.is_none() {
                        ui.label(
                            "No visible matches. Try a different service or check your filters.",
                        );
                    }
                } else if t.filter.rating == "explicit"
                    && self
                        .s
                        .boards
                        .iter()
                        .filter(|b| b.enabled)
                        .all(|b| !catalog::supports_rating(b, &t.filter.rating))
                {
                    ui.label("The selected sources are safe-only or unrated. Change your rating or source selection.");
                } else if !t.filter.rating.is_empty()
                    && self.s.infinite_scroll
                    && !t.stream.boards.is_empty()
                {
                    ui.weak("Looking for matching posts on the next page…");
                } else {
                    ui.label("No matching posts. Check your tags, filters and source settings.");
                }
            }
            let gap = 5.;
            let cols = ((ui.available_width() - 16.) / (self.s.tile + gap))
                .floor()
                .max(1.) as usize;
            let width = ((ui.available_width() - 16.) / cols as f32 - gap).min(320.);
            let height = width * 0.94;
            let stride = height + ui.spacing().item_spacing.y;
            let mut grid = ScrollArea::vertical()
                .max_height((footer.top() - ui.cursor().top() - 4.).max(1.))
                .id_salt(t.generation);
            if let Some(offset) = t.grid_offset(cols, stride) {
                grid = grid.vertical_scroll_offset(offset)
            }
            let pad = t.stream.padding;
            let len = pad + t.posts.len();
            let output = grid.show_rows(ui, height, len.div_ceil(cols), |ui, rows| {
                for row in rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for slot in row * cols..((row + 1) * cols).min(len) {
                            let Some(i) = slot.checked_sub(pad) else {
                                ui.allocate_space(vec2(width, height));
                                continue;
                            };
                            let p = &t.posts[i];
                            let (rect, r) =
                                ui.allocate_exact_size(vec2(width, height), Sense::click());
                            let selected = t.selected.contains(&i);
                            let mut image = rect;
                            if !self.s.fill_tiles {
                                image.max.y -= 26.;
                            }
                            ui.painter()
                                .rect_filled(image, 0., ui.visuals().extreme_bg_color);
                            if p.thumb.is_empty() && !p.match_info.is_empty() && p.url.is_empty() {
                                ui.painter().with_clip_rect(image).text(
                                    image.center(),
                                    Align2::CENTER_CENTER,
                                    p.quality.chars().take(48).collect::<String>(),
                                    FontId::proportional(14.),
                                    ui.visuals().text_color(),
                                );
                            } else {
                                self.media.draw(ui, p, image, false, self.s.fill_tiles);
                            }
                            if p.duplicate_sources.len() > 1 {
                                let badge = Rect::from_min_size(
                                    image.left_bottom()
                                        + vec2(6., if self.s.fill_tiles { -51. } else { -27. }),
                                    vec2(79., 21.),
                                );
                                ui.painter().rect_filled(badge, 3., shell(ui));
                                ui.painter().text(
                                    badge.center(),
                                    Align2::CENTER_CENTER,
                                    format!("{} sources", p.duplicate_sources.len()),
                                    FontId::proportional(12.),
                                    accent(ui),
                                );
                            }
                            if selected || r.hovered() {
                                ui.painter().rect_stroke(
                                    image,
                                    0.,
                                    Stroke::new(if selected { 2_f32 } else { 1_f32 }, accent(ui)),
                                    StrokeKind::Inside,
                                );
                                let tick =
                                    Rect::from_min_size(image.min + vec2(7., 7.), vec2(19., 19.));
                                ui.painter().rect_filled(
                                    tick,
                                    2.,
                                    if selected { accent(ui) } else { shell(ui) },
                                );
                                ui.painter().rect_stroke(
                                    tick,
                                    2.,
                                    Stroke::new(1_f32, accent(ui)),
                                    StrokeKind::Inside,
                                );
                                if selected {
                                    ui.painter().add(Shape::line(
                                        vec![
                                            tick.min + vec2(4., 10.),
                                            tick.min + vec2(8., 14.),
                                            tick.min + vec2(15., 5.),
                                        ],
                                        Stroke::new(2_f32, shell(ui)),
                                    ));
                                }
                            }
                            if self.s.fill_tiles {
                                let mut strip = rect;
                                strip.min.y = strip.max.y - 25.;
                                ui.painter()
                                    .rect_filled(strip, 0., Color32::from_black_alpha(175));
                            }
                            self.icons.paint(
                                ui,
                                &p.site,
                                Rect::from_min_size(
                                    rect.left_bottom() + vec2(5., -20.),
                                    vec2(14., 14.),
                                ),
                            );
                            let meta = if !p.match_info.is_empty() {
                                p.match_info.clone()
                            } else if p.gallery {
                                "Gallery".into()
                            } else if p.url.is_empty() {
                                "Source page".into()
                            } else if !p.width.is_empty() && !p.height.is_empty() {
                                format!("{} × {}", p.width, p.height)
                            } else {
                                format!("#{}", p.id.chars().take(10).collect::<String>())
                            };
                            let right = ui.painter().with_clip_rect(rect).text(
                                rect.right_bottom() - vec2(5., 13.),
                                Align2::RIGHT_CENTER,
                                meta,
                                FontId::proportional(12.),
                                ui.visuals().weak_text_color(),
                            );
                            let mut label = rect;
                            label.max.x = right.left() - 4.;
                            ui.painter().with_clip_rect(label).text(
                                rect.left_bottom() + vec2(23., -13.),
                                Align2::LEFT_CENTER,
                                &p.site,
                                FontId::proportional(12.),
                                ui.visuals().text_color(),
                            );
                            #[cfg(test)]
                            if i == 0 {
                                ui.ctx()
                                    .data_mut(|d| d.insert_temp(Id::new("first tile"), image));
                            }
                            if self.library.hover(ui, &self.db, p, &r, image) {
                                continue;
                            }
                            if (r.hovered() || ui.rect_contains_pointer(image))
                                && (!p.thumb.is_empty()
                                    || !p.url.is_empty()
                                    || !p.sample.is_empty())
                            {
                                let button = Rect::from_min_size(
                                    image.right_top() + vec2(-80., 40.),
                                    vec2(74., 25.),
                                );
                                let find = ui
                                    .interact(button, r.id.with("reverse"), Sense::click())
                                    .on_hover_text("Search by image");
                                ui.painter().rect_filled(
                                    button,
                                    3.,
                                    if find.hovered() {
                                        accent(ui)
                                    } else {
                                        shell(ui)
                                    },
                                );
                                ui.painter().text(
                                    button.center(),
                                    Align2::CENTER_CENTER,
                                    "Find similar",
                                    FontId::proportional(12.),
                                    if find.hovered() {
                                        shell(ui)
                                    } else {
                                        accent(ui)
                                    },
                                );
                                if find.clicked() {
                                    reverse_input = Some(reverse::Input::Item(Box::new(p.clone())));
                                    continue;
                                }
                            }
                            if r.middle_clicked()
                                || ((p.gallery || p.url.is_empty()) && r.clicked())
                                || r.secondary_clicked()
                                || r.clicked() && ui.input(|i| i.modifiers.command)
                            {
                                t.preview = Some(i)
                            } else if r.clicked() && !t.selected.remove(&i) {
                                t.selected.insert(i);
                            }
                            let hint = if t.reverse.is_some() {
                                p.quality.as_str()
                            } else {
                                "Click to select • Right-click to preview"
                            };
                            if self.s.hover_zoom
                                && t.preview.is_none()
                                && !ui.input(|i| {
                                    i.pointer.any_down() || i.smooth_scroll_delta != Vec2::ZERO
                                })
                            {
                                r.on_hover_ui(|ui| {
                                    self.media.hover(ui, p);
                                    if p.duplicate_sources.len() > 1 {
                                        ui.label(p.duplicate_sources.join(" · "));
                                    }
                                    ui.label(hint);
                                });
                            } else {
                                r.on_hover_text(hint);
                            }
                        }
                    });
                }
            });
            if output.state.offset.y > t.stream.offset + 0.5 {
                t.stream.passive_loads = 0;
            }
            let can_scroll =
                self.s.infinite_scroll && t.query.trim() == t.term && self.s.size == t.stream.limit;
            if t.stream.paused_at_end
                && can_scroll
                && ui.rect_contains_pointer(output.inner_rect)
                && ui.input(|i| {
                    i.events
                        .iter()
                        .any(|e| matches!(e,egui::Event::MouseWheel{delta,..} if delta.y<0.))
                })
            {
                t.stream.paused_at_end = false;
                t.stream.passive_loads = 0;
                t.stream.empty_runs = 0;
            }
            more = t.near_end(
                output.state.offset.y,
                output.inner_rect.height(),
                output.content_size.y,
                cols,
                stride,
            ) && can_scroll
                && !scanning;
        }
        if let Some(mut i) = t.preview {
            let menu_open = Popup::is_any_open(ui.ctx());
            if !menu_open && ui.input(|input| input.key_pressed(Key::ArrowRight)) {
                i = (i + 1) % t.posts.len()
            }
            if !menu_open && ui.input(|input| input.key_pressed(Key::ArrowLeft)) {
                i = (i + t.posts.len() - 1) % t.posts.len()
            }
            t.preview = Some(i);
            let p = &t.posts[i];
            let mut match_color = None;
            let mut show = true;
            Window::new(format!("{}  #{}", p.site, p.id))
                .id(Id::new("preview"))
                .open(&mut show)
                .default_width(560.)
                .show(ui.ctx(), |ui| {
                    let (rect, _) = ui.allocate_exact_size(
                        vec2(
                            ui.available_width(),
                            ui.ctx().content_rect().height() * 0.46,
                        ),
                        Sense::hover(),
                    );
                    self.media.draw(ui, p, rect, true,false);
ui.horizontal_wrapped(|ui|{
 if primary(ui,"Open viewer").clicked(){self.viewer.open(&t.posts,i);t.preview=None;}
 self.library.controls(ui,&self.db,p);
 self.dirty|=discovery::like(ui,&mut self.s,p);
 if let Some(colors)=self.media.colors(p,true){match_color=viewer::swatches(ui,colors);}
});
                    workspace::details(ui,p,&self.icons);
ui.horizontal_wrapped(|ui|{
                        if (!p.thumb.is_empty()||!p.url.is_empty()||!p.sample.is_empty()) && ui.button("Search by image").clicked(){reverse_input=Some(reverse::Input::Item(Box::new(p.clone())));}
                        if !p.match_info.is_empty(){ui.strong(&p.match_info);}
                        let star=self.s.favorites.contains(&p.query);
                        if !p.query.is_empty()&&ui.button(if star{"Unfavorite search"}else{"Favorite search"}).clicked(){
                            if star{self.s.favorites.retain(|x|x!=&p.query)}else{self.s.favorites.push(p.query.clone())}self.dirty=true;
                        }
                        if !p.tags.is_empty(){ui.weak("Right-click a tag to favorite or block it");}
                    });
                    ui.horizontal_wrapped(|ui| {
                        if !p.width.is_empty() && !p.height.is_empty(){ui.label(format!("{} × {}  {}",p.width,p.height,p.ext));}
                        if !p.rating.is_empty(){ui.label(format!("Rating {}",p.rating));}
                        ui.label(&p.quality);
                        if t.reverse.is_some() && p.quality=="IQDB preview" && p.id.bytes().all(|c|c.is_ascii_digit())
                            && let Some(board)=self.s.boards.iter().find(|b|b.name==p.site && matches!(b.kind.as_str(),"dan"|"moe"|"dapi"|"Moebooru"|"Sankaku"))
                            && ui.button("Load board post").clicked(){lookup=Some((board.clone(),p.id.clone()));}
                        if !p.link.is_empty() && ui.button(if ui.ctx().content_rect().width()<900.{"↗"}else{"↗  Source"}).on_hover_text("Open source").clicked()
                            && let Err(e) = open::that(&p.link)
                        {
                            self.status = e.to_string()
                        }
                        if !p.tags.is_empty() && ui.button("Copy tags").clicked() {
                            ui.ctx().copy_text(p.tags.clone())
                        }
                        if ui.button("Previous").clicked() {
                            t.preview = Some((i + t.posts.len() - 1) % t.posts.len())
                        }
                        if ui.button("Next").clicked() {
                            t.preview = Some((i + 1) % t.posts.len())
                        }
                        if p.gallery && ui.button("Open gallery").clicked() {
                            gallery = Some(p.clone());
                        }
                        if p.downloadable()
                            && primary(
                                ui,
                                if p.url.is_empty() {
                                    "Fetch original"
                                } else {
                                    "Download"
                                },
                            )
                            .clicked()
                        {
                            queue.push(p.clone())
                        }
                    });
                    ScrollArea::vertical().max_height(115.).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for tag in p.tags.split_whitespace() {
                                let (kind,color)=workspace::category(p,tag,ui.visuals().dark_mode);
let tag_button=ui.small_button(RichText::new(tag).color(color)).on_hover_text(format!("{kind} · Click to search. Shift-click to combine. Right-click for more options."));
                                tag_button.context_menu(|ui|{
                                    if ui.button("Add to search").clicked(){chips::combine(&mut t.query,tag,false);page=Some(1);ui.close();}
if ui.button("Exclude from search").clicked(){chips::combine(&mut t.query,tag,true);page=Some(1);ui.close();}
let idx=self.s.favorites.iter().position(|v|v==tag);
                                    if ui.button(if idx.is_some(){"Remove favorite"}else{"Favorite tag"}).clicked(){
                                    if let Some(i)=idx{self.s.favorites.remove(i);}else{self.s.favorites.push(tag.into());}self.dirty=true;ui.close();}
                                    if ui.button("Block tag").clicked(){self.s.block.push(' ');self.s.block.push_str(tag);self.dirty=true;ui.close();}
                                });
                                if tag_button.clicked(){
                                    if ui.input(|input|input.modifiers.shift){chips::combine(&mut t.query,tag,false);}else{t.query = tag.into();}
                                    page = Some(1)
                                }
                            }
                        });
                    });
                });
            if let Some(rgb) = match_color {
                t.filter.color = Some(rgb);
                t.filter.tolerance = 48;
                t.preview = None;
                t.refresh(&self.s, &self.db);
                self.filters_open = true;
            }
            if !show
                || !menu_open && ui.input(|i| i.key_pressed(Key::Escape))
                || (!ui.ctx().egui_wants_keyboard_input()
                    && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space)))
            {
                t.preview = None
            }
        }
        if let Some(input) = reverse_input {
            self.tabs[self.tab].preview = None;
            self.reverse.input = Some(input);
        }
        if let Some((board, id)) = lookup {
            self.tabs[self.tab].preview = None;
            self.generation += 1;
            let generation = self.generation;
            let query = format!("id:{id}");
            self.tabs.push(Tab {
                term: format!("{} #{id}", board.name),
                generation,
                query: query.clone(),
                page: 1,
                pending: 1,
                gallery_tab: true,
                ..Default::default()
            });
            self.tab = self.tabs.len() - 1;
            self.waiting.push_back(PendingSearch {
                generation,
                board,
                query,
                page: 1,
                limit: 1,
            });
            self.dispatch(ui.ctx());
        }
        if let Some(parent) = gallery {
            self.tabs[self.tab].preview = None;
            self.gallery(ui.ctx(), parent)
        }
        if batch {
            self.batch(ui.ctx())
        }
        if let Some(n) = page {
            self.search(ui.ctx(), n)
        } else if more && self.view == 0 {
            self.load_more(ui.ctx())
        }
        if !queue.is_empty() {
            self.queue(ui.ctx(), queue)
        }
    }

    fn gallery(&mut self, ctx: &Context, p: Post) {
        let Some(board) = self.s.boards.iter().find(|b| b.name == p.site).cloned() else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        self.inflight += 1;
        self.tabs.push(Tab {
            gallery_tab: true,
            term: format!("{} #{}", p.site, p.id),
            generation,
            query: p.query.clone(),
            pending: 1,
            page: 1,
            ..Default::default()
        });
        self.tab = self.tabs.len() - 1;
        let ctx = ctx.clone();
        let c = self.c.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let start = std::time::Instant::now();
            let r = adapters::lookup(&c, &board, &p.query, 1, 100, Some(&p));
            let _ = tx.send(Event::Search(
                generation,
                board.name,
                r,
                start.elapsed(),
                Continuation::default(),
            ));
            ctx.request_repaint();
        });
    }
    fn downloads(&mut self, ui: &mut Ui) -> Result<()> {
        ui.heading("Downloads");
        if !self.batch_status.is_empty() {
            ui.label(&self.batch_status);
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if self.s.paused {
                    "Resume"
                } else {
                    "Pause queue"
                })
                .clicked()
            {
                self.s.paused = !self.s.paused;
                self.dirty = true;
                self.schedule(ui.ctx())
            }
            if ui.button("Cancel unfinished").clicked() {
                self.cancel.store(true, Ordering::Relaxed);
                self.cancel = Arc::new(false.into());
                self.db.execute(
                    "UPDATE jobs SET state='Cancelled' WHERE state='Waiting'",
                    [],
                )?;
            }
            if ui.button("Retry failed").clicked() {
                self.db
                    .execute("UPDATE jobs SET state='Waiting' WHERE state='Failed'", [])?;
                self.schedule(ui.ctx())
            }
            if ui.button("Restore cancelled").clicked() {
                self.db.execute(
                    "UPDATE jobs SET state='Waiting' WHERE state='Cancelled'",
                    [],
                )?;
                self.schedule(ui.ctx())
            }
            if ui.button("Open folder").clicked() {
                std::fs::create_dir_all(&self.s.folder)?;
                open::that(&self.s.folder)?
            }
            Ok::<_, anyhow::Error>(())
        })
        .inner?;
        let states = ["All", "Waiting", "Active", "Saved", "Failed", "Cancelled"];
        ui.horizontal_wrapped(|ui| {
            for (i, s) in states.iter().enumerate() {
                if ui.selectable_value(&mut self.filter, i, *s).changed() {
                    self.offset = 0
                }
            }
        });
        let mut stmt=self.db.prepare("SELECT id,state,detail,json_extract(post,'$.site'),json_extract(post,'$.id') FROM jobs WHERE ?1='All' OR state=?1 ORDER BY id DESC LIMIT 51 OFFSET ?2")?;
        let mut rows = stmt.query(rusqlite::params![states[self.filter], self.offset])?;
        let mut shown = 0;
        ScrollArea::vertical()
            .show(ui, |ui| -> Result<()> {
                while let Some(row) = rows.next()? {
                    shown += 1;
                    if shown > 50 {
                        break;
                    }
                    let id: i64 = row.get(0)?;
                    let state: String = row.get(1)?;
                    let detail: String = row.get(2)?;
                    let site: String = row.get(3)?;
                    let post: String = row.get(4)?;
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.strong(format!("{site}  #{post}"));
                        ui.label(&state);
                        if let Some((bytes, total)) = self.progress.get(&id) {
                            let label = format!("{:.1} MiB", *bytes as f32 / 1048576.);
                            if let Some(n) = total {
                                ui.add(
                                    ProgressBar::new(*bytes as f32 / (*n).max(1) as f32)
                                        .desired_width(160.)
                                        .text(label),
                                );
                            } else {
                                ui.label(label);
                            }
                        }
                        if state == "Waiting" && ui.small_button("Cancel").clicked() {
                            self.db
                                .execute("UPDATE jobs SET state='Cancelled' WHERE id=?", [id])?;
                        }
                        if state == "Saved"
                            && ui.small_button("Show folder").clicked()
                            && let Some(parent) = std::path::Path::new(&detail).parent()
                        {
                            open::that(parent)?
                        }
                        Ok::<_, anyhow::Error>(())
                    })
                    .inner?;
                    if !detail.is_empty() {
                        ui.weak(detail);
                    }
                }
                ui.horizontal(|ui| {
                    if self.offset > 0 && ui.button("Previous").clicked() {
                        self.offset -= 50
                    }
                    if shown > 50 && ui.button("Next").clicked() {
                        self.offset += 50
                    }
                });
                Ok(())
            })
            .inner
    }
    fn settings(&mut self, ui: &mut Ui) {
        ui.heading("Settings");
        ui.horizontal_wrapped(|ui| {
            ui.strong("Appearance");
            self.theme_choices(ui);
        });
        ui.separator();
        ui.horizontal(|ui|{
            ui.label("Download folder");
            if ui.button("Choose folder").clicked()&&let Some(path)=rfd::FileDialog::new().set_directory(&self.s.folder).pick_folder(){
                self.s.folder=path.display().to_string();self.dirty=true;
            }
            if ui.button("Import Grabber profile").on_hover_text("Merge saved searches and simple blocked tags. Replace supported settings. The original profile stays unchanged.").clicked()&&let Some(path)=rfd::FileDialog::new().set_title("Select the folder containing settings.ini").pick_folder(){
                match import_profile(&self.s,&path){Ok((next,msg))=>{self.s=next;self.dirty=true;self.status=msg},Err(e)=>self.status=e.to_string()}
            }
        });
        self.dirty |= ui
            .add(TextEdit::singleline(&mut self.s.folder).desired_width(f32::INFINITY))
            .changed();
        ui.label("Filename template");
        self.dirty |= ui
            .add(TextEdit::singleline(&mut self.s.pattern).desired_width(f32::INFINITY))
            .changed();
        ui.weak("%site%   %id%   %md5%   %ext%   %artist%   %copyright%   %character%   %tags%   %rating%   %width%   %height%   %score%");
        let example = Post {
            site: "Safebooru".into(),
            id: "123456".into(),
            artist: "artist".into(),
            tags: "sky clouds".into(),
            md5: "00000000000000000000000000000000".into(),
            ext: "png".into(),
            ..Default::default()
        };
        match filename(&example, &self.s.pattern) {
            Ok(file) => {
                ui.label(format!("Example   {}", file.display()));
            }
            Err(e) => {
                ui.colored_label(Color32::LIGHT_RED, e.to_string());
            }
        }
        self.dirty |= ui
            .checkbox(
                &mut self.s.skip,
                "Skip files already saved to this folder and template",
            )
            .changed();
        self.dirty |= ui
            .add(Slider::new(&mut self.s.workers, 1..=8).text("Parallel downloads"))
            .changed();
        ui.separator();
        ui.heading("Browse");
        self.dirty |= ui
            .add(Slider::new(&mut self.s.size, 1..=100).text("Results per source"))
            .changed();
        self.dirty |= ui
            .add(Slider::new(&mut self.s.tile, 120.0..=300.).text("Tile width"))
            .changed();
        self.dirty |= ui
            .checkbox(
                &mut self.s.fill_tiles,
                "Fill thumbnails (crop edges in the grid only)",
            )
            .changed();
        self.dirty |= ui
            .checkbox(
                &mut self.s.restore_tabs,
                "Restore browse tabs and scroll positions on startup",
            )
            .changed();
        self.dirty |= ui
            .checkbox(&mut self.s.hover_zoom, "Zoom thumbnails on hover")
            .changed();
        self.dirty |= ui
            .checkbox(&mut self.s.infinite_scroll, "Infinite scrolling")
            .changed();
        ui.label("Hide posts with any of these tags");
        self.dirty |= ui.text_edit_singleline(&mut self.s.block).changed();
        ui.label("Require all of these tags");
        self.dirty |= ui.text_edit_singleline(&mut self.s.require).changed();
        ui.label("Blacklist rules • one combination per line");
        self.dirty |= ui
            .add(
                TextEdit::multiline(&mut self.s.blacklist)
                    .desired_width(f32::INFINITY)
                    .desired_rows(3)
                    .hint_text("rain night\n-rating:safe"),
            )
            .changed();
        ui.separator();
        if ui.button("Manage sources").clicked() {
            self.view = 2;
        }
        ui.weak("Settings save automatically. Search again to apply filters.");
    }
}
impl App {
    fn image_open(&self) -> bool {
        self.viewer.active || (self.view == 0 && self.tabs[self.tab].preview.is_some())
    }
    fn dismiss_image(&mut self, ctx: &Context) {
        if self.viewer.active {
            self.viewer.close(ctx);
        } else if self.view == 0 {
            self.tabs[self.tab].preview = None;
        }
    }
    fn update(&mut self, root: &mut Ui) {
        let ctx = &root.ctx().clone();
        self.poll(ctx);
        self.maintain_workspace(ctx);
        if self.viewer.active {
            #[cfg(windows)]
            for tab in &mut self.tabs {
                if let Some(w) = &mut tab.web {
                    w.present(false);
                }
            }
            let mut download = None;
            CentralPanel::default().show_inside(root, |ui| {
                self.viewer.show(ui, &mut self.media, &self.c, |ui, p| {
                    self.library.controls(ui, &self.db, p);
                    self.dirty |= discovery::like(ui, &mut self.s, p);
                    if p.downloadable() && viewer::download_button(ui).clicked() {
                        download = Some(p.clone());
                    }
                    if !p.link.is_empty()
                        && ui
                            .button(if ui.ctx().content_rect().width() < 900. {
                                "↗"
                            } else {
                                "↗  Source"
                            })
                            .on_hover_text("Open source")
                            .clicked()
                        && let Err(e) = open::that(&p.link)
                    {
                        self.status = e.to_string();
                    }
                })
            });
            if let Some(p) = download {
                self.queue(ctx, vec![p]);
            }
            return;
        }
        if self.tabs[self.tab].preview.is_none() {
            self.media.release_pixels();
        }
        let frame = Frame::new()
            .inner_margin(Margin::symmetric(10, 6))
            .fill(shell(root));
        Panel::top("menus")
            .frame(frame)
            .show_inside(root, |ui| self.menu(ui));
        Panel::bottom("status")
            .frame(frame)
            .show_inside(root, |ui| {
                ui.horizontal(|ui| {
                    let count = self.s.boards.iter().filter(|b| b.enabled).count();
                    ui.weak(if count == 1 {
                        "1 source enabled".to_owned()
                    } else {
                        format!("{count} sources enabled")
                    });
                    ui.separator();
                    ui.strong(if self.s.paused {
                        "Paused".into()
                    } else {
                        format!("{} active", self.active)
                    });
                    ui.separator();
                    let page_status;
                    let status = if self.view == 0 && self.status.starts_with("Page ") {
                        page_status = format!("Page {}", self.tabs[self.tab].page);
                        &page_status
                    } else {
                        &self.status
                    };
                    ui.add(Label::new(status).truncate())
                        .on_hover_text(&self.status);
                });
            });
        Panel::left("nav")
            .resizable(false)
            .frame(frame)
            .exact_size(if self.s.compact_nav { 60. } else { 208. })
            .show_inside(root, |ui| self.sidebar(ui));
        CentralPanel::default().show_inside(root, |ui| match self.view {
            0 => self.browse(ui),
            1 => {
                if let Err(e) = self.downloads(ui) {
                    self.status = e.to_string()
                }
            }
            2 => self.sources(ui),
            4 => self.favorites_panel(ui),
            6 => self.for_you(ui),
            5 => self.log_panel(ui),
            _ => {
                ScrollArea::vertical().show(ui, |ui| self.settings(ui));
            }
        });
        self.confirm_delete(ctx);
        self.account_window(ctx);
        self.reverse_dialog(ctx);
        #[cfg(windows)]
        {
            let covered = self.view != 0
                || self.editing.is_some()
                || self.reverse.input.is_some()
                || Popup::is_any_open(ctx);
            for (i, t) in self.tabs.iter_mut().enumerate() {
                if let Some(web) = &mut t.web {
                    web.present(!covered && i == self.tab);
                }
            }
        }
        if self.dirty {
            self.s
                .groups
                .retain(|q, g| !g.trim().is_empty() && self.s.favorites.contains(q));
            self.s.watches.retain(|q| self.s.favorites.contains(q));
            self.desk.news.retain(|q, _| self.s.watches.contains(q));
            self.desk.failures.retain(|q| self.s.watches.contains(q));
            workspace::prune(&self.db, &self.s);
            self.dirty = false;
            for tab in &mut self.tabs {
                if tab
                    .favorite
                    .as_ref()
                    .is_some_and(|q| !self.s.favorites.contains(q))
                {
                    tab.favorite = None;
                    tab.unseen = false;
                    tab.refresh(&self.s, &self.db);
                } else if self.view == 3
                    || tab.filter.text.contains("grabber:favorited")
                    || tab.filter.text.contains("framebird:favorited")
                {
                    tab.refresh(&self.s, &self.db);
                }
            }
            if let Err(e) = save(&self.db, &self.s) {
                self.status = e.to_string()
            }
            self.schedule(ctx)
        }
    }
}
#[cfg(not(target_os = "linux"))]
struct WindowState(Result<App>);
#[cfg(not(target_os = "linux"))]
impl egui_software_backend::App for WindowState {
    fn ui(&mut self, ui: &mut Ui, _: &mut egui_software_backend::SoftwareBackend) {
        match &mut self.0 {
            Ok(a) => {
                #[cfg(windows)]
                if image_close::take_request() {
                    a.dismiss_image(ui.ctx());
                }
                a.update(ui);
                #[cfg(windows)]
                image_close::watch(ui.ctx(), a.image_open());
            }
            Err(e) => {
                CentralPanel::default().show_inside(ui, |ui| {
                    ui.heading("Framebird could not start");
                    ui.label(format!("{e:#}"));
                });
            }
        }
    }
}
fn main() -> Result<(), String> {
    if std::env::args().nth(1).as_deref() == Some("--reference-window") {
        return viewer::detached();
    }
    #[cfg(windows)]
    let _sta = yandex::Apartment::init();
    let icon = image::load_from_memory(include_bytes!("../assets/framebird.png"))
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let settings = egui_software_backend::SoftwareBackendAppConfiguration::new()
        .inner_size(Some(vec2(1240., 760.)))
        .min_inner_size(Some(vec2(760., 520.)))
        .icon(Some(Arc::new(IconData {
            width: icon.width(),
            height: icon.height(),
            rgba: icon.into_raw(),
        })))
        .title(Some("Framebird".into()));
    #[cfg(target_os = "linux")]
    {
        linux::run(settings.viewport_builder)
    }
    #[cfg(not(target_os = "linux"))]
    egui_software_backend::run_app_with_software_backend(settings, |ctx| {
        WindowState(App::new(&ctx))
    })
    .map_err(|e| e.to_string())
}

fn matches_board(b: &Board, q: &str) -> bool {
    q.is_empty()
        || format!("{} {} {}", b.name, b.base, b.kind)
            .to_lowercase()
            .contains(&q.to_lowercase())
}
fn describe(r: &Result<Vec<Post>>) -> String {
    match r {
        Ok(v) if v.is_empty() => "No results. Try another query.".into(),
        Ok(v) => format!(
            "{} results / {} files",
            v.len(),
            v.iter().filter(|p| !p.url.is_empty()).count()
        ),
        Err(e) => e.to_string(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui::Event as Input;
    fn frame(ctx: &Context, a: &mut App, events: Vec<Input>) {
        let _ = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 760.))),
                events,
                ..Default::default()
            },
            |ui| a.update(ui),
        );
    }
    fn click(ctx: &Context, a: &mut App, pos: Pos2) {
        frame(ctx, a, vec![Input::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                ctx,
                a,
                vec![Input::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::default(),
                }],
            )
        }
    }
    #[test]
    fn pick_opens_in_place() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, temp.path()).unwrap();
        a.view = 6;
        a.s.interests.push("sky".into());
        for id in ["1", "2"] {
            a.tabs[0].posts.push(Post {
                id: id.into(),
                site: "Fixture".into(),
                tags: "sky".into(),
                rating: "g".into(),
                ..Default::default()
            });
        }
        for _ in 0..3 {
            frame(&ctx, &mut a, vec![]);
        }
        let pos = ctx
            .data(|d| d.get_temp::<Pos2>(Id::new(("pick", 0usize, 1usize))))
            .unwrap();
        click(&ctx, &mut a, pos);
        frame(&ctx, &mut a, vec![]);
        assert!(
            a.viewer.active,
            "view {}, tabs {}, preview {:?}",
            a.view,
            a.tabs.len(),
            a.tabs[a.tab].preview
        );
        let star = ctx
            .data(|d| d.get_temp::<Pos2>(Id::new("favorite-button")))
            .unwrap();
        click(&ctx, &mut a, star);
        assert_eq!(
            a.db.query_row("SELECT k FROM image_favorites", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "Fixture:2"
        );
        assert!(a.s.likes.is_empty());
        frame(&ctx, &mut a, vec![]);
        let folder = ctx
            .data(|d| d.get_temp::<Pos2>(Id::new("folder-button")))
            .unwrap();
        click(&ctx, &mut a, folder);
        for _ in 0..3 {
            frame(&ctx, &mut a, vec![]);
        }
        let input = ctx
            .data(|d| d.get_temp::<Pos2>(Id::new("folder-input")))
            .unwrap();
        click(&ctx, &mut a, input);
        assert!(Popup::is_any_open(&ctx));
        frame(&ctx, &mut a, vec![Input::Text("Skes".into())]);
        assert_eq!(a.library.draft, "Skes");
        frame(&ctx, &mut a, vec![key(Key::ArrowLeft)]);
        frame(&ctx, &mut a, vec![key(Key::ArrowLeft)]);
        frame(&ctx, &mut a, vec![Input::Text("i".into())]);
        assert_eq!(a.library.draft, "Skies");
        frame(&ctx, &mut a, vec![key(Key::Enter)]);
        assert_eq!(
            a.db.query_row(
                "SELECT k FROM image_members WHERE folder='Skies'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "Fixture:2"
        );
        if Popup::is_any_open(&ctx) {
            frame(&ctx, &mut a, vec![key(Key::Escape)]);
            frame(&ctx, &mut a, vec![]);
        }
        frame(&ctx, &mut a, vec![key(Key::Escape)]);
        assert!(!a.viewer.active);
        assert_eq!((a.view, a.tabs.len()), (6, 1));
        a.view = 4;
        a.tabs[0].filter.rating = "safe".into();
        frame(&ctx, &mut a, vec![]);
        assert!(
            ctx.data(|d| d.get_temp::<Pos2>(Id::new(("bookmark", 0usize, 0usize))))
                .is_none()
        );
        a.tabs[0].filter.rating = "general".into();
        for _ in 0..3 {
            frame(&ctx, &mut a, vec![]);
        }
        let rect = ctx
            .data(|d| d.get_temp::<Pos2>(Id::new(("bookmark", 0usize, 0usize))))
            .unwrap();
        click(&ctx, &mut a, rect);
        assert!(a.viewer.active);
        frame(&ctx, &mut a, vec![]);
        let star = ctx
            .data(|d| d.get_temp::<Pos2>(Id::new("favorite-button")))
            .unwrap();
        click(&ctx, &mut a, star);
        assert_eq!(
            a.db.query_row("SELECT COUNT(*) FROM image_favorites", [], |r| r
                .get::<_, usize>(0))
                .unwrap(),
            0
        );
        frame(&ctx, &mut a, vec![key(Key::Escape)]);
        assert_eq!(a.view, 4);
    }
    #[test]
    fn submitted_bubbles_toggle_remove_and_accept_more_tags() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, temp.path()).unwrap();
        a.tabs[0].query = "sky mountain".into();
        a.tabs[0].term = a.tabs[0].query.clone();
        for _ in 0..3 {
            frame(&ctx, &mut a, vec![]);
        }
        click(&ctx, &mut a, pos2(239., 94.));
        assert_eq!(a.tabs[0].query.trim(), "-sky mountain");
        frame(&ctx, &mut a, vec![]);
        click(&ctx, &mut a, pos2(277., 94.));
        assert_eq!(a.tabs[0].query.trim(), "mountain");
        frame(&ctx, &mut a, vec![Input::Text("sunset ".into())]);
        assert_eq!(a.tabs[0].query, "mountain sunset ");
        frame(&ctx, &mut a, vec![key(Key::Backspace)]);
        assert_eq!(a.tabs[0].query, "mountain sunset");
        assert_eq!(a.tabs[0].chip_end, "mountain ".len());
        assert_eq!(a.inflight, 0);
    }
    #[test]
    fn paste_event_enters_search_text() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = App::with_profile(&ctx, temp.path()).unwrap();
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, pos2(255., 94.));
        frame(&ctx, &mut app, vec![Input::Paste("landscape sky".into())]);
        assert_eq!(app.tabs[0].query, "landscape sky");
    }
    #[test]
    #[ignore = "requires a desktop clipboard"]
    fn paste_button_handles_native_clipboard() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = App::with_profile(&ctx, temp.path()).unwrap();
        let expected = arboard::Clipboard::new().unwrap().get_text();
        app.tabs[0].query = "unchanged".into();
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, pos2(870., 94.));
        match expected {
            Ok(value) => {
                assert!(app.tabs[0].query == value.split_whitespace().collect::<Vec<_>>().join(" "))
            }
            Err(_) => {
                assert_eq!(app.tabs[0].query, "unchanged");
                assert_eq!(app.status, "No text available on the clipboard");
            }
        }
        assert_eq!(app.inflight, 0);
        assert!(app.s.recent.is_empty());
    }

    #[test]
    fn favorite_history_is_scoped_and_log_is_bounded() {
        let temp = tempfile::tempdir().unwrap();
        let mut app = App::with_profile(&Context::default(), temp.path()).unwrap();
        let p = Post {
            id: "9".into(),
            site: "Site".into(),
            ..Default::default()
        };
        panels::mark_seen(&app.db, "sky", std::slice::from_ref(&p)).unwrap();
        assert!(panels::viewed(&app.db, Some("sky"), &p));
        assert!(!panels::viewed(&app.db, Some("sea"), &p));
        for _ in 0..511 {
            app.record("https://site.org/secret token=secret".into(), true);
        }
        assert_eq!(app.log.len(), 500);
        assert!(!app.log[0].0.contains("secret"));
    }

    fn key(k: Key) -> Input {
        Input::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }
    #[test]
    fn autocomplete_keys_and_mouse() {
        for method in ["tab", "arrows", "click", "escape"] {
            let temp = tempfile::tempdir().unwrap();
            let ctx = Context::default();
            let mut app = App::with_profile(&ctx, temp.path()).unwrap();
            frame(&ctx, &mut app, vec![]);
            click(&ctx, &mut app, pos2(255., 94.));
            frame(&ctx, &mut app, vec![Input::Text("sky -mecha".into())]);
            frame(&ctx, &mut app, vec![]);
            let rect = app.suggestions.bounds.expect("popup after typing");
            match method {
                "tab" => frame(&ctx, &mut app, vec![key(Key::Tab)]),
                "arrows" => {
                    for k in [Key::ArrowDown, Key::ArrowDown, Key::Enter] {
                        frame(&ctx, &mut app, vec![key(k)])
                    }
                }
                "click" => click(&ctx, &mut app, rect.left_top() + vec2(55., 48.)),
                _ => frame(&ctx, &mut app, vec![key(Key::Escape)]),
            }
            let expected = match method {
                "escape" => "sky -mecha",
                "arrows" => "sky -mecha_sword ",
                _ => "sky -mecha_suit ",
            };
            assert_eq!(app.tabs[0].query, expected, "{method} {rect:?}");
            assert!(app.suggestions.bounds.is_none(), "{method}");
            assert_eq!(app.inflight, 0);
            frame(&ctx, &mut app, vec![Input::Text("z".into())]);
            assert_eq!(app.tabs[0].query, format!("{expected}z"), "{method} focus");
        }
    }

    #[test]
    fn grid_actions_fit_and_preview() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = App::with_profile(&ctx, temp.path()).unwrap();
        app.tabs[0].generation = 1;
        app.tabs[0].page = 1;
        app.tabs[0].raw = (0..12)
            .map(|id| Post {
                site: "Demo".into(),
                id: id.to_string(),
                ..Default::default()
            })
            .collect();
        app.tabs[0].refresh(&app.s, &app.db);
        app.tabs[0].selected.insert(3);
        for (w, h) in [(760., 520.), (1050., 640.), (1240., 760.)] {
            for expanded in [false, true] {
                app.filters_open = expanded;
                let mut found = false;
                for _ in 0..2 {
                    let out = ctx.run_ui(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
                            ..Default::default()
                        },
                        |ui| app.update(ui),
                    );
                    for clipped in out.shapes {
                        if let epaint::Shape::Text(label) = clipped.shape
                            && label.galley.text() == "Download selected"
                        {
                            found = true;
                            let end = label.pos + label.galley.size();
                            assert!(
                                end.x <= w && end.y <= h - 26.,
                                "{w}x{h} expanded {expanded} {end:?}"
                            );
                        }
                    }
                }
                assert!(found, "missing download action in {w}x{h}");
            }
        }
        frame(&ctx, &mut app, vec![key(Key::Space)]);
        assert_eq!(app.tabs[0].preview, Some(3));
        frame(&ctx, &mut app, vec![key(Key::Escape)]);
        assert_eq!(app.tabs[0].preview, None);
        assert_eq!(
            ctx.global_style().visuals.panel_fill,
            Color32::from_rgb(23, 26, 28)
        );
        app.s.appearance = Appearance::Obsidian;
        app.theme(&ctx);
        assert_eq!(ctx.global_style().visuals.panel_fill, Color32::from_gray(9));
        app.s.appearance = Appearance::Light;
        app.theme(&ctx);
        frame(&ctx, &mut app, vec![]);
        assert!(!ctx.global_style().visuals.dark_mode);
    }
    #[test]
    fn appearance_migrates_and_persists() {
        for (json, theme) in [
            (r#"{"light":true}"#, Appearance::Light),
            (r#"{"light":false}"#, Appearance::Harbor),
            ("{}", Appearance::Harbor),
        ] {
            assert_eq!(
                serde_json::from_str::<Settings>(json).unwrap().appearance,
                theme
            );
        }
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = App::with_profile(&ctx, temp.path()).unwrap();
        app.view = 3;
        for (name, theme) in [
            ("Obsidian", Appearance::Obsidian),
            ("Light", Appearance::Light),
            ("Harbor", Appearance::Harbor),
        ] {
            let out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 760.))),
                    ..Default::default()
                },
                |ui| app.update(ui),
            );
            let pos = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    epaint::Shape::Text(t) if t.galley.text() == name => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap();
            click(&ctx, &mut app, pos);
            assert_eq!(config(&app.db).unwrap().appearance, theme);
            assert_eq!(
                ctx.global_style().visuals.dark_mode,
                theme != Appearance::Light
            );
        }
    }
    #[test]
    fn source_manager_keeps_row_actions_visible() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = App::with_profile(&ctx, temp.path()).unwrap();
        app.view = 2;
        for w in [760., 1120.] {
            let out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, 560.))),
                    ..Default::default()
                },
                |ui| app.update(ui),
            );
            let mut visible = 0;
            for shape in out.shapes {
                if let epaint::Shape::Text(t) = shape.shape
                    && t.galley.text() == "More"
                {
                    assert!(t.pos.x + t.galley.size().x <= w);
                    visible += 1;
                }
            }
            assert!(visible >= 3);
        }
    }
    #[test]
    fn remove_sources_and_restore_after_restart() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, temp.path()).unwrap();
        let original = a.s.boards[0].clone();
        let custom = Board::custom("https://example.org", "dan").unwrap();
        a.s.boards.push(custom.clone());
        a.inflight = SEARCH_SLOTS;
        a.search(&ctx, 1);
        for board in [&original, &custom] {
            a.remove_source(&board.base);
        }
        assert!(a.waiting.is_empty());
        assert_eq!(a.tabs[0].pending, 0);
        save(&a.db, &a.s).unwrap();
        drop(a);
        let mut a = App::with_profile(&ctx, temp.path()).unwrap();
        assert_eq!(a.s.removed_boards.len(), 2);
        for board in [&original, &custom] {
            assert!(!a.s.boards.iter().any(|x| x.base == board.base));
            a.restore_source(0, &ctx);
            assert!(
                a.s.boards
                    .iter()
                    .any(|x| x.base == board.base && !x.enabled)
            );
        }
    }
    #[test]
    fn drag_preserves_active_search_and_order() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, temp.path()).unwrap();
        a.tabs = (0..3)
            .map(|i| Tab {
                term: format!("search_{i}"),
                ..Default::default()
            })
            .collect();
        a.tab = 1;
        for _ in 0..3 {
            frame(&ctx, &mut a, vec![]);
        }
        let rect = |i: usize| {
            ctx.data(|d| d.get_temp::<Rect>(Id::new(("test tab", i))))
                .unwrap()
        };
        let start = rect(0).center();
        let end = rect(2).right_center() - vec2(3., 0.);
        let press = |pos, pressed| Input::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(
            &ctx,
            &mut a,
            vec![Input::PointerMoved(start), press(start, true)],
        );
        frame(&ctx, &mut a, vec![Input::PointerMoved(end)]);
        frame(&ctx, &mut a, vec![press(end, false)]);
        assert_eq!(a.tabs[2].term, "search_0");
        assert_eq!(a.tabs[a.tab].term, "search_1");
        a.reorder_tab(2, 0);
        assert_eq!(a.tab, 1);
    }
    #[test]
    fn phrase_stays_editable_until_tab_completion() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, temp.path()).unwrap();
        frame(&ctx, &mut a, vec![]);
        click(&ctx, &mut a, pos2(255., 94.));
        for text in ["hunter", " ", "x", " ", "hunter"] {
            frame(&ctx, &mut a, vec![Input::Text(text.into())]);
            frame(&ctx, &mut a, vec![]);
            assert_eq!(a.tabs[0].chip_end, 0);
        }
        assert_eq!(a.tabs[0].query, "hunter x hunter");
        frame(&ctx, &mut a, vec![key(Key::Tab)]);
        assert_eq!(a.tabs[0].query, "hunter_x_hunter ");
        assert_eq!(a.tabs[0].chip_end, a.tabs[0].query.len());
        frame(&ctx, &mut a, vec![Input::Text("blue hair".into())]);
        frame(&ctx, &mut a, vec![key(Key::Tab)]);
        assert_eq!(a.tabs[0].query, "hunter_x_hunter blue_hair ");
        frame(&ctx, &mut a, vec![key(Key::Backspace)]);
        assert_eq!(a.tabs[0].query, "hunter_x_hunter ");
    }
    #[test]
    fn searched_tab_only_offers_its_own_results() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, temp.path()).unwrap();
        a.tabs[0].term = "sky".into();
        a.tabs[0].query = "sky".into();
        a.tabs[0].generation = 1;
        frame(&ctx, &mut a, vec![]);
        click(&ctx, &mut a, pos2(405., 94.));
        assert!(a.suggestions.bounds.is_none());
        for tags in ["sky aurora clouds", "sky aurora"] {
            a.tabs[0].posts.push(Post {
                tags: tags.into(),
                ..Default::default()
            });
        }
        frame(&ctx, &mut a, vec![]);
        assert!(a.suggestions.bounds.is_some());
        frame(&ctx, &mut a, vec![key(Key::Tab)]);
        assert_eq!(a.tabs[0].query, "sky aurora ");
    }
    #[test]
    fn click_opens_tag_list_without_submitting() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, temp.path()).unwrap();
        frame(&ctx, &mut a, vec![]);
        click(&ctx, &mut a, pos2(255., 94.));
        frame(&ctx, &mut a, vec![]);
        assert!(a.suggestions.bounds.is_some());
        frame(&ctx, &mut a, vec![key(Key::Tab)]);
        assert_eq!(a.tabs[0].query, "landscape ");
        assert!(a.suggestions.bounds.is_none());
        assert_eq!(a.inflight, 0);
    }
    #[test]
    fn wheel_scrolls_overflow_tabs_and_active_tab_is_revealed() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, temp.path()).unwrap();
        a.tabs = (0..30)
            .map(|n| Tab {
                term: format!("Sample search {n}"),
                ..Default::default()
            })
            .collect();
        a.focus_search = false;
        let draw = |app: &mut App, events| {
            let mut offset = 0.;
            let _ = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(420., 180.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let area = app.tab_bar(ui);
                    assert!(area.content_size.x > area.inner_rect.width());
                    assert!(ui.min_rect().right() <= 421., "{:?}", ui.min_rect());
                    offset = area.state.offset.x;
                },
            );
            offset
        };
        draw(&mut a, vec![]);
        let wheel = Input::MouseWheel {
            phase: TouchPhase::Move,
            unit: MouseWheelUnit::Point,
            delta: vec2(0., -150.),
            modifiers: Modifiers::NONE,
        };
        let x = draw(&mut a, vec![Input::PointerMoved(pos2(100., 12.)), wheel]);
        assert!(x > 0., "wheel delta lost");
        a.tab = 29;
        for _ in 0..40 {
            draw(&mut a, vec![]);
        }
        assert!(draw(&mut a, vec![]) > 2000.);
        a.tab = 0;
        for _ in 0..40 {
            draw(&mut a, vec![]);
        }
        assert!(draw(&mut a, vec![]) < 1.);
    }
    #[test]
    fn closing_last_tab_keeps_a_search_field() {
        let temp = tempfile::tempdir().unwrap();
        let mut a = App::with_profile(&Context::default(), temp.path()).unwrap();
        a.tabs.push(Tab::default());
        a.tabs[1].query = "keep".into();
        a.tab = 1;
        a.close_tab(0);
        assert_eq!(a.tabs[a.tab].query, "keep");
        a.close_tab(0);
        assert_eq!(a.tabs.len(), 1);
        assert!(a.tabs[a.tab].query.is_empty());
    }

    #[test]
    fn scroll_requests_next_page_once_and_keeps_failures_out_of_browse() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, temp.path()).unwrap();
        a.inflight = SEARCH_SLOTS; // Reserve the workers so this test never contacts a board.
        a.s.boards[1].enabled = true;
        a.tabs[0].query = "sky".into();
        a.search(&ctx, 1);
        let generation = a.tabs[0].generation;
        a.waiting.clear();
        let name = a.s.boards[0].name.clone();
        let other = a.s.boards[1].name.clone();
        let demo: Vec<Post> = (0..40)
            .map(|id| Post {
                id: id.to_string(),
                site: name.clone(),
                ..Default::default()
            })
            .collect();
        a.tx.send(Event::Search(
            generation,
            name.clone(),
            Ok(demo.clone()),
            Default::default(),
            Continuation::default(),
        ))
        .unwrap();
        a.tx.send(Event::Search(
            generation,
            other.clone(),
            Err(anyhow::anyhow!("HTTP 403 diagnostic text")),
            Default::default(),
            Continuation::default(),
        ))
        .unwrap();
        a.inflight = SEARCH_SLOTS + 2;
        let output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 760.))),
                ..Default::default()
            },
            |ui| a.update(ui),
        );
        for shape in output.shapes {
            if let epaint::Shape::Text(t) = shape.shape {
                assert!(!t.galley.text().contains("diagnostic text"))
            }
        }
        assert!(a.source_status[&other].contains("403"));
        assert!(a.log.iter().any(|(_, failed)| *failed));
        assert!(a.waiting.is_empty());
        let center = pos2(500., 400.);
        for _ in 0..24 {
            frame(
                &ctx,
                &mut a,
                vec![
                    Input::PointerMoved(center),
                    Input::MouseWheel {
                        phase: TouchPhase::Move,
                        unit: MouseWheelUnit::Point,
                        delta: vec2(0., -500.),
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        assert_eq!(a.waiting.len(), 1);
        let job = a.waiting.pop_front().unwrap();
        assert_eq!(
            (job.page, job.query, job.board.name),
            (2, "sky".into(), name.clone())
        );
        a.inflight = SEARCH_SLOTS + 1;
        a.tx.send(Event::Search(
            generation,
            name,
            Ok(demo),
            Default::default(),
            Continuation::default(),
        ))
        .unwrap();
        frame(&ctx, &mut a, vec![]);
        assert!(a.tabs[0].stream.boards.is_empty());
        assert_eq!(a.tabs[0].posts.len(), 40);
        assert!(a.waiting.is_empty());
    }
    #[test]
    fn reopen_search_keeps_ratings_without_retaining_posts() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, dir.path()).unwrap();
        a.inflight = SEARCH_SLOTS;
        for n in 0..12 {
            a.tabs[0].term = format!("cat{n}");
            a.tabs[0].filter.rating = "general,sensitive".into();
            a.close_tab(0);
        }
        assert_eq!(a.closed_searches.len(), 8);
        let mut shortcut = key(Key::T);
        if let Input::Key { modifiers, .. } = &mut shortcut {
            *modifiers = Modifiers::COMMAND | Modifiers::SHIFT;
        }
        frame(&ctx, &mut a, vec![shortcut]);
        assert_eq!(a.tabs[a.tab].query, "cat11");
        assert_eq!(a.tabs[a.tab].filter.rating, "general,sensitive");
    }
    #[test]
    fn mixed_ratings_keep_both_groups_and_page_once() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, dir.path()).unwrap();
        a.inflight = SEARCH_SLOTS;
        for b in &mut a.s.boards {
            b.enabled = b.name == "Danbooru";
        }
        a.tabs[0].query = "cat sweater".into();
        a.tabs[0].filter.rating = "general,sensitive".into();
        a.search(&ctx, 1);
        for page in 1..=3 {
            assert_eq!(a.waiting.len(), 1);
            let job = a.waiting.pop_front().unwrap();
            assert_eq!(job.query, "cat sweater");
            assert_eq!(job.page, page);
            let rows = ["g", "sensitive", "q", "e", "", "safe"]
                .into_iter()
                .map(|rating| Post {
                    site: job.board.name.clone(),
                    id: format!("{page}-{rating}"),
                    rating: rating.into(),
                    ..Default::default()
                })
                .collect();
            a.inflight += 1;
            a.tabs[0].stream.last_load = None;
            a.tx.send(Event::Search(
                job.generation,
                job.board.name,
                Ok(rows),
                Default::default(),
                Continuation::default(),
            ))
            .unwrap();
            frame(&ctx, &mut a, vec![]);
        }
        assert_eq!(a.tabs[0].posts.len(), 6);
        assert!(
            a.tabs[0]
                .posts
                .iter()
                .all(|p| matches!(p.rating.as_str(), "g" | "sensitive"))
        );
        drop(a);
        let a = App::with_profile(&ctx, dir.path()).unwrap();
        assert_eq!(a.tabs[0].filter.rating, "general,sensitive");
    }
    #[test]
    fn harbor_layouts_render_with_filters() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, dir.path()).unwrap();
        let t = &mut a.tabs[0];
        t.generation = 1;
        t.page = 1;
        t.term = "hatsune_miku vocaloid blue_hair -rain".into();
        t.query = t.term.clone();
        t.filter.rating = "general,sensitive".into();
        t.raw = vec![Post {
            site: "Danbooru".into(),
            id: "1".into(),
            rating: "g".into(),
            tags: "cat indoors".into(),
            character: "demo_character".into(),
            artist: "demo_artist".into(),
            ..Default::default()
        }];
        t.posts = t.raw.clone();
        a.suggestions.learn_kinds(&t.raw[0]);
        assert_eq!(a.suggestions.style("demo_character", true).0, "Character");
        assert_eq!(a.suggestions.style("demo_artist", true).0, "Artist");
        let mut renderer = egui_software_backend::EguiSoftwareRender::new(
            egui_software_backend::ColorFieldOrder::Rgba,
        );
        for compact in [false, true] {
            a.s.compact_nav = compact;
            for filters in [false, true] {
                a.filters_open = filters;
                for _ in 0..3 {
                    let out = ctx.run_ui(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 760.))),
                            ..Default::default()
                        },
                        |ui| a.update(ui),
                    );
                    let jobs = ctx.tessellate(out.shapes, out.pixels_per_point);
                    let mut buf = vec![[0u8; 4]; 1120 * 760];
                    renderer.render(
                        &mut egui_software_backend::BufferMutRef::new(&mut buf, 1120, 760),
                        &jobs,
                        &out.textures_delta,
                        out.pixels_per_point,
                    );
                    if let Some(dir) = std::env::var_os("FRAMEBIRD_LAYOUT_DIR") {
                        image::save_buffer(
                            std::path::PathBuf::from(dir)
                                .join(format!("layout-{compact}-{filters}.png")),
                            buf.as_flattened(),
                            1120,
                            760,
                            image::ColorType::Rgba8,
                        )
                        .unwrap();
                    }
                }
                assert_eq!(
                    a.tabs[0].posts.len(),
                    1,
                    "compact={compact} filters={filters}"
                );
            }
        }
    }
    #[test]
    fn sparse_rating_keeps_loading_without_scrolling_and_resets_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, dir.path()).unwrap();
        a.inflight = SEARCH_SLOTS;
        for b in &mut a.s.boards {
            b.enabled = b.name == "Danbooru";
        }
        a.tabs[0].query = "sky".into();
        a.tabs[0].filter.rating = "explicit".into();
        a.search(&ctx, 1);
        for page in 1..=8 {
            let job = a
                .waiting
                .pop_front()
                .expect("short filtered grid should advance");
            assert_eq!(job.query, "sky rating:explicit");
            assert_eq!(job.page, page);
            let row = Post {
                site: job.board.name.clone(),
                id: page.to_string(),
                rating: if page <= 4 { "g" } else { "e" }.into(),
                ..Default::default()
            };
            a.inflight += 1;
            a.tabs[0].stream.last_load = None;
            a.tx.send(Event::Search(
                job.generation,
                job.board.name,
                Ok(vec![row]),
                Default::default(),
                Continuation::default(),
            ))
            .unwrap();
            frame(&ctx, &mut a, vec![]);
        }
        assert_eq!(a.tabs[0].posts.len(), 4);
        assert_eq!(a.tabs[0].raw.len(), 4);
        assert_eq!(a.tabs[0].query, "sky");
        a.tabs[0].filter.rating.clear();
        a.search(&ctx, 1);
        let job = a.waiting.pop_front().unwrap();
        assert_eq!((job.page, job.query), (1, "sky".into()));
        assert!(a.waiting.is_empty());
    }
    #[test]
    fn independent_sources_advance_without_skipping_a_slow_page() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, temp.path()).unwrap();
        a.inflight = SEARCH_SLOTS;
        a.s.boards[1].enabled = true;
        a.search(&ctx, 1);
        a.waiting.clear();
        let fast = a.s.boards[0].name.clone();
        let slow = a.s.boards[1].name.clone();
        let t = &mut a.tabs[0];
        t.pending -= 1;
        t.stream.busy.remove(&fast);
        t.note_source(
            &fast,
            &[],
            Continuation {
                more: Some(true),
                cursor: Some("n".into()),
            },
        );
        assert!(t.near_end(0., 600., 0., 5, 130.));
        a.load_more(&ctx);
        a.load_more(&ctx);
        assert_eq!(a.waiting.len(), 1);
        assert_eq!(a.waiting[0].page, 2);
        assert_eq!(a.waiting[0].board.name, fast);
        let t = &mut a.tabs[0];
        assert_eq!(t.stream.positions[&slow], 1);
        t.note_source(
            &fast,
            &[Post::default()],
            Continuation {
                more: Some(false),
                cursor: None,
            },
        );
        assert_eq!(t.stream.boards.len(), 1);
        assert_eq!(t.stream.boards[0].name, slow);
    }
    #[test]
    fn rating_queries_preserve_other_syntax() {
        let mut b = Settings::default().boards[1].clone();
        assert_eq!(
            catalog::query_for(&b, "rating:e sky", "explicit"),
            "rating:e sky"
        );
        assert_eq!(catalog::query_for(&b, "sky cloud", "explicit"), "sky cloud");
        b.kind = "Mastodon".into();
        assert_eq!(catalog::query_for(&b, "sky", "explicit"), "sky");
    }
    #[test]
    fn filtered_pages_stay_bounded_while_one_source_lags() {
        let mut tab = Tab {
            pending: 1,
            ..Default::default()
        };
        tab.filter.rating = "explicit".into();
        tab.stream.limit = 40;
        for n in 1..=500 {
            tab.stream.pages.push((n, tab.raw.len(), tab.posts.len()));
            let row = Post {
                id: n.to_string(),
                rating: "e".into(),
                ..Default::default()
            };
            tab.raw.push(row.clone());
            tab.posts.push(row);
            tab.finish_page();
            assert!(tab.stream.pages.len() <= 64 && tab.raw.len() <= 64 && tab.posts.len() <= 64);
        }
        assert_eq!(tab.posts.last().unwrap().id, "500");
    }
    #[test]
    fn rolling_pages_bound_memory_and_keep_anchors() {
        let mut t = Tab::default();
        let db = Connection::open_in_memory().unwrap();
        let s = Settings::default();
        t.stream.limit = 40;
        t.stream.boards.push(s.boards[0].clone());
        for page in 1..=500 {
            t.stream.pages.push((page, t.raw.len(), t.posts.len()));
            t.raw.extend((0..40).map(|n| Post {
                site: "demo".into(),
                id: format!("{page}-{n}"),
                tags: "landscape sky".repeat(24),
                ..Default::default()
            }));
            t.refresh(&s, &db);
            if page == 1 {
                t.selected.insert(3);
            }
            t.stream.offset = 2400.;
            t.finish_page();
            if page > 3 {
                let before = (2400. / 100.) as usize * 5 - t.stream.padding;
                let y = t.grid_offset(5, 100.).unwrap();
                assert_eq!((y / 100.) as usize * 5 - t.stream.padding, before - 40);
            }
            assert!(t.raw.len() <= 120 && t.posts.len() <= 120 && t.stream.pages.len() <= 3);
            assert!(t.stream.held.len() <= 1);
        }
        assert_eq!(t.download_items()[0].id, "1-3");
        t.clear_selection();
        t.near_end(800., 400., 2400., 5, 100.);
        assert_eq!(t.page, 499);
        assert_eq!(t.download_items().len(), 40);
        assert!(t.download_items().iter().all(|p| p.id.starts_with("499-")));
        t.stream.skipped = 7;
        t.stream.offset = 500.;
        assert_eq!(t.grid_offset(4, 100.), Some(400.));
        assert_eq!(t.stream.padding, 3);
    }

    #[test]
    fn viewer_toolbar_layout() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = App::with_profile(&ctx, temp.path()).unwrap();
        let p = Post {
            site: "Test".into(),
            id: "2".into(),
            url: "invalid:fixture".into(),
            link: "invalid:fixture".into(),
            tags: "sky".into(),
            ..Default::default()
        };
        app.viewer.open(&[p.clone(), p], 0);
        let mut renderer = egui_software_backend::EguiSoftwareRender::new(
            egui_software_backend::ColorFieldOrder::Rgba,
        );
        for width in [760, 1240] {
            for _ in 0..3 {
                let out = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            vec2(width as f32, 520.),
                        )),
                        ..Default::default()
                    },
                    |ui| app.update(ui),
                );
                for clipped in &out.shapes {
                    if let epaint::Shape::Text(label) = &clipped.shape
                        && label.pos.y < 125.
                    {
                        assert!(
                            label.pos.x + label.galley.size().x <= width as f32,
                            "{}",
                            label.galley.text()
                        );
                    }
                }
                if let Some(dir) = std::env::var_os("FRAMEBIRD_LAYOUT_DIR") {
                    let mut buf = vec![[0u8; 4]; width * 520];
                    let jobs = ctx.tessellate(out.shapes, out.pixels_per_point);
                    renderer.render(
                        &mut egui_software_backend::BufferMutRef::new(&mut buf, width, 520),
                        &jobs,
                        &out.textures_delta,
                        out.pixels_per_point,
                    );
                    image::save_buffer(
                        std::path::PathBuf::from(dir).join(format!("viewer-{width}.png")),
                        buf[..width * 120].as_flattened(),
                        width as u32,
                        120,
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                }
            }
        }
    }
    #[test]
    fn heart_bulk_and_back() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, temp.path()).unwrap();
        let t = &mut a.tabs[0];
        t.generation = 1;
        t.page = 1;
        for id in ["1", "2", "3"] {
            t.posts.push(Post {
                site: "Test".into(),
                id: id.into(),
                url: "invalid:fixture".into(),
                ..Default::default()
            });
        }
        for _ in 0..3 {
            frame(&ctx, &mut a, vec![]);
        }
        let tile = ctx
            .data(|d| d.get_temp::<Rect>(Id::new("first tile")))
            .unwrap();
        let heart = tile.right_top() + vec2(-21., 21.);
        for expected in [1, 0] {
            click(&ctx, &mut a, heart);
            assert_eq!(
                a.db.query_row("SELECT count(*) FROM image_favorites", [], |r| r
                    .get::<_, usize>(0))
                    .unwrap(),
                expected
            );
            assert_eq!(a.tabs[0].selection_count(), 0);
            assert!(a.tabs[0].preview.is_none());
        }
        click(&ctx, &mut a, tile.center());
        click(&ctx, &mut a, tile.center() + vec2(tile.width() + 5., 0.));
        assert_eq!(a.tabs[0].selection_count(), 2);
        a.tabs[0].stream.held.insert(
            "Test:4".into(),
            Post {
                site: "Test".into(),
                id: "4".into(),
                ..Default::default()
            },
        );
        for _ in 0..2 {
            frame(&ctx, &mut a, vec![]);
        }
        let point = |id| ctx.data(|d| d.get_temp::<Pos2>(Id::new(id))).unwrap();
        click(&ctx, &mut a, point("bulk-button"));
        for _ in 0..3 {
            frame(&ctx, &mut a, vec![]);
        }
        click(&ctx, &mut a, point("bulk-input"));
        frame(&ctx, &mut a, vec![Input::Text("Art".into())]);
        frame(&ctx, &mut a, vec![key(Key::Enter)]);
        assert_eq!(a.db.query_row("SELECT count(*) FROM image_members WHERE folder='Art' AND k IN ('Test:1','Test:2','Test:4')",[],|r|r.get::<_,usize>(0)).unwrap(),3);
        assert_eq!(a.tabs[0].selection_count(), 0);
        a.view = 4;
        for _ in 0..3 {
            frame(&ctx, &mut a, vec![]);
        }
        for col in 0..2usize {
            let check = ctx
                .data(|d| d.get_temp::<Pos2>(Id::new(("check", 0usize, col))))
                .unwrap();
            click(&ctx, &mut a, check);
            for _ in 0..2 {
                frame(&ctx, &mut a, vec![]);
            }
        }
        click(&ctx, &mut a, point("bulk-button"));
        for _ in 0..3 {
            frame(&ctx, &mut a, vec![]);
        }
        click(&ctx, &mut a, point("bulk-input"));
        frame(&ctx, &mut a, vec![Input::Text("Stars".into())]);
        frame(&ctx, &mut a, vec![key(Key::Enter)]);
        assert_eq!(
            a.db.query_row(
                "SELECT count(*) FROM image_members WHERE folder='Stars'",
                [],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
            2
        );
        a.viewer.open(&a.tabs[0].posts, 0);
        for _ in 0..3 {
            frame(&ctx, &mut a, vec![]);
        }
        click(&ctx, &mut a, point("viewer-back"));
        assert!(!a.viewer.active);
    }
    #[test]
    fn reverse_hover_and_return_to_original_tab() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut a = App::with_profile(&ctx, temp.path()).unwrap();
        let p = Post {
            site: "Example".into(),
            id: "123".into(),
            thumb: "invalid:local-test".into(),
            ..Default::default()
        };
        a.tabs[0].posts.push(p.clone());
        a.tabs[0].page = 1;
        a.tabs[0].generation = 1;
        frame(&ctx, &mut a, vec![]);
        let image = ctx
            .data(|d| d.get_temp::<Rect>(Id::new("first tile")))
            .unwrap();
        let pos = image.right_top() + vec2(-40., 52.);
        frame(&ctx, &mut a, vec![Input::PointerMoved(pos)]);
        click(&ctx, &mut a, pos);
        assert!(matches!(&a.reverse.input,Some(reverse::Input::Item(q)) if q.id=="123"));
        assert!(a.tabs[0].preview.is_none());
        frame(&ctx, &mut a, vec![key(Key::Escape)]);
        assert!(a.reverse.input.is_none());
        a.tabs.push(Tab {
            reverse: Some(reverse::Results {
                engine: reverse::Engine::Artwork,
                input: reverse::Input::Item(Box::new(p)),
                error: None,
            }),
            generation: 2,
            gallery_tab: true,
            pending: 1,
            ..Default::default()
        });
        // A second dialog must close independently while the first tab waits.
        for _ in 0..2 {
            a.reverse.input = Some(reverse::Input::File("other.jpg".into()));
            a.reverse.cancel_rect = None;
            for _ in 0..4 {
                frame(&ctx, &mut a, vec![]);
            }
            let cancel = a.reverse.cancel_rect.expect("dialog body missing").center();
            click(&ctx, &mut a, cancel);
            frame(&ctx, &mut a, vec![]);
            assert!(a.reverse.input.is_none(), "Cancel left the dialog open");
            assert_eq!(a.tabs[1].pending, 1);
            assert_eq!(a.tabs[1].generation, 2);
        }
        let found = Post {
            site: "Example".into(),
            id: "456".into(),
            match_info: "98% match".into(),
            ..Default::default()
        };
        a.finish_reverse(2, reverse::Engine::Artwork, Ok(vec![found]));
        assert_eq!(a.tabs[1].posts[0].match_info, "98% match");
        assert!(!a.tabs[1].posts[0].downloadable());
        assert_eq!(a.tabs[1].pending, 0);
        a.close_tab(1);
        a.finish_reverse(2, reverse::Engine::Artwork, Ok(vec![]));
        assert_eq!(a.tabs[0].posts[0].id, "123");
    }
}
