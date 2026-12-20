use super::*;
pub fn viewed(db: &Connection, fav: Option<&str>, p: &Post) -> bool {
    fav.is_some_and(|f| {
        db.prepare_cached("SELECT EXISTS(SELECT 1 FROM viewed WHERE favorite=? AND k=?)")
            .and_then(|mut st| st.query_row([f, &p.key()], |r| r.get(0)))
            .unwrap_or(false)
    })
}
pub fn mark_seen(db: &Connection, fav: &str, posts: &[Post]) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    for p in posts {
        tx.execute("INSERT OR IGNORE INTO viewed VALUES(?,?)", [fav, &p.key()])?;
    }
    tx.commit()?;
    Ok(())
}
impl Tab {
    pub fn visible(&self, p: &Post, s: &Settings, db: &Connection) -> bool {
        self.filter.accepts(p, s, db) && !(self.unseen && viewed(db, self.favorite.as_deref(), p))
    }
    pub fn refresh(&mut self, s: &Settings, db: &Connection) {
        if self.sleep.is_some() {
            return;
        }
        let selected: HashSet<_> = self
            .selected
            .iter()
            .filter_map(|&i| self.posts.get(i).map(Post::key))
            .collect();
        let preview = self.preview.and_then(|i| self.posts.get(i).map(Post::key));
        let mut posts = Vec::with_capacity(self.raw.len());
        let mut starts = Vec::new();
        for (i, (_, start, _)) in self.stream.pages.iter().enumerate() {
            let end = self.stream.pages.get(i + 1).map_or(self.raw.len(), |p| p.1);
            let from = posts.len();
            starts.push(from);
            posts.extend(
                self.raw[*start..end]
                    .iter()
                    .filter(|p| self.visible(p, s, db))
                    .cloned(),
            );
            self.filter.order(&mut posts[from..]);
        }
        if starts.is_empty() {
            posts.extend(self.raw.iter().filter(|p| self.visible(p, s, db)).cloned());
            self.filter.order(&mut posts);
        }
        for (page, start) in self.stream.pages.iter_mut().zip(starts) {
            page.2 = start;
        }
        self.posts = posts;
        self.selected = self
            .posts
            .iter()
            .enumerate()
            .filter_map(|(i, p)| selected.contains(&p.key()).then_some(i))
            .collect();
        if !self.stream.held.is_empty() {
            for (i, p) in self.posts.iter().enumerate() {
                if self.stream.held.remove(&p.key()).is_some() {
                    self.selected.insert(i);
                }
            }
        }
        self.preview = preview.and_then(|k| self.posts.iter().position(|p| p.key() == k));
    }
}
fn choose(ui: &mut Ui, label: &str, target: &mut String, options: &[&str]) {
    ComboBox::from_id_salt(label)
        .width(98.)
        .selected_text(if target.is_empty() {
            label
        } else {
            target.as_str()
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(target, String::new(), label);
            for &s in options {
                ui.selectable_value(target, s.to_owned(), s);
            }
        });
}
pub fn filter_bar(
    ui: &mut Ui,
    t: &mut Tab,
    s: &mut Settings,
    db: &Connection,
    expanded: bool,
) -> bool {
    let original = t.filter.clone();
    let f = &mut t.filter;
    let mut resized = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 26.;
        if t.generation != 0 {
            ui.strong(format!("{} results", t.posts.len()))
                .on_hover_text(format!("{} before local filters", t.raw.len()));
            if t.pending > 0 {
                ui.spinner();
            }
            ui.separator();
        }
        choose(
            ui,
            "All ratings",
            &mut f.rating,
            &["safe", "general", "sensitive", "questionable", "explicit"],
        );
        if t.generation != 0 || expanded {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button("View", |ui| {
                    ui.label("Thumbnail size");
                    resized = ui
                        .add(Slider::new(&mut s.tile, 120.0..=300.).show_value(false))
                        .changed();
                    resized |= ui.checkbox(&mut s.fill_tiles, "Fill tiles").changed();
                    resized |= ui.checkbox(&mut s.hover_zoom, "Hover zoom").changed();
                });
                let names = ["Random", "Top score", "Largest", "By site", "Source order"];
                ComboBox::from_id_salt("sort")
                    .width(108.)
                    .selected_text(names.get(f.sort).copied().unwrap_or("Random"))
                    .show_ui(ui, |ui| {
                        for (i, n) in names.iter().enumerate() {
                            ui.selectable_value(&mut f.sort, i, *n);
                        }
                    });
                if !expanded && ui.available_width() > 114. {
                    ui.checkbox(&mut f.hide_saved, "Hide saved");
                }
            });
        }
    });
    if expanded {
        ui.horizontal_wrapped(|ui| {
 let labels=["All artwork","AI tagged only","Hide AI tagged"];
 let mode=ComboBox::from_id_salt("ai").selected_text(labels[f.ai.min(2) as usize]).show_ui(ui,|ui|{
 for (i,label) in labels.iter().enumerate(){ui.selectable_value(&mut f.ai,i as u8,*label);}
 });
 mode.response.on_hover_text("Uses AI-generated and AI-assisted tags. Untagged artwork can still be AI-generated.");
 let mut active=f.color.is_some();
 if ui.checkbox(&mut active,"Color").changed(){f.color=active.then_some([38,149,164]);f.tolerance=48;}
 if let Some(rgb)=&mut f.color{ui.color_edit_button_srgb(rgb);ui.add(Slider::new(&mut f.tolerance,0..=150).text("Tolerance"));}
 if f.sort==0&&ui.button("Shuffle").clicked(){f.seed=framebird::filter::shuffle_seed();}
 });
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut f.text)
                    .desired_width((ui.available_width() - 120.).max(120.))
                    .hint_text("sky -rain  score:>=10  width:1200..4000"),
            );
            choose(
                ui,
                "All formats",
                &mut f.ext,
                &[
                    "jpg", "jpeg", "png", "gif", "webp", "avif", "mp4", "webm", "bmp", "jxl",
                ],
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(
                DragValue::new(&mut f.min_width)
                    .prefix("Width ≥ ")
                    .range(0..=100000),
            );
            ui.add(
                DragValue::new(&mut f.min_height)
                    .prefix("Height ≥ ")
                    .range(0..=100000),
            );
            ui.checkbox(&mut f.hide_saved, "Hide saved");
            if ui.button("Reset filters").clicked() {
                *f = Filter {
                    seed: framebird::filter::shuffle_seed(),
                    ..Default::default()
                };
            }
        });
    } else if f.ai != 0
        || f.color.is_some()
        || !f.text.is_empty()
        || !f.ext.is_empty()
        || f.min_width > 0
        || f.min_height > 0
    {
        let mut active = vec![];
        if f.ai != 0 {
            active.push(if f.ai == 1 {
                "AI tagged only".to_string()
            } else {
                "Hide AI tagged".to_string()
            });
        }
        if let Some([r, g, b]) = f.color {
            active.push(format!("#{r:02X}{g:02X}{b:02X}"));
        }
        if !f.text.is_empty() {
            active.push(f.text.clone())
        }
        if !f.ext.is_empty() {
            active.push(f.ext.clone())
        }
        if f.min_width > 0 {
            active.push(format!("Width ≥ {}", f.min_width));
        }
        if f.min_height > 0 {
            active.push(format!("Height ≥ {}", f.min_height))
        }
        ui.add(Label::new(format!("Filters   {}", active.join("    "))).truncate());
    }
    if f.sort == 0 && original.sort != 0 {
        f.seed = framebird::filter::shuffle_seed();
    }
    if original != t.filter {
        t.refresh(s, db)
    }
    resized
}
pub fn safe_reason(detail: &str) -> &'static str {
    for (key, msg) in [
        ("MD5", "Checksum mismatch"),
        ("Incomplete", "Incomplete response"),
        ("create", "Folder creation failed"),
        ("403", "Access denied"),
        ("401", "Sign-in required"),
        ("429", "Rate limited"),
        ("content type", "Unexpected media type"),
    ] {
        if detail.contains(key) {
            return msg;
        }
    }
    "See Downloads for details"
}
impl App {
    pub fn record(&mut self, msg: String, error: bool) {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if self.log.len() >= 500 {
            self.log.pop_back();
        }
        let msg = msg
            .split_whitespace()
            .map(|word| {
                if word.contains("://") || word.contains('=') {
                    "[hidden]"
                } else {
                    word
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        self.log.push_front((
            format!(
                "{:02}:{:02}:{:02}   {}",
                ts / 3600 % 24,
                ts / 60 % 60,
                ts % 60,
                msg.chars().take(250).collect::<String>()
            ),
            error,
        ));
    }
    pub fn log_panel(&mut self, ui: &mut Ui) {
        ui.heading("Log");
        ui.weak("Current session   /   UTC   /   Last 500 events");
        ui.horizontal_wrapped(|ui| {
            ui.add(TextEdit::singleline(&mut self.log_query).hint_text("Find an event"));
            ui.checkbox(&mut self.only_errors, "Errors only");
            if ui.button("Clear log").clicked() {
                self.log.clear()
            }
        });
        let q = self.log_query.to_lowercase();
        let entries: Vec<_> = self
            .log
            .iter()
            .filter(|(m, e)| (!self.only_errors || *e) && m.to_lowercase().contains(&q))
            .collect();
        ui.horizontal(|ui| {
            ui.label(format!("{} events", entries.len()));
            if ui.button("Copy visible").clicked() {
                ui.ctx().copy_text(
                    entries
                        .iter()
                        .map(|(s, _)| s.as_str())
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            }
        });
        ui.separator();
        ScrollArea::vertical().show(ui, |ui| {
            for (msg, error) in entries {
                if *error {
                    ui.colored_label(Color32::from_rgb(238, 138, 104), msg);
                } else {
                    ui.label(msg);
                }
                ui.separator();
            }
        });
    }
    pub fn favorites_panel(&mut self, ui: &mut Ui) {
        ui.heading(format!("Favorites   /   {}", self.s.favorites.len()));
        ui.weak("Open a saved search to see unviewed posts. Marking a page viewed only affects that favorite.");
        ui.horizontal_wrapped(|ui| {
            let edit =
                ui.add(TextEdit::singleline(&mut self.fav_query).hint_text("Add a tag or search"));
            if primary(ui, "Add favorite").clicked()
                || edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
            {
                let q = self.fav_query.trim().to_owned();
                if !q.is_empty() && !self.s.favorites.contains(&q) {
                    self.s.favorites.push(q);
                    self.dirty = true
                }
                self.fav_query.clear()
            }
            ui.add(TextEdit::singleline(&mut self.find_fav).hint_text("Filter favorites"));
        });
        ui.horizontal_wrapped(|ui| {
            let groups: std::collections::BTreeSet<_> = self.s.groups.values().collect();
            ComboBox::from_id_salt("favorite-group")
                .selected_text(if self.desk.group.is_empty() {
                    "All groups"
                } else {
                    &self.desk.group
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.desk.group, String::new(), "All groups");
                    for g in groups {
                        ui.selectable_value(&mut self.desk.group, g.clone(), g);
                    }
                });
            if !self.s.watches.is_empty() {
                if self.desk.busy() {
                    ui.spinner();
                    ui.weak("Checking favorites");
                } else if ui.button("Check now").clicked() {
                    self.desk.next = None;
                    ui.ctx().request_repaint();
                }
            }
            ui.weak(
                "Watch checks the first 25 results per enabled source every 30 minutes while open.",
            );
        });
        ui.separator();
        let mut open = None;
        let mut reset = None;
        let mut remove = None;
        ScrollArea::vertical().show(ui, |ui| {
            for (i, q) in self.s.favorites.iter().enumerate() {
                if (!self.desk.group.is_empty() && self.s.groups.get(q) != Some(&self.desk.group))
                    || !q.to_lowercase().contains(&self.find_fav.to_lowercase())
                {
                    continue;
                }
                ui.push_id(i, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(RichText::new(q).strong()).clicked() {
                            open = Some(q.clone())
                        }
                        let mut g = self.s.groups.get(q).cloned().unwrap_or_default();
                        if ui
                            .add(
                                TextEdit::singleline(&mut g)
                                    .desired_width(105.)
                                    .char_limit(40)
                                    .hint_text("Group name"),
                            )
                            .changed()
                        {
                            self.s.groups.insert(q.clone(), g);
                            self.desk.group.clear();
                            self.dirty = true;
                        }
                        let mut watching = self.s.watches.contains(q);
                        if ui.checkbox(&mut watching, "Watch").changed() {
                            if watching {
                                self.s.watches.insert(q.clone());
                                self.desk.next = None;
                            } else {
                                self.s.watches.remove(q);
                            }
                            self.dirty = true;
                            ui.ctx().request_repaint();
                        }
                        if let Some(ids) = self.desk.news.get(q) {
                            ui.strong(format!("{} new", ids.len()));
                        }
                        if self.desk.failures.contains(q) {
                            ui.weak("Incomplete check");
                        }
                        if ui.small_button("Reset viewed").clicked() {
                            reset = Some(q.clone());
                        }
                        if ui.small_button("Remove").clicked() {
                            remove = Some(i)
                        }
                    });
                    ui.separator();
                });
            }
        });
        if let Some(q) = reset.as_ref() {
            match self.db.execute("DELETE FROM viewed WHERE favorite=?", [q]) {
                Ok(_) => {
                    for t in &mut self.tabs {
                        if t.favorite.as_ref() == Some(q) {
                            t.refresh(&self.s, &self.db)
                        }
                    }
                    self.status = "Viewed history reset".into();
                }
                Err(e) => self.status = e.to_string(),
            }
        }
        if let Some(i) = remove {
            let q = self.s.favorites.remove(i);
            let _ = self.db.execute("DELETE FROM viewed WHERE favorite=?", [q]);
            self.dirty = true;
        }
        if let Some(q) = open {
            self.desk.news.remove(&q);
            self.tabs.push(Tab {
                query: q.clone(),
                favorite: Some(q),
                unseen: true,
                ..Default::default()
            });
            self.tab = self.tabs.len() - 1;
            self.view = 0;
            self.search(ui.ctx(), 1)
        }
    }
}
