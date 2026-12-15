//! Library forms: picker, page switching, placed entries, inline editor and undo.

use std::cell::Cell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    Element, Event, HtmlButtonElement, HtmlElement, HtmlImageElement, HtmlInputElement, HtmlSelectElement,
    KeyboardEvent, MouseEvent,
};

use super::dom::*;
use super::{bind, invalidate, touch_session, Edit, Extra, Kind, Mode, Shared};
use crate::bundle::{self, FormEntry};

const FORM_TITLE_PREFIX: &str = "DDRF · ";

pub fn wire(app: &Shared) {
    bind(app, &el::<HtmlSelectElement>("formPicker"), "change", |app, _| {
        spawn_local(on_picker_change(app.clone()));
    });
    for button in children(&el::<HtmlElement>("tools")) {
        let mode = button.get_attribute("data-mode").unwrap_or_default();
        bind(app, &button, "click", move |app, _| choose_mode(app, &mode));
    }
    bind(app, &el::<HtmlInputElement>("magnify"), "input", |_, _| magnify_changed());
    bind(app, &el::<HtmlSelectElement>("ocrLine"), "change", |app, _| ocr_line_changed(app));
    bind(app, &el::<HtmlElement>("original"), "click", |app, e| on_original_click(app, e));
    bind(app, &el::<HtmlElement>("undoMark"), "click", |app, _| undo(app));
    bind(app, &el::<HtmlElement>("pageList"), "click", |app, e| on_page_list(app, e));
    bind(app, &el::<HtmlElement>("placed"), "click", |app, e| on_placed_click(app, e));
    bind(app, &el::<HtmlElement>("placed"), "keydown", |_, e| on_placed_key(e));
}

/// Fill the form picker and show the DDRF panel.
pub fn init_library(app: &Shared) {
    let picker = el::<HtmlSelectElement>("formPicker");
    clear(&picker);
    let (title, forms) = {
        let st = app.st.borrow();
        let forms = st.pack.as_ref().map(|p| p.forms.clone()).unwrap_or_default();
        (st.initial_title.clone(), forms)
    };
    picker.append_child(&option(&format!("{FORM_TITLE_PREFIX}{title}"), "")).ok();
    for form in forms {
        picker
            .append_child(&option(&format!("{} · {}", form.code, form.title), &form.code))
            .ok();
    }
    picker.set_value("");
    display_form(app);
}

/// Show the DDRF panel or a library form, and its page buttons.
pub fn display_form(app: &Shared) {
    let (title, default_help, pages) = {
        let st = app.st.borrow();
        let title = st
            .extra
            .as_ref()
            .map(|e| e.title.clone())
            .unwrap_or_else(|| st.initial_title.clone());
        (title, st.default_help.clone(), st.extra.as_ref().map(|e| e.doc.pages.len()))
    };
    let has_extra = pages.is_some();
    set_text("formTitle", &title);
    set_hidden("ddrfPanel", has_extra);
    set_hidden("placement", !has_extra);
    if let Some(heading) = query::<HtmlElement>("#signatureSection h2") {
        heading.set_text_content(Some(if has_extra {
            "Signature (optional)"
        } else {
            "Provider signature (optional)"
        }));
    }
    if let Some(help) = query::<HtmlElement>("#signatureSection small") {
        help.set_text_content(Some(if has_extra {
            "Draw or upload a signature. Select Signature and tap the correct line. Use Erase to remove a placed signature."
        } else {
            &default_help
        }));
    }
    let list = el::<HtmlElement>("pageList");
    clear(&list);
    match pages {
        None => remove_attr(&el::<HtmlElement>("backgroundPage"), "src"),
        Some(count) => {
            for index in 0..count {
                let button: HtmlButtonElement = make("button");
                button.set_text_content(Some(&format!("Page {} of {count}", index + 1)));
                set_attr(&button, "data-page", &index.to_string());
                list.append_child(&button).ok();
            }
        }
    }
}

/// Leave the library form and return to the DDRF panel.
pub fn close_library(app: &Shared) {
    {
        let mut st = app.st.borrow_mut();
        st.load_id += 1;
        st.extra = None;
    }
    remove_attr(&el::<HtmlElement>("work"), "inert");
    let picker = el::<HtmlSelectElement>("formPicker");
    clear(&picker);
    picker.set_disabled(false);
    set_text("loadState", "");
    remove_attr(&el::<HtmlElement>("backgroundPage"), "src");
    clear(&el::<HtmlElement>("pageList"));
}

