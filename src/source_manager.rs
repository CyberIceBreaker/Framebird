use super::*;
impl App {
    pub(super) fn remove_source(&mut self, base: &str) {
        let Some(i) = self.s.boards.iter().position(|b| b.base == base) else {
            return;
        };
        let mut b = self.s.boards.remove(i);
        b.enabled = false;
        self.failed.remove(&b.name);
        self.health.forget(&b.name);
        self.source_status.remove(&b.name);
        for t in &mut self.tabs {
            t.stream.boards.retain(|x| x.base != base);
            t.stream.positions.remove(&b.name);
            t.stream.cursors.remove(&b.name);
            t.stream.fingerprints.remove(&b.name);
        }
        self.waiting.retain(|job| {
            if job.board.base != base {
                return true;
            }
            if job.generation != 0
                && let Some(t) = self
                    .tabs
                    .iter_mut()
                    .find(|t| t.generation == job.generation)
            {
                t.pending = t.pending.saturating_sub(1);
                t.stream.busy.remove(&b.name);
            }
            false
        });
        self.status = format!("{} removed. Restore it from Manage.", b.name);
        self.s.removed_boards.push(b);
        self.dirty = true;
    }
    pub(super) fn restore_source(&mut self, index: usize, ctx: &Context) {
        let b = &self.s.removed_boards[index];
        if self
            .s
            .boards
            .iter()
            .any(|x| x.name == b.name || x.base == b.base)
        {
            self.status = "Source already exists".into();
            return;
        }
        let b = self.s.removed_boards.remove(index);
        self.status = format!("{} restored. Enable it to search.", b.name);
        self.s.boards.push(b);
        self.icons.load(ctx, &self.s.boards);
        self.source_filter.clear();
        self.only_failed = false;
        self.dirty = true;
    }
    pub(super) fn confirm_delete(&mut self, ctx: &Context) {
        let Some(board) = &self.delete_source else {
            return;
        };
        let mut confirm = false;
        let mut cancel = false;
        let modal=Modal::new(Id::new("delete-source")).show(ctx,|ui|{
            ui.set_max_width(360.);
            ui.heading(format!("Delete {}?",board.name));
            ui.label("Remove this source from searches and the sidebar. You can restore it in Manage. Saved credentials and downloads stay untouched.");
            ui.horizontal(|ui|{
                cancel=ui.button("Cancel").clicked();
                confirm=ui.button("Delete source").clicked();
            });
        });
        if confirm {
            let base = board.base.clone();
            self.remove_source(&base);
        }
        if confirm || cancel || modal.should_close() {
            self.delete_source = None;
        }
    }
    pub(super) fn sources(&mut self, ui: &mut Ui) {
        let mut to_check = vec![];
        ui.heading("Sources");
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.source_filter)
                    .hint_text("Find a source")
                    .desired_width(200.),
            );
            if !self.source_filter.is_empty() && ui.small_button("Clear").clicked() {
                self.source_filter.clear();
            }
            ui.checkbox(&mut self.only_failed, "Failed only");
            ui.menu_button("Selection", |ui| {
                for (title, enabled) in [("Enable visible", true), ("Disable visible", false)] {
                    if ui.button(title).clicked() {
                        for b in &mut self.s.boards {
                            if matches_board(b, &self.source_filter)
                                && (!self.only_failed || self.failed.contains(&b.name))
                            {
                                b.enabled = enabled;
                            }
                        }
                        self.dirty = true;
                        ui.close();
                    }
                }
                if ui.button("Clear selection").clicked() {
                    for b in &mut self.s.boards {
                        b.enabled = false;
                    }
                    self.dirty = true;
                    ui.close();
                }
            });
            ui.menu_button("Health checks", |ui| {
                ui.add(TextEdit::singleline(&mut self.test_tags).hint_text("Optional test tags"));

                if ui
                    .add_enabled(!self.failed.is_empty(), Button::new("Retry failed"))
                    .clicked()
                {
                    ui.close();
                    to_check.extend(
                        self.s
                            .boards
                            .iter()
                            .filter(|b| self.failed.contains(&b.name))
                            .cloned(),
                    );
                }
                if ui
                    .button("Check all")
                    .on_hover_text(
                        "Test each source and one available preview, including disabled sources",
                    )
                    .clicked()
                {
                    ui.close();
                    to_check.extend(self.s.boards.iter().cloned());
                }
                if ui.button("Check selected").clicked() {
                    ui.close();
                    to_check.extend(self.s.boards.iter().filter(|b| b.enabled).cloned())
                }
                if ui
                    .add_enabled(!self.failed.is_empty(), Button::new("Deselect failed"))
                    .clicked()
                {
                    for b in &mut self.s.boards {
                        if self.failed.contains(&b.name) {
                            b.enabled = false
                        }
                    }
                    self.dirty = true;
                }
            });
            if !self.s.removed_boards.is_empty() {
                let mut restore = None;
                ui.menu_button(format!("Restore ({})", self.s.removed_boards.len()), |ui| {
                    ScrollArea::vertical().max_height(260.).show(ui, |ui| {
                        for (i, b) in self.s.removed_boards.iter().enumerate() {
                            if ui.button(&b.name).on_hover_text(&b.base).clicked() {
                                restore = Some(i);
                                ui.close();
                            }
                        }
                    });
                });
                if let Some(i) = restore {
                    self.restore_source(i, ui.ctx());
                }
            }
        });
        ui.collapsing("Add custom source", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.custom_url).hint_text("https://board.example"),
                );
                ComboBox::from_id_salt("format")
                    .selected_text(&self.custom_kind)
                    .show_ui(ui, |ui| {
                        for (kind, title) in [
                            ("dan", "Danbooru"),
                            ("dapi", "Gelbooru DAPI"),
                            ("moe", "Moebooru"),
                            ("e", "e621 format"),
                        ] {
                            ui.selectable_value(&mut self.custom_kind, kind.into(), title);
                        }
                        for kind in adapters::model_names() {
                            ui.selectable_value(&mut self.custom_kind, kind.into(), kind);
                        }
                    });
                if ui.button("Add source").clicked() {
                    match Board::custom(&self.custom_url, &self.custom_kind) {
                        Ok(b)
                            if self
                                .s
                                .boards
                                .iter()
                                .any(|x| x.base == b.base || x.name == b.name) =>
                        {
                            self.status = "Source already exists".into()
                        }
                        Ok(b) => {
                            self.s.removed_boards.retain(|x| x.base != b.base);
                            self.s.boards.push(b);
                            self.icons.load(ui.ctx(), &self.s.boards);
                            self.dirty = true;
                            self.custom_url.clear();
                            self.status = "Source added".into()
                        }
                        Err(e) => self.status = e.to_string(),
                    }
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            let testing = self
                .source_status
                .values()
                .filter(|v| v.as_str() == "Testing...")
                .count();
            ui.weak(format!(
                "{} selected   /   {testing} testing   /   {} failed",
                self.s.boards.iter().filter(|b| b.enabled).count(),
                self.failed.len()
            ));
        });
        ui.separator();
        ScrollArea::vertical()
            .id_salt("source-manager")
            .show(ui, |ui| {
                for board in &mut self.s.boards {
                    if (self.only_failed && !self.failed.contains(&board.name))
                        || !matches_board(board, &self.source_filter)
                    {
                        continue;
                    }
                    ui.push_id(board.base.clone(), |ui| {
                        ui.horizontal(|ui| {
                            self.icons.show(ui, &board.name);
                            self.health.indicator(ui, board);
                            ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                            self.dirty |= ui
                                .add_sized(
                                    [185., 26.],
                                    Checkbox::new(&mut board.enabled, &board.name),
                                )
                                .on_hover_text(format!(
                                    "{}  ·  {}\n{}",
                                    board.base,
                                    board.kind,
                                    board.hint()
                                ))
                                .changed();
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.menu_button("More", |ui| {
                                    ui.weak(&board.kind);
                                    if ui.button("Account").clicked() {
                                        self.editing = Some(board.clone());
                                        self.account = Default::default();
                                        ui.close();
                                    }
                                    if ui.button("Visit site").clicked() {
                                        if let Err(e) = open::that(&board.base) {
                                            self.status = e.to_string()
                                        }
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("Delete").clicked() {
                                        self.delete_source = Some(board.clone());
                                        ui.close();
                                    }
                                });
                                if ui.button("Test").clicked() {
                                    to_check.push(board.clone());
                                }
                                if self
                                    .source_status
                                    .get(&board.name)
                                    .is_some_and(|s| s == "Testing...")
                                {
                                    ui.spinner();
                                } else if let Some(msg) = self.health.label(&board.name) {
                                    ui.add(Label::new(&msg).truncate()).on_hover_text(msg);
                                } else {
                                    ui.weak("Not checked");
                                }
                            });
                        });
                        ui.separator();
                    });
                }
            });
        if self.s.boards.iter().any(|b| self.health.cooling(&b.name)) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(1));
        }
        for b in to_check {
            if self.health.cooling(&b.name) {
                continue;
            }
            if self
                .source_status
                .get(&b.name)
                .is_some_and(|v| v == "Testing...")
            {
                continue;
            }
            self.source_status
                .insert(b.name.clone(), "Testing...".into());
            self.waiting.push_back(PendingSearch {
                generation: 0,
                board: b,
                query: self.test_tags.clone(),
                page: 1,
                limit: 2,
            });
        }
        self.dispatch(ui.ctx());
    }
    pub(super) fn account_window(&mut self, ctx: &Context) {
        let Some(b) = self.editing.clone() else {
            return;
        };
        let mut show = true;
        let mut close = false;
        Window::new(format!("{} account",b.name)).open(&mut show).collapsible(false).default_width(430.).show(ctx,|ui|{
            ui.strong(&b.base);ui.label(b.hint());
            ui.weak(if cfg!(windows){"Credentials are saved per site in Windows Credential Manager. Saving replaces the previous entry."}else{"Credentials use your desktop Secret Service keyring. Unlock it to save an account."});
            ui.label("Username or user ID");ui.text_edit_singleline(&mut self.account.user);
            ui.label("API key");ui.add(TextEdit::singleline(&mut self.account.key).password(true));
            ui.label("Bearer token (instead of a key)");ui.add(TextEdit::singleline(&mut self.account.token).password(true));
            ui.horizontal(|ui|{
                if primary(ui,"Save").clicked(){match b.save_account(&self.account){Ok(())=>{self.status="Account saved. Run Test to check access.".into();close=true},Err(e)=>self.status=e.to_string()}}
                if ui.button("Forget saved account").clicked(){match b.forget(){Ok(())=>{self.status="Saved account removed".into();close=true},Err(e)=>self.status=e.to_string()}}
                if ui.button("Cancel").clicked(){close=true}
            });
        });
        if !show || close {
            self.editing = None;
            self.account = Default::default()
        }
    }
}
