use super::*;
const TEAL: Color32 = Color32::from_rgb(68, 197, 181);
const GRAPHITE: Color32 = Color32::from_rgb(23, 26, 28);
const SLATE: Color32 = Color32::from_rgb(32, 37, 39);

fn harbor(v: &mut Visuals) {
    let rgb = Color32::from_rgb;
    v.panel_fill = GRAPHITE;
    v.window_fill = SLATE;
    v.extreme_bg_color = rgb(14, 17, 18);
    v.faint_bg_color = rgb(29, 33, 35);
    v.window_stroke = Stroke::new(1_f32, rgb(63, 72, 75));
    v.hyperlink_color = TEAL;
    v.selection.bg_fill = rgb(39, 72, 70);
    v.selection.stroke = Stroke::new(1_f32, TEAL);
    v.weak_text_color = Some(rgb(172, 185, 188));
    for (w, fill, border, text) in [
        (
            &mut v.widgets.noninteractive,
            SLATE,
            rgb(53, 61, 64),
            rgb(226, 232, 233),
        ),
        (
            &mut v.widgets.inactive,
            rgb(40, 46, 48),
            rgb(66, 75, 77),
            rgb(222, 230, 231),
        ),
        (
            &mut v.widgets.hovered,
            rgb(53, 62, 64),
            rgb(106, 128, 129),
            Color32::WHITE,
        ),
        (&mut v.widgets.active, rgb(40, 77, 73), TEAL, Color32::WHITE),
        (
            &mut v.widgets.open,
            rgb(49, 61, 63),
            rgb(89, 111, 113),
            Color32::WHITE,
        ),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1_f32, border);
        w.fg_stroke = Stroke::new(1.5_f32, text);
    }
}