async fn on_picker_change(app: Shared) {
    let picker = el::<HtmlSelectElement>("formPicker");
    let previous = app
        .st
        .borrow()
        .extra
        .as_ref()
        .map(|e| e.code.clone())
        .unwrap_or_default();
    let dirty = {
        let st = app.st.borrow();
        !st.edits.is_empty() || !st.values.is_empty() || st.signature.is_some() || !st.photo_urls.is_empty()
    };
    if dirty && !confirm("Switch forms and clear this draft? Save your PDF first if you need a copy.") {
        picker.set_value(&previous);
        return;
    }
    let code = picker.value();
    let entry = app
        .st
        .borrow()
        .pack
        .as_ref()
        .and_then(|p| p.forms.iter().find(|f| f.code == code).cloned());
    let id = {
        let mut st = app.st.borrow_mut();
        st.load_id += 1;
        st.load_id
    };
    picker.set_disabled(true);
    set_text("loadState", "Opening form…");
    set_attr(&el::<HtmlElement>("work"), "inert", "");
    touch_session(&app);

    let opened = match entry {
        None => Ok(None),
        Some(entry) => open_form(&entry).await.map(Some),
    };
    if app.st.borrow().load_id != id {
        return;
    }
    match opened {
        Ok(extra) => {
            app.st.borrow_mut().extra = extra;
            display_form(&app);
            super::clear_form(&app);
            set_text("loadState", "");
        }
        Err(()) => {
            picker.set_value(&previous);
            set_text("loadState", "Could not open the form. Check your connection and try again.");
        }
    }
    picker.set_disabled(false);
    remove_attr(&el::<HtmlElement>("work"), "inert");
}

async fn open_form(entry: &FormEntry) -> Result<Extra, ()> {
    let url = format!("forms/{}.bin?version={}", entry.code, js_sys::Date::now() as u64);
    let bytes = super::fetch_bytes(&url).await.ok_or(())?;
    let doc = bundle::open_form(entry, &bytes).map_err(|_| ())?;
    Ok(Extra {
        code: entry.code.clone(),
        title: entry.title.clone(),
        doc,
    })
}

pub fn switch_page(app: &Shared, index: usize) {
    let url = {
        let mut st = app.st.borrow_mut();
        st.sheet = index;
        st.extra
            .as_ref()
            .and_then(|e| e.doc.pages.get(index))
            .map(|page| super::png_url(&page.png))
    };
    if let Some(url) = url {
        el::<HtmlImageElement>("backgroundPage").set_src(&url);
    }
    for (n, button) in children(&el::<HtmlElement>("pageList")).iter().enumerate() {
        let pressed = if n == index { "true" } else { "false" };
        set_attr(button, "aria-pressed", pressed);
    }
    let scroll = el::<HtmlElement>("scrollPage");
    scroll.set_scroll_top(0);
    scroll.set_scroll_left(0);
    paint(app);
}

pub fn choose_mode(app: &Shared, name: &str) {
    let mode = Mode::parse(name).unwrap_or_default();
    app.st.borrow_mut().mode = mode;
    let _ = el::<HtmlElement>("original")
        .class_list()
        .toggle_with_force("textMode", mode == Mode::Text);
    for button in children(&el::<HtmlElement>("tools")) {
        let pressed = button.get_attribute("data-mode").as_deref() == Some(name);
        set_attr(&button, "aria-pressed", if pressed { "true" } else { "false" });
    }
    set_hidden("typing", mode != Mode::Text);
    set_text("placeHint", mode.hint());
}

fn magnify_changed() {
    let value = el::<HtmlInputElement>("magnify").value();
    set_text("scaleLabel", &format!("{value}%"));
    set_style(&el::<HtmlElement>("original"), "width", &format!("{value}%"));
}

fn ocr_line_changed(app: &Shared) {
    choose_mode(app, "text");
    set_text("placeHint", "Tap the form to insert the selected line.");
    center_into_view(&el::<HtmlElement>("original"));
}

