use super::*;
use egui::text::{CCursor, CCursorRange};

#[derive(Clone, Copy)]
enum Action {
    Remove(usize),
    Toggle(usize),
}

fn change(query: &mut String, action: Action) {
    let mut words: Vec<_> = query.split_whitespace().map(str::to_owned).collect();
    match action {
        Action::Remove(i) => {
            words.remove(i);
        }
        Action::Toggle(i) => {
            let word = &mut words[i];
            if word.starts_with('-') {
                word.remove(0);
            } else {
                *word = format!("-{}", word.trim_start_matches('~'));
            }
        }
    }
    *query = words.join(" ");
    if !query.is_empty() {
        query.push(' ');
    }
}

pub fn combine(query: &mut String, tag: &str, exclude: bool) {
    let mut words: Vec<_> = query
        .split_whitespace()
        .filter(|s| !s.trim_start_matches(['-', '~']).eq_ignore_ascii_case(tag))
        .collect();
    let token = if exclude {
        format!("-{tag}")
    } else {
        tag.to_owned()
    };
    words.push(&token);
    *query = words.join(" ");
}

fn cursor(ctx: &Context, id: Id, query: &str, select: bool) {
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    let end = CCursor::new(query.chars().count());
    state.cursor.set_char_range(Some(if select {
        CCursorRange::two(CCursor::new(0), end)
    } else {
        CCursorRange::one(end)
    }));
    state.store(ctx, id);
}

fn bubble(
    ui: &mut Ui,
    word: &str,
    i: usize,
    limit: f32,
    suggestions: &suggest::Suggestions,
) -> Option<Action> {
    let dark = ui.visuals().dark_mode;
    let (kind, category) = suggestions.style(word, dark);
    let color = match (word.starts_with('-'), dark) {
        (true, true) => Color32::from_rgb(255, 163, 145),
        (true, false) => Color32::from_rgb(153, 52, 33),
        (false, _) => category,
    };
    let width = ui
        .painter()
        .layout_no_wrap(word.to_owned(), FontId::proportional(14.), color)
        .size()
        .x;
    let (rect, r) = ui.allocate_exact_size(vec2((width + 39.).min(limit), 34.), Sense::click());
    let r = r
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!(
            "{kind}  ·  {word}  ·  Click to toggle exclusion. × removes. Ctrl+L edits the full query."
        ));
    let pen = ui.painter();
    pen.rect_filled(
        rect,
        14.,
        color.gamma_multiply(if r.hovered() { 0.24 } else { 0.14 }),
    );
    pen.rect_stroke(
        rect,
        14.,
        (1., color.gamma_multiply(0.48)),
        StrokeKind::Inside,
    );
    let mut text = rect;
    text.max.x -= 25.;
    pen.with_clip_rect(text).text(
        rect.left_center() + vec2(10., 0.),
        Align2::LEFT_CENTER,
        word,
        FontId::proportional(14.),
        color,
    );
    pen.text(
        rect.right_center() - vec2(13., 0.),
        Align2::CENTER_CENTER,
        "×",
        FontId::proportional(17.),
        color,
    );
    if r.middle_clicked()
        || r.clicked()
            && r.interact_pointer_pos()
                .is_some_and(|p| p.x >= rect.right() - 24.)
    {
        Some(Action::Remove(i))
    } else if r.clicked() {
        Some(Action::Toggle(i))
    } else {
        None
    }
}

pub fn field(
    ui: &mut Ui,
    t: &mut Tab,
    suggestions: &mut suggest::Suggestions,
    tab: usize,
    focus: bool,
) -> Response {
    let id = ui.make_persistent_id(("tag search", tab));
    let focused = ui.memory(|m| m.has_focus(id));
    let select = focus || focused && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A));
    if select {
        t.plain = !t.query.is_empty();
        cursor(ui.ctx(), id, &t.query, true);
    }
    let cut = if t.plain {
        0
    } else if t.query == t.term {
        t.query.len()
    } else {
        t.query
            .get(..t.chip_end)
            .filter(|p| p.ends_with(' '))
            .map_or(0, str::len)
    };
    t.chip_end = cut;
    let (prefix, suffix) = t.query.split_at(cut);
    let mut draft = suffix.to_string();
    let mut action = None;
    let mut width = ui.available_width() - 275.;
    let mut words = prefix.split_whitespace().enumerate().peekable();
    while let Some((i, word)) = words.next() {
        let remaining = width - 108. - if words.peek().is_some() { 60. } else { 0. };
        let x = ui.cursor().left();
        if remaining < 78. {
            let hidden = prefix.split_whitespace().count() - i;
            ui.menu_button(format!("+{hidden}"), |ui| {
                ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                    for (j, w) in prefix.split_whitespace().enumerate().skip(i) {
                        if let Some(a) = bubble(ui, w, j, 230., suggestions) {
                            action = Some(a);
                            ui.close();
                        }
                    }
                });
            });
            width -= ui.cursor().left() - x;
            break;
        }
        if let Some(a) = bubble(ui, word, i, remaining.min(172.), suggestions) {
            action = Some(a);
        }
        width -= ui.cursor().left() - x;
    }
    if !prefix.trim().is_empty()
        && draft.is_empty()
        && focused
        && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace))
    {
        action = Some(Action::Remove(
            prefix.split_whitespace().count().saturating_sub(1),
        ));
    }
    let results = (t.generation != 0 || !t.term.is_empty() || !t.posts.is_empty())
        .then_some(t.posts.as_slice());
    let (edit, completed) = suggestions.edit(ui, &mut draft, tab, prefix, width.max(72.), results);
    if focus {
        edit.request_focus();
    }
    if let Some(a) = action {
        let mut updated = prefix.to_string();
        change(&mut updated, a);
        t.chip_end = updated.len();
        updated.push_str(&draft);
        t.query = updated;
        edit.request_focus();
        ui.ctx().request_repaint();
    } else if draft != suffix {
        let mut next = prefix.to_owned();
        if !next.is_empty() && !next.ends_with(char::is_whitespace) && !draft.is_empty() {
            next.push(' ');
        }
        t.chip_end = next.len();
        next.push_str(&draft);
        if completed {
            t.chip_end = next.len();
            t.plain = false;
        }
        t.query = next;
    }
    if edit.lost_focus() || t.query.is_empty() {
        t.plain = false;
    }
    edit
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combining_tags_replaces_opposites_and_keeps_other_terms() {
        let mut q = "sky rain -mountain".to_string();
        combine(&mut q, "mountain", false);
        combine(&mut q, "rain", true);
        assert_eq!(q, "sky mountain -rain");
        combine(&mut q, "rain", true);
        assert_eq!(q, "sky mountain -rain");
        change(&mut q, Action::Toggle(2));
        assert_eq!(q, "sky mountain rain ");
        change(&mut q, Action::Remove(1));
        assert_eq!(q, "sky rain ");
    }
}