pub fn accent(ui: &Ui) -> Color32 {
    if ui.visuals().selection.stroke.color == TEAL {
        TEAL
    } else {
        Color32::from_gray(if ui.visuals().dark_mode { 226 } else { 38 })
    }
}
pub fn shell(ui: &Ui) -> Color32 {
    if accent(ui) == TEAL {
        SLATE
    } else {
        Color32::from_gray(if ui.visuals().dark_mode { 16 } else { 242 })
    }
}
pub fn primary(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        Button::new(
            RichText::new(text)
                .strong()
                .color(if ui.visuals().dark_mode {
                    Color32::BLACK
                } else {
                    Color32::WHITE
                }),
        )
        .fill(accent(ui))
        .min_size(if text == "Search" {
            vec2(80., 38.)
        } else {
            vec2(78., 32.)
        })
        .corner_radius(3),
    )
}
fn nav(ui: &mut Ui, name: &str, id: usize, current: &mut usize) {
    let active = *current == id;
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, active, name));
    let p = ui.painter();
    let fg = if accent(ui) == TEAL {
        ui.visuals().text_color()
    } else {
        accent(ui)
    };
    if active || response.hovered() || response.has_focus() {
        p.rect_filled(
            r,
            1.,
            if active {
                ui.visuals().selection.bg_fill
            } else {
                ui.visuals().widgets.hovered.weak_bg_fill
            },
        );
    }
    if active || response.has_focus() {
        p.rect_filled(Rect::from_min_size(r.min, vec2(2., 32.)), 0., accent(ui));
    }
    let at = r.left_center() + vec2(11., -8.);
    let st = Stroke::new(1.45_f32, fg);
    let line = |points: &[(f32, f32)]| {
        p.add(Shape::line(
            points.iter().map(|&(x, y)| at + vec2(x, y)).collect(),
            st,
        ));
    };
    match id {
        0 => {
            for x in [0., 9.] {
                for y in [0., 9.] {
                    p.rect_stroke(
                        Rect::from_min_size(at + vec2(x, y), vec2(6., 6.)),
                        0.,
                        st,
                        StrokeKind::Middle,
                    );
                }
            }
        }
        2 => {
            line(&[(0., 5.), (8., 1.), (16., 5.), (8., 9.), (0., 5.)]);
            for y in [8., 11.] {
                line(&[(0., y), (8., y + 4.), (16., y)])
            }
        }
        6 => line(&[
            (8., 0.),
            (10., 6.),
            (16., 8.),
            (10., 10.),
            (8., 16.),
            (6., 10.),
            (0., 8.),
            (6., 6.),
            (8., 0.),
        ]),
        4 => line(&[
            (8., 0.),
            (10.5, 5.),
            (16., 6.),
            (12., 10.),
            (13., 16.),
            (8., 13.),
            (3., 16.),
            (4., 10.),
            (0., 6.),
            (5.5, 5.),
            (8., 0.),
        ]),
        1 => {
            line(&[(8., 0.), (8., 11.)]);
            line(&[(3., 6.), (8., 11.), (13., 6.)]);
            line(&[(0., 12.), (0., 16.), (16., 16.), (16., 12.)])
        }
        5 => {
            for y in [3., 8., 13.] {
                line(&[(0., y), (if y == 13. { 10. } else { 16. }, y)])
            }
        }
        _ => {
            for (x, y) in [(4., 4.), (12., 12.)] {
                line(&[(0., y), (16., y)]);
                line(&[(x, y - 3.), (x, y + 3.)])
            }
        }
    }
    if r.width() < 90. {
        response.clone().on_hover_text(name);
    } else {
        p.text(
            r.left_center() + vec2(40., 0.),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(14.),
            fg,
        );
    }
    if response.clicked() {
        *current = id
    }
}
impl App {
    pub fn theme_choices(&mut self, ui: &mut Ui) {
        for (theme, name) in [
            (Appearance::Harbor, "Harbor"),
            (Appearance::Obsidian, "Obsidian"),
            (Appearance::Light, "Light"),
        ] {
            if ui
                .selectable_value(&mut self.s.appearance, theme, name)
                .changed()
            {
                self.theme(ui.ctx());
                self.dirty = true;
                ui.ctx().request_repaint();
            }
        }
    }
    pub fn theme(&self, ctx: &Context) {
        let mut v = if self.s.appearance == Appearance::Light {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        if self.s.appearance != Appearance::Light {
            let gray = Color32::from_gray;
            v.panel_fill = gray(9);
            v.window_fill = gray(19);
            v.extreme_bg_color = gray(5);
            v.faint_bg_color = gray(21);
            v.window_stroke = Stroke::new(1_f32, gray(54));
            v.hyperlink_color = gray(228);
            v.selection.bg_fill = gray(51);
            v.selection.stroke = Stroke::new(1_f32, gray(236));
            v.weak_text_color = Some(gray(178));
            for (w, fill, border, text) in [
                (&mut v.widgets.noninteractive, 17, 48, 226),
                (&mut v.widgets.inactive, 27, 54, 224),
                (&mut v.widgets.hovered, 46, 108, 248),
                (&mut v.widgets.active, 58, 198, 255),
                (&mut v.widgets.open, 45, 94, 240),
            ] {
                w.bg_fill = gray(fill);
                w.weak_bg_fill = gray(fill);
                w.bg_stroke = Stroke::new(1_f32, gray(border));
                w.fg_stroke = Stroke::new(1.5_f32, gray(text));
                w.corner_radius = CornerRadius::same(3);
                w.expansion = 0.;
            }
            v.window_corner_radius = CornerRadius::same(4);
            v.menu_corner_radius = CornerRadius::same(3);
        }
        if self.s.appearance == Appearance::Harbor {
            harbor(&mut v);
        }
        ctx.set_visuals(v)
    }
    pub fn close_tab(&mut self, i: usize) {
        let closed = self.tabs.remove(i);
        if !closed.gallery_tab
            && closed.reverse.is_none()
            && !closed.has_browser()
            && !closed.term.is_empty()
            && closed.term.len() <= 2048
            && closed.filter.text.len() <= 1024
        {
            self.closed_searches.truncate(7);
            self.closed_searches
                .push_front((closed.term, closed.filter));
        }
        if self.tabs.is_empty() {
            self.media.clear_search_cache();
            self.tabs.push(Tab::default())
        }
        self.tab = self
            .tab
            .saturating_sub(usize::from(i < self.tab))
            .min(self.tabs.len() - 1);
    }
    pub fn menu(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let mut reopen =
            ui.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::T));
        let mut new_tab = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::T));
        let mut close = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::W));
        let mut pick = None;
        self.focus_search |= ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::L));
        let paste_image =
            ui.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::B));
        if paste_image && let Err(e) = self.reverse.paste() {
            self.status = e.to_string();
        }
        MenuBar::new().ui(ui,|ui|{
        let (rect,_)=ui.allocate_exact_size(vec2(26.,26.),Sense::hover());
        self.icons.paint(ui,"__framebird__",rect);
        ui.strong(RichText::new("Framebird").size(16.));ui.add_space(15.);
        ui.menu_button("File",|ui|{
            new_tab|=ui.button("New tab     Ctrl+T").clicked();
            close|=ui.button("Close tab   Ctrl+W").clicked();
            reopen|=ui.add_enabled(!self.closed_searches.is_empty(),Button::new("Reopen search    Ctrl+Shift+T")).clicked();
            if close||new_tab||reopen{ui.close()}
            if ui.button("Open download folder").clicked(){
                if let Err(e)=std::fs::create_dir_all(&self.s.folder).and_then(|_|open::that(&self.s.folder)){self.status=e.to_string()}
                ui.close();
            }
            if ui.button("Exit").clicked(){ctx.send_viewport_cmd(ViewportCommand::Close)}
        });
        ui.menu_button("Edit",|ui|{
            if ui.button("Select page").clicked(){let t=&mut self.tabs[self.tab];t.selected.extend(t.current_range());self.view=0;ui.close()}
            if ui.button("Clear selection").clicked(){self.tabs[self.tab].clear_selection();ui.close()}
            if ui.button("Settings").clicked(){self.view=3;ui.close()}
        });
        ui.menu_button("View",|ui|{
            for (id,name) in [(0,"Browse"),(6,"For You"),(4,"Favorites"),(1,"Downloads"),(5,"Log"),(2,"Sources")]{
                if ui.selectable_value(&mut self.view,id,name).clicked(){ui.close()}
            }
            ui.separator();
            self.dirty|=ui.checkbox(&mut self.s.infinite_scroll,"Infinite scrolling").changed();
            self.dirty|=ui.checkbox(&mut self.s.hover_zoom,"Hover zoom").changed();
            self.dirty|=ui.checkbox(&mut self.s.fill_tiles,"Fill thumbnails").on_hover_text("Crop edges in the gallery only").changed();
            ui.menu_button("Theme",|ui|self.theme_choices(ui));
        });
        ui.menu_button("Search",|ui|{
            if ui.button("Search by image from file…").clicked(){ui.close();self.reverse.choose()}
            if ui.button("Search clipboard image    Ctrl+Shift+B").clicked(){
                ui.close();
                if let Err(e)=self.reverse.paste(){self.status=e.to_string()}
            }
            let t=&self.tabs[self.tab];
            if let Some(p)=t.preview.or_else(||t.selected.iter().min().copied()).and_then(|i|t.posts.get(i))
                && ui.button("Search by selected image").clicked(){
                self.reverse.input=Some(reverse::Input::Item(Box::new(p.clone())));ui.close()
            }
            if ui.button("Focus search    Ctrl+L").clicked(){self.focus_search=true;ui.close()}
            ui.menu_button("Recent searches",|ui|{
                if self.s.recent.is_empty(){ui.weak("No recent searches");}
                for q in &self.s.recent{if ui.button(q).clicked(){pick=Some(q.clone());ui.close()}}
                if !self.s.recent.is_empty()&&ui.button("Clear history").clicked(){self.s.recent.clear();self.dirty=true;ui.close()}
            });
            ui.menu_button("Saved searches",|ui|{
                if self.s.favorites.is_empty(){ui.weak("Star a search to save it");}
                for q in &self.s.favorites{if ui.button(q).clicked(){pick=Some(q.clone());ui.close()}}
            });
        });
        ui.menu_button("Tools",|ui|{
            if ui.button("Manage sources").clicked(){self.view=2;ui.close()}
            if ui.button("Retry previews").clicked(){self.media.retry();self.view=0;ui.close()}
            if ui.button("Auto-download by tag").clicked(){self.view=0;self.filters_open=true;ui.close()}
        });
        ui.menu_button("Help",|ui|{
            ui.strong(concat!("Framebird ",env!("CARGO_PKG_VERSION")));
            ui.label("Ctrl+L    Focus search\nCtrl+T    New tab\nCtrl+W   Close tab\nCtrl+Shift+B    Search clipboard image\nTab        Complete a tag\nSpace    Preview selection\nLeft / Right    Navigate preview\nEsc        Close preview");
            ui.label("Click to select. Right-click to preview.");
        });
    });
        if close {
            self.close_tab(self.tab);
            self.view = 0
        }
        if reopen && let Some((query, filter)) = self.closed_searches.pop_front() {
            self.tabs.push(Tab {
                query,
                filter,
                ..Default::default()
            });
            self.tab = self.tabs.len() - 1;
            self.view = 0;
            self.search(&ctx, 1);
        } else if new_tab {
            self.tabs.push(Tab::default());
            self.tab = self.tabs.len() - 1;
            self.focus_search = true
        }
        if self.focus_search {
            self.view = 0
        }
        if let Some(q) = pick {
            self.tabs[self.tab].query = q;
            self.search(&ctx, 1)
        }
    }
    pub fn sidebar(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 4.;
        if ui
            .add_sized(
                [ui.available_width(), 26.],
                Button::new(if self.s.compact_nav {
                    "»"
                } else {
                    "«   Collapse sidebar"
                })
                .frame(false),
            )
            .on_hover_text("Toggle sidebar")
            .clicked()
        {
            self.s.compact_nav = !self.s.compact_nav;
            self.dirty = true;
        }
        for (i, name) in [
            (0, "Browse"),
            (6, "For You"),
            (4, "Favorites"),
            (1, "Downloads"),
            (5, "Log"),
        ] {
            nav(ui, name, i, &mut self.view)
        }
        if self.s.compact_nav {
            ui.separator();
            nav(ui, "Manage sources", 2, &mut self.view);
            nav(ui, "Settings", 3, &mut self.view);
            return;
        }
        ui.add_space(5.);
        ui.separator();
        ui.horizontal(|ui| {
            ui.weak(RichText::new("SOURCES").size(12.).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("Manage").clicked() {
                    self.view = 2
                }
            });
        });
        ui.add_sized(
            [ui.available_width(), 28.],
            TextEdit::singleline(&mut self.source_filter).hint_text("Find a source"),
        );
        ui.add_space(3.);
        let height = (ui.available_height() - 86.).max(42.);
        ScrollArea::vertical()
            .id_salt("sources")
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for board in &mut self.s.boards {
                    if !matches_board(board, &self.source_filter) {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        ui.set_min_height(26.);
                        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                        self.icons.show(ui, &board.name);
                        self.health.indicator(ui, board);
                        self.dirty |= ui
                            .checkbox(&mut board.enabled, &board.name)
                            .on_hover_text(&board.base)
                            .changed();
                    });
                }
            });
        if ui
            .add(Button::new(format!("All {} sources", self.s.boards.len())).frame(false))
            .clicked()
        {
            self.view = 2
        }
        ui.separator();
        nav(ui, "Settings", 3, &mut self.view);
    }
}