/// List scanned lines in the picker. Used after a photo on a library form.
pub fn import_lines(_app: &Shared, text: &str) {
    let select = el::<HtmlSelectElement>("ocrLine");
    clear(&select);
    select
        .append_child(&option("Choose scanned text to place…", ""))
        .ok();
    for line in text.split('\n').filter(|line| !line.trim().is_empty()) {
        select.append_child(&option(line, line)).ok();
    }
    let hidden = select.length() < 2;
    set_hidden("ocrLine", hidden);
    set_text(
        "scan",
        if hidden {
            "No text found. Enter values manually."
        } else {
            "Select a line, tap the form and correct the text there."
        },
    );
}

pub fn paint(app: &Shared) {
    let (width, height, items) = {
        let st = app.st.borrow();
        let Some(extra) = st.extra.as_ref() else {
            return;
        };
        let Some(page) = extra.doc.pages.get(st.sheet) else {
            return;
        };
        let items: Vec<(usize, Edit)> = st
            .edits
            .iter()
            .enumerate()
            .filter(|(_, e)| e.page == st.sheet)
            .map(|(index, e)| (index, e.clone()))
            .collect();
        (page.w, page.h, items)
    };
    let placed = el::<HtmlElement>("placed");
    clear(&placed);
    for (index, edit) in &items {
        placed.append_child(&paint_entry(*index, edit, width, height)).ok();
    }
}

fn paint_entry(index: usize, edit: &Edit, width: f64, height: f64) -> HtmlElement {
    let node: HtmlElement = match &edit.kind {
        Kind::Image(url) => {
            let image: HtmlImageElement = make("img");
            image.set_src(url);
            image.set_alt("Signature");
            image.unchecked_into()
        }
        Kind::Text(text) => {
            let span: HtmlElement = make("span");
            span.set_text_content(Some(text));
            span
        }
        Kind::Check => {
            let span: HtmlElement = make("span");
            span.set_text_content(Some("X"));
            span
        }
    };
    set_style(&node, "left", &format!("{}%", 100.0 * edit.x / width));
    set_style(&node, "top", &format!("{}%", 100.0 * edit.y / height));
    set_style(&node, "width", &format!("{}%", 100.0 * edit.w / width));
    set_style(&node, "height", &format!("{}%", 100.0 * edit.h / height));
    set_style(&node, "font-size", &format!("{}cqw", 100.0 * edit.h / width));
    set_attr(&node, "data-index", &index.to_string());
    if matches!(edit.kind, Kind::Text(_)) {
        set_attr(&node, "class", "editable");
        let _ = node.set_tab_index(0);
        set_attr(&node, "role", "button");
    }
    node
}

/// Replace the placed entries and record one undo step.
pub fn change(app: &Shared, next: Vec<Edit>, repaint: bool) {
    {
        let mut st = app.st.borrow_mut();
        let snapshot = (st.edits.clone(), st.sheet);
        st.history.push(snapshot);
        if st.history.len() > 60 {
            st.history.remove(0);
        }
        st.edits = next;
        st.edit_version += 1;
    }
    el::<HtmlButtonElement>("undoMark").set_disabled(false);
    invalidate(app);
    if repaint {
        paint(app);
    }
}

fn undo(app: &Shared) {
    let restored = {
        let mut st = app.st.borrow_mut();
        let Some((items, page)) = st.history.pop() else {
            return;
        };
        st.edits = items;
        st.edit_version += 1;
        (page, st.history.is_empty())
    };
    el::<HtmlButtonElement>("undoMark").set_disabled(restored.1);
    invalidate(app);
    switch_page(app, restored.0);
}

/// Clear placed entries and reset the tools. Called by Clear form and sign in.
pub fn reset_placements(app: &Shared) {
    {
        let mut st = app.st.borrow_mut();
        st.edits.clear();
        st.history.clear();
        st.edit_version += 1;
    }
    el::<HtmlSelectElement>("textSize").set_value("10");
    clear(&el::<HtmlElement>("placed"));
    el::<HtmlButtonElement>("undoMark").set_disabled(true);
    el::<HtmlInputElement>("magnify").set_value("100");
    magnify_changed();
    let has_extra = app.st.borrow().extra.is_some();
    if has_extra {
        switch_page(app, 0);
        choose_mode(app, "text");
    }
}

