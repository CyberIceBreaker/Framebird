use super::*;
use rusqlite::params;

const PAGE: usize = 48;

#[derive(Default)]
pub struct Library {
    pub searches: bool,
    folder: Option<String>,
    pub(super) draft: String,
    oldest: bool,
    page: usize,
    cache: Option<Vec<Post>>,
    more: bool,
    error: String,
    deleting: bool,
    checked: HashSet<String>,
}

fn save(db: &Connection, p: &Post, folder: Option<&str>) -> Result<()> {
    save_many(db, std::iter::once(p), folder)
}

fn save_many<'a>(
    db: &Connection,
    posts: impl Iterator<Item = &'a Post>,
    folder: Option<&str>,
) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    if let Some(name) = folder {
        tx.execute("INSERT OR IGNORE INTO image_folders VALUES(?)", [name])?;
    }
    {
        let mut insert=tx.prepare_cached("INSERT INTO image_favorites(k,post) VALUES(?,?) ON CONFLICT(k) DO UPDATE SET post=excluded.post")?;
        let mut assign = tx.prepare_cached("INSERT OR IGNORE INTO image_members VALUES(?,?)")?;
        for p in posts {
            let key = p.key();
            let mut clean = session::safe_post(p.clone());
            clean.query.clear();
            clean.source.clear();
            clean.match_info.clear();
            insert.execute(params![key, serde_json::to_string(&clean)?])?;
            if let Some(name) = folder {
                assign.execute([name, &key])?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

fn remove(db: &Connection, key: &str) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    tx.execute("DELETE FROM image_members WHERE k=?", [key])?;
    tx.execute("DELETE FROM image_favorites WHERE k=?", [key])?;
    tx.commit()?;
    Ok(())
}

fn delete_folder(db: &Connection, name: &str) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    tx.execute("DELETE FROM image_members WHERE folder=?", [name])?;
    tx.execute("DELETE FROM image_folders WHERE name=?", [name])?;
    tx.commit()?;
    Ok(())
}

fn folders(db: &Connection, key: &str) -> Result<Vec<(String, bool)>> {
    let mut stmt=db.prepare_cached("SELECT name,EXISTS(SELECT 1 FROM image_members WHERE folder=name AND k=?) FROM image_folders ORDER BY name COLLATE NOCASE")?;
    Ok(stmt
        .query_map([key], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

fn heart(p: &Painter, c: Pos2, color: Color32, filled: bool) {
    if filled {
        for x in [-3.6, 3.6] {
            p.circle_filled(c + vec2(x, -2.), 4.6, color);
        }
        p.add(Shape::convex_polygon(
            vec![c + vec2(-7.7, 0.), c + vec2(7.7, 0.), c + vec2(0., 8.)],
            color,
            Stroke::NONE,
        ));
    } else {
        let points = [
            (0., 7.5),
            (-7., 0.5),
            (-7.8, -2.),
            (-7., -4.6),
            (-5., -6.),
            (-2.5, -6.),
            (0., -4.),
            (2.5, -6.),
            (5., -6.),
            (7., -4.6),
            (7.8, -2.),
            (7., 0.5),
        ];
        p.add(Shape::closed_line(
            points.map(|(x, y)| c + vec2(x, y)).to_vec(),
            Stroke::new(1.7_f32, color),
        ));
    }
}

pub fn reaction(ui: &mut Ui, active: bool, favorite: bool) -> Response {
    let label = match (favorite, active) {
        (true, true) => "Favorited",
        (true, false) => "Favorite",
        (false, true) => "Liked",
        (false, false) => "Like",
    };
    let response = ui.add(
        Button::selectable(active, format!("      {label}"))
            .min_size(vec2(if favorite { 104. } else { 77. }, 29.)),
    );
    let c = response.rect.left_center() + vec2(16., 0.);
    if favorite {
        heart(
            ui.painter(),
            c,
            if ui.visuals().dark_mode {
                Color32::from_rgb(255, 115, 145)
            } else {
                Color32::from_rgb(184, 28, 79)
            },
            active,
        );
    } else {
        let color = accent(ui);
        let points = [
            (-4., -2.),
            (-1., -5.),
            (0., -8.),
            (2., -8.),
            (3., -6.),
            (2., -2.),
            (7., -2.),
            (8., 0.),
            (6., 6.),
            (4., 7.),
            (-4., 7.),
        ];
        ui.painter().add(Shape::closed_line(
            points.map(|(x, y)| c + vec2(x, y)).to_vec(),
            Stroke::new(1.6_f32, color),
        ));
        ui.painter().rect_filled(
            Rect::from_min_size(c + vec2(-8., -2.), vec2(2.5, 10.)),
            1.,
            color,
        );
    }
    response
}

fn is_saved(db: &Connection, k: &str) -> rusqlite::Result<bool> {
    db.prepare_cached("SELECT EXISTS(SELECT 1 FROM image_favorites WHERE k=?)")?
        .query_row([k], |r| r.get(0))
}

impl Library {
    pub fn hover(
        &mut self,
        ui: &mut Ui,
        db: &Connection,
        p: &Post,
        tile: &Response,
        image: Rect,
    ) -> bool {
        if !ui.rect_contains_pointer(image) {
            return false;
        }
        let rect = Rect::from_min_size(image.right_top() + vec2(-37., 6.), Vec2::splat(31.));
        let key = p.key();
        let saved = match is_saved(db, &key) {
            Ok(v) => v,
            Err(e) => {
                self.error = e.to_string();
                return false;
            }
        };
        let button = ui
            .interact(rect, tile.id.with("heart"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if saved {
                "Remove from Favorites and all folders"
            } else {
                "Add to Favorites"
            });
        let over = button.hovered() || button.is_pointer_button_down_on();
        ui.painter().circle_filled(
            rect.center(),
            15.,
            Color32::from_black_alpha(if over { 238 } else { 185 }),
        );
        heart(
            ui.painter(),
            rect.center(),
            if saved || over {
                Color32::from_rgb(255, 105, 138)
            } else {
                Color32::WHITE
            },
            saved,
        );
        if button.clicked() {
            self.changed(
                ui,
                if saved {
                    remove(db, &key)
                } else {
                    save(db, p, None)
                },
            );
            return true;
        }
        over
    }

    pub fn bulk(&mut self, ui: &mut Ui, db: &Connection, t: &mut Tab, status: &mut String) {
        let count = t.selection_count();
        if let Some(folder) = Self::destination(ui, db, count, &mut self.draft, false) {
            let posts = t
                .posts
                .iter()
                .enumerate()
                .filter_map(|(i, p)| t.selected.contains(&i).then_some(p))
                .chain(t.stream.held.values());
            let result = save_many(db, posts, folder.as_deref());
            if result.is_ok() {
                *status = format!(
                    "Saved {count} to {}",
                    folder.as_deref().unwrap_or("Favorites")
                );
                t.clear_selection();
                self.draft.clear();
            }
            self.changed(ui, result);
        }
        if !self.error.is_empty() {
            ui.weak(&self.error);
        }
    }

    fn destination(
        ui: &mut Ui,
        db: &Connection,
        count: usize,
        draft: &mut String,
        saved: bool,
    ) -> Option<Option<String>> {
        let mut destination = None;
        let button = ui
            .button(format!("♥  {count} to folder…"))
            .on_hover_text("Add selected images to a Favorites folder");
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(Id::new("bulk-button"), button.rect.center()));
        Popup::menu(&button)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(255.);
                ui.strong(format!("Save {count} to Favorites"));

                if !saved && ui.button("All images").clicked() {
                    destination = Some(None);
                }
                match folders(db, "") {
                    Ok(names) => {
                        ScrollArea::vertical().max_height(180.).show(ui, |ui| {
                            for (name, _) in names {
                                if ui.button(&name).clicked() {
                                    destination = Some(Some(name));
                                }
                            }
                        });
                    }
                    Err(e) => {
                        ui.weak(e.to_string());
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let edit = ui.add(
                        TextEdit::singleline(&mut *draft)
                            .desired_width(136.)
                            .char_limit(40)
                            .hint_text("New folder"),
                    );
                    #[cfg(test)]
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(Id::new("bulk-input"), edit.rect.center()));
                    let name = draft.trim();
                    if (ui
                        .add_enabled(!name.is_empty(), Button::new("Create + save"))
                        .clicked()
                        || edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        && !name.is_empty()
                    {
                        destination = Some(Some(name.to_owned()));
                    }
                });
                if destination.is_some() {
                    ui.close();
                }
            });
        destination
    }

    fn changed(&mut self, ui: &Ui, result: Result<()>) {
        match result {
            Ok(()) => {
                self.cache = None;
                self.error.clear();
                ui.ctx().request_repaint();
            }
            Err(e) => self.error = e.to_string(),
        }
    }

    fn create(&mut self, ui: &mut Ui, db: &Connection, post: Option<&Post>) {
        ui.horizontal(|ui| {
            let edit = ui.add(
                TextEdit::singleline(&mut self.draft)
                    .desired_width(145.)
                    .char_limit(40)
                    .hint_text("New folder"),
            );
            #[cfg(test)]
            ui.ctx()
                .data_mut(|d| d.insert_temp(Id::new("folder-input"), edit.rect.center()));
            let name = self.draft.trim().to_owned();
            if !name.is_empty()
                && (ui.button("Create").clicked()
                    || edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
            {
                let result = if let Some(p) = post {
                    save(db, p, Some(&name))
                } else {
                    db.execute("INSERT OR IGNORE INTO image_folders VALUES(?)", [&name])
                        .map(|_| ())
                        .map_err(Into::into)
                };
                if result.is_ok() {
                    self.draft.clear();
                    if post.is_none() {
                        self.select(Some(name));
                    }
                }
                self.changed(ui, result);
            } else if name.is_empty() {
                ui.add_enabled(false, Button::new("Create"));
            }
        });
    }

    pub fn controls(&mut self, ui: &mut Ui, db: &Connection, p: &Post) {
        let k = p.key();
        let saved = match is_saved(db, &k) {
            Ok(saved) => saved,
            Err(e) => {
                ui.weak(e.to_string());
                return;
            }
        };
        let star = reaction(ui, saved, true).on_hover_text(if saved {
            "Remove from Favorites and all folders"
        } else {
            "Bookmark this image on this device"
        });
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(Id::new("favorite-button"), star.rect.center()));
        if star.clicked() {
            self.changed(
                ui,
                if saved {
                    remove(db, &k)
                } else {
                    save(db, p, None)
                },
            );
        }
        let menu = ui.button("      Folders");
        let c = menu.rect.left_center() + vec2(16., 0.);
        let outline = [
            (-8., -6.),
            (-2., -6.),
            (0., -4.),
            (8., -4.),
            (8., 6.),
            (-8., 6.),
        ];
        ui.painter().add(Shape::closed_line(
            outline.map(|(x, y)| c + vec2(x, y)).to_vec(),
            Stroke::new(1.5_f32, ui.visuals().text_color()),
        ));
        Popup::menu(&menu)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(240.);
                ui.strong("Save to folders");
                match folders(db, &k) {
                    Ok(names) => {
                        ScrollArea::vertical().max_height(220.).show(ui, |ui| {
                            for (name, mut checked) in names {
                                if ui.checkbox(&mut checked, &name).changed() {
                                    let result = if checked {
                                        save(db, p, Some(&name))
                                    } else {
                                        db.execute(
                                            "DELETE FROM image_members WHERE folder=? AND k=?",
                                            [&name, &k],
                                        )
                                        .map(|_| ())
                                        .map_err(Into::into)
                                    };
                                    self.changed(ui, result);
                                }
                            }
                        });
                    }
                    Err(e) => {
                        ui.weak(e.to_string());
                    }
                }
                ui.separator();
                self.create(ui, db, Some(p));
            });
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(Id::new("folder-button"), menu.rect.center()));

        if !self.error.is_empty() {
            ui.weak(&self.error);
        }
    }

    fn select(&mut self, folder: Option<String>) {
        self.folder = folder;
        self.page = 0;
        self.cache = None;
        self.deleting = false;
    }

    fn load(&mut self, db: &Connection) -> Result<()> {
        let order = if self.oldest { "ASC" } else { "DESC" };
        let mut stmt=db.prepare_cached(&format!("SELECT post FROM image_favorites f WHERE ?1 IS NULL OR EXISTS(SELECT 1 FROM image_members WHERE folder=?1 AND k=f.k) ORDER BY f.id {order} LIMIT ?2 OFFSET ?3"))?;
        loop {
            let rows = stmt.query_map(params![self.folder, PAGE + 1, self.page * PAGE], |r| {
                r.get::<_, String>(0)
            })?;
            let mut posts = Vec::new();
            for row in rows {
                posts.push(serde_json::from_str(&row?)?);
            }
            if posts.is_empty() && self.page > 0 {
                self.page -= 1;
                continue;
            }
            self.more = posts.len() > PAGE;
            posts.truncate(PAGE);
            self.checked.clear();
            self.cache = Some(posts);
            return Ok(());
        }
    }

    pub fn panel(
        &mut self,
        ui: &mut Ui,
        db: &Connection,
        media: &mut media::Media,
        viewer: &mut viewer::Viewer,
        rating: &str,
        s: &Settings,
    ) {
        ui.horizontal_wrapped(|ui| {
            ComboBox::from_id_salt("image-folders")
                .selected_text(self.folder.as_deref().unwrap_or("All images"))
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(self.folder.is_none(), "All images")
                        .clicked()
                    {
                        self.select(None);
                    }
                    match folders(db, "") {
                        Ok(names) => {
                            for (name, _) in names {
                                if ui
                                    .selectable_label(self.folder.as_ref() == Some(&name), &name)
                                    .clicked()
                                {
                                    self.select(Some(name));
                                }
                            }
                        }
                        Err(e) => self.error = e.to_string(),
                    }
                });
            if ui.selectable_label(!self.oldest, "Newest").clicked() {
                self.oldest = false;
                self.select(self.folder.clone());
            }
            if ui.selectable_label(self.oldest, "Oldest").clicked() {
                self.oldest = true;
                self.select(self.folder.clone());
            }
            self.create(ui, db, None);
            if self.folder.is_some() && ui.button("Delete folder").clicked() {
                self.deleting = true;
            }
        });
        if self.deleting
            && let Some(name) = self.folder.clone()
        {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Delete “{name}”? Images will stay in Favorites."));
                if ui.button("Delete").clicked() {
                    let result = delete_folder(db, &name);
                    if result.is_ok() {
                        self.select(None);
                    }
                    self.changed(ui, result);
                }
                if ui.button("Cancel").clicked() {
                    self.deleting = false;
                }
            });
        }
        if self.cache.is_none()
            && let Err(e) = self.load(db)
        {
            ui.label(e.to_string());
            return;
        }
        if !self.error.is_empty() {
            ui.weak(&self.error);
        }
        if self.page > 0 || self.more {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(self.page > 0, Button::new("Previous"))
                    .clicked()
                {
                    self.page -= 1;
                    self.cache = None;
                }
                ui.label(format!("Page {}", self.page + 1));
                if ui.add_enabled(self.more, Button::new("Next")).clicked() {
                    self.page += 1;
                    self.cache = None;
                }
            });
        }
        let Some(posts) = &self.cache else {
            ui.ctx().request_repaint();
            return;
        };
        if posts.is_empty() {
            ui.label(if self.folder.is_some(){"Open an image and choose Folders to add it here."}else{"Choose Favorite image in a preview or the viewer. Bookmarks use the original source. Download images to keep offline copies."});
            return;
        }
        let filter = Filter {
            rating: rating.into(),
            ..Default::default()
        };
        let visible: Vec<_> = posts.iter().filter(|p| filter.accepts(p, s, db)).collect();
        if visible.len() != posts.len() {
            ui.weak("Some images are hidden by your Browse rating or blocklist.");
        }
        if !self.checked.is_empty() {
            self.checked
                .retain(|key| visible.iter().any(|p| p.key() == *key));
        }
        if !self.checked.is_empty() {
            let mut folder = None;
            ui.horizontal_wrapped(|ui| {
                folder =
                    Self::destination(ui, db, self.checked.len(), &mut self.draft, true).flatten();
                if ui.button("Clear selection").clicked() {
                    self.checked.clear();
                }
            });
            if let Some(folder) = folder {
                let result = save_many(
                    db,
                    visible
                        .iter()
                        .copied()
                        .filter(|p| self.checked.contains(&p.key())),
                    Some(&folder),
                );
                if result.is_ok() {
                    self.draft.clear();
                    self.select(Some(folder));
                }
                self.changed(ui, result);
                return;
            }
        }
        let cols = (ui.available_width() / 160.).floor().max(1.) as usize;
        ScrollArea::vertical()
            .id_salt(("favorites", &self.folder, self.page))
            .show(ui, |ui| {
                for (row, chunk) in visible.chunks(cols).enumerate() {
                    ui.horizontal(|ui| {
                        for (col, p) in chunk.iter().enumerate() {
                            ui.vertical(|ui| {
                                ui.set_width(150.);
                                let (rect, response) =
                                    ui.allocate_exact_size(vec2(150., 130.), Sense::click());
                                #[cfg(test)]
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(Id::new(("bookmark", row, col)), rect.center())
                                });
                                if ui.is_rect_visible(rect) {
                                    media.draw(ui, p, rect, false, true);
                                }
                                if response
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Open viewer")
                                    .clicked()
                                {
                                    viewer.open_refs(visible.iter().copied(), row * cols + col);
                                    ui.ctx().request_repaint();
                                }
                                let key = p.key();
                                let mut checked = self.checked.contains(&key);
                                if checked {
                                    ui.painter().rect_stroke(
                                        rect,
                                        2.,
                                        Stroke::new(2_f32, accent(ui)),
                                        StrokeKind::Inside,
                                    );
                                }
                                let check = ui
                                    .add(Checkbox::new(
                                        &mut checked,
                                        format!("{}  #{}", p.site, p.id),
                                    ))
                                    .on_hover_text("Select for folder");
                                #[cfg(test)]
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(Id::new(("check", row, col)), check.rect.center())
                                });
                                if check.changed() {
                                    if checked {
                                        self.checked.insert(key);
                                    } else {
                                        self.checked.remove(&key);
                                    }
                                }
                            });
                        }
                    });
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_survive_restart_and_private_fields_are_stripped() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let p = Post {
            site: "Fixture".into(),
            id: "7".into(),
            url: "https://example.org/p.jpg?key=private".into(),
            identity: serde_json::json!("private"),
            query: "private".into(),
            ..Default::default()
        };
        let db = open_profile(temp.path())?;
        for name in ["First", "First", "Second"] {
            save(&db, &p, Some(name))?;
        }
        drop(db);
        let db = open_profile(temp.path())?;
        assert_eq!(
            folders(&db, &p.key())?,
            [("First".into(), true), ("Second".into(), true)]
        );
        let json: String = db.query_row("SELECT post FROM image_favorites", [], |r| r.get(0))?;
        assert!(!json.contains("private"));
        let mut lib = Library::default();
        lib.select(Some("Second".into()));
        lib.load(&db)?;
        assert_eq!(lib.cache.as_ref().unwrap().len(), 1);
        delete_folder(&db, "Second")?;
        lib.load(&db)?;
        assert!(lib.cache.as_ref().unwrap().is_empty());
        lib.select(None);
        lib.load(&db)?;
        assert_eq!(lib.cache.as_ref().unwrap()[0].key(), p.key());
        remove(&db, &p.key())?;
        assert_eq!(folders(&db, &p.key())?, [("First".into(), false)]);
        Ok(())
    }
    #[test]
    fn paged_sorted_favorites_and_last_item_removal() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let db = open_profile(temp.path())?;
        for i in 0..=PAGE {
            save(
                &db,
                &Post {
                    id: i.to_string(),
                    site: "Test".into(),
                    ..Default::default()
                },
                None,
            )?;
        }
        let mut lib = Library::default();
        lib.load(&db)?;
        assert!(lib.more);
        assert_eq!(lib.cache.as_ref().unwrap().len(), PAGE);
        assert_eq!(lib.cache.as_ref().unwrap()[0].id, PAGE.to_string());
        lib.oldest = true;
        lib.load(&db)?;
        assert_eq!(lib.cache.as_ref().unwrap()[0].id, "0");
        lib.page = 1;
        lib.load(&db)?;
        assert!(!lib.more);
        remove(&db, &lib.cache.as_ref().unwrap()[0].key())?;
        lib.load(&db)?;
        assert_eq!(lib.page, 0);
        Ok(())
    }
}