fn on_original_click(app: &Shared, event: Event) {
    let Ok(mouse) = event.dyn_into::<MouseEvent>() else {
        return;
    };
    let (mode, sheet, page, signature) = {
        let st = app.st.borrow();
        let Some(extra) = st.extra.as_ref() else {
            return;
        };
        let Some(page) = extra.doc.pages.get(st.sheet) else {
            return;
        };
        (st.mode, st.sheet, (page.w, page.h), st.signature.clone())
    };
    if mode == Mode::Erase {
        return;
    }
    let (page_w, page_h) = page;
    let original = el::<HtmlElement>("original");
    let rect = original.get_bounding_client_rect();
    let x = (mouse.client_x() as f64 - rect.left()) * page_w / rect.width();
    let y = (mouse.client_y() as f64 - rect.top()) * page_h / rect.height();

    if mode == Mode::Text {
        let height: f64 = el::<HtmlSelectElement>("textSize").value().parse().unwrap_or(10.0);
        let picked = el::<HtmlSelectElement>("ocrLine");
        let text = picked.value();
        picked.set_value("");
        let item = Edit {
            page: sheet,
            x: x.min(page_w - 12.0),
            y: (y - height / 2.0).min(page_h - height).max(0.0),
            w: 0.0,
            h: height,
            kind: Kind::Text(text),
        };
        open_editor(app, item, None);
        return;
    }

    let entry = match mode {
        Mode::Sign => {
            let Some(signature) = signature else {
                center_into_view(&el::<HtmlElement>("signatureSection"));
                return;
            };
            Edit {
                page: sheet,
                x: x - 50.0,
                y: y - 25.0,
                w: 100.0,
                h: 25.0,
                kind: Kind::Image(signature),
            }
        }
        _ => Edit {
            page: sheet,
            x: x - 3.0,
            y: y - 4.0,
            w: 6.0,
            h: 8.0,
            kind: Kind::Check,
        },
    };
    if entry.x < 0.0 || entry.y < 0.0 || entry.x + entry.w > page_w || entry.y + entry.h > page_h {
        set_text("placeHint", "Entry exceeds the page. Move it inward or use smaller text.");
        return;
    }
    let mut next = app.st.borrow().edits.clone();
    next.push(entry);
    change(app, next, true);
    choose_mode(app, mode.name());
}

/// Inline text box on the page. Commits on blur, cancels on Escape.
pub fn open_editor(app: &Shared, item: Edit, existing: Option<(usize, HtmlElement)>) {
    let (page_w, page_h) = {
        let st = app.st.borrow();
        match st.extra.as_ref().and_then(|e| e.doc.pages.get(st.sheet)) {
            Some(page) => (page.w, page.h),
            None => return,
        }
    };
    let text = match &item.kind {
        Kind::Text(text) => text.clone(),
        _ => String::new(),
    };
    let input: HtmlInputElement = make("input");
    set_attr(&input, "type", "text");
    set_attr(&input, "autocomplete", "off");
    set_attr(&input, "spellcheck", "false");
    set_attr(&input, "id", "inlineText");
    set_attr(&input, "aria-label", "Type on form");
    input.set_value(&text);
    if let Some((_, old)) = &existing {
        old.set_hidden(true);
    }
    let limit = page_w - item.x;
    let height = item.h;
    {
        let node: &HtmlElement = input.as_ref();
        set_style(node, "left", &format!("{}%", 100.0 * item.x / page_w));
        set_style(node, "top", &format!("{}%", 100.0 * item.y / page_h));
        set_style(node, "height", &format!("{}%", 100.0 * item.h / page_h));
        set_style(node, "font-size", &format!("{}cqw", 100.0 * item.h / page_w));
    }

    let resize: Rc<dyn Fn()> = {
        let app = app.clone();
        let input = input.clone();
        Rc::new(move || {
            let width = app.measure_width(&input.value(), "100px Arial") * height / 100.0;
            let box_width = limit.min(45f64.max(width + 8.0));
            let node: &HtmlElement = input.as_ref();
            set_style(node, "width", &format!("{}%", 100.0 * box_width / page_w));
        })
    };

    let cancelled = Rc::new(Cell::new(false));
    let done = Rc::new(Cell::new(false));
    {
        let resize = resize.clone();
        listen(&input, "input", move |_| resize());
    }
    listen(&input, "click", |event| event.stop_propagation());
    {
        let cancelled = cancelled.clone();
        let target = input.clone();
        listen(&input, "keydown", move |event| {
            let Ok(key) = event.dyn_into::<KeyboardEvent>() else {
                return;
            };
            if key.is_composing() {
                return;
            }
            let name = key.key();
            if name == "Escape" || name == "Enter" {
                key.prevent_default();
                cancelled.set(name == "Escape");
                let _ = target.blur();
            }
        });
    }
    {
        let app = app.clone();
        let item = item.clone();
        let existing = existing.clone();
        let input_for_blur = input.clone();
        listen(&input, "blur", move |_| {
            if done.get() {
                return;
            }
            done.set(true);
            let typed = input_for_blur.value();
            input_for_blur.remove();
            if let Some((_, old)) = &existing {
                old.set_hidden(false);
            }
            commit_editor(&app, &item, existing.clone(), typed, cancelled.get());
        });
    }

    el::<HtmlElement>("placed").append_child(&input).ok();
    resize();
    let _ = input.focus();
    if existing.is_some() || !text.is_empty() {
        input.select();
    }
}

/// Save the inline text as a placed entry, or drop it when empty.
fn commit_editor(app: &Shared, item: &Edit, existing: Option<(usize, HtmlElement)>, typed: String, cancelled: bool) {
    let (page_w, page_h, sheet) = {
        let st = app.st.borrow();
        match st.extra.as_ref().and_then(|e| e.doc.pages.get(st.sheet)) {
            Some(page) => (page.w, page.h, st.sheet),
            None => return,
        }
    };
    let original_text = match &item.kind {
        Kind::Text(text) => text.clone(),
        _ => String::new(),
    };
    if cancelled || item.page != sheet || (existing.is_some() && typed == original_text) {
        return;
    }
    let blank = typed.trim().is_empty();
    if existing.is_none() && blank {
        return;
    }
    let limit = page_w - item.x;
    let width = app.measure_width(&typed, "100px Arial") * item.h / 100.0;
    let factor = (limit / if width == 0.0 { 1.0 } else { width }).min(1.0);
    let next = Edit {
        page: item.page,
        x: item.x,
        y: item.y,
        w: limit.min(width),
        h: item.h * factor,
        kind: Kind::Text(typed.clone()),
    };
    let mut items = app.st.borrow().edits.clone();
    if existing.is_some() {
        items.retain(|edit| edit != item);
    }
    if !blank {
        items.push(next.clone());
    }
    let index = items.len().saturating_sub(1);
    change(app, items, false);
    if let Some((_, old)) = existing {
        old.remove();
    }
    if !blank {
        el::<HtmlElement>("placed")
            .append_child(&paint_entry(index, &next, page_w, page_h))
            .ok();
    }
}

fn on_page_list(app: &Shared, event: Event) {
    let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
        return;
    };
    let Some(button) = target.closest("button[data-page]").ok().flatten() else {
        return;
    };
    if let Ok(index) = button.get_attribute("data-page").unwrap_or_default().parse::<usize>() {
        switch_page(app, index);
    }
}

fn on_placed_click(app: &Shared, event: Event) {
    let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
        return;
    };
    let Some(node) = target.closest("[data-index]").ok().flatten() else {
        return;
    };
    event.stop_propagation();
    let Ok(index) = node.get_attribute("data-index").unwrap_or_default().parse::<usize>() else {
        return;
    };
    let (mode, edit) = {
        let st = app.st.borrow();
        (st.mode, st.edits.get(index).cloned())
    };
    let Some(edit) = edit else {
        return;
    };
    if mode == Mode::Text && matches!(edit.kind, Kind::Text(_)) {
        let node: HtmlElement = node.unchecked_into();
        open_editor(app, edit, Some((index, node)));
        return;
    }
    if mode != Mode::Erase {
        set_text("placeHint", "Select Erase to remove this entry.");
        return;
    }
    let mut next = app.st.borrow().edits.clone();
    next.remove(index);
    change(app, next, true);
}

fn on_placed_key(event: Event) {
    let Ok(key) = event.dyn_into::<KeyboardEvent>() else {
        return;
    };
    if key.key() != "Enter" {
        return;
    }
    if let Some(target) = key.target().and_then(|t| t.dyn_into::<HtmlElement>().ok()) {
        if target.class_list().contains("editable") {
            target.click();
        }
    }
}
