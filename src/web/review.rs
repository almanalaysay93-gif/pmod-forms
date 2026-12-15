//! DDRF review panel: sections, typed entries, guided preview, photo suggestions.

use std::collections::BTreeMap;

use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    Blob, Event, HtmlButtonElement, HtmlElement, HtmlImageElement, HtmlInputElement, HtmlSelectElement,
    KeyboardEvent, ScrollIntoViewOptions, ScrollLogicalPosition, Url,
};

use super::dom::*;
use super::{bind, invalidate, place, touch_session, update, Group, Shared, State};
use crate::bundle::Field;
use crate::ocr;
use crate::pdf::Value;

const PHOTO_LIMIT: f64 = 12.0 * 1024.0 * 1024.0;
const READ_LIMIT: f64 = 2000.0;
const READER_MISSING: &str = "Photo reading is unavailable. Enter details manually.";
const READER_FAILED: &str = "Photo reading failed. Enter details manually.";
const MAX_PHOTOS: usize = 10;
const SCAN_HINT: &str = "Maximum 12 MB each, 10 photos. New photos join the list. Entries stay in the form.";

pub fn wire(app: &Shared) {
    reset_zoom();
    bind(app, &el::<HtmlInputElement>("review"), "change", |app, _| update(app));
    bind(app, &el::<HtmlElement>("jump"), "click", |app, _| jump(app));
    bind(app, &el::<HtmlElement>("prev"), "click", |app, _| step(app, -1));
    bind(app, &el::<HtmlElement>("next"), "click", |app, _| step(app, 1));
    bind(app, &el::<HtmlElement>("preview"), "click", |app, _| {
        let (current, preview) = {
            let st = app.st.borrow();
            (st.current, st.preview)
        };
        show(app, current, !preview);
    });
    bind(app, &el::<HtmlSelectElement>("sections"), "change", |app, _| {
        let index = el::<HtmlSelectElement>("sections").value().parse::<usize>().unwrap_or(0);
        show(app, index, false);
    });
    for (page, button) in children(&el::<HtmlElement>("pages")).into_iter().enumerate() {
        bind(app, &button, "click", move |app, _| {
            let (index, preview) = {
                let st = app.st.borrow();
                (st.groups.iter().position(|g| g.page == page), st.preview)
            };
            if let Some(index) = index {
                show(app, index, preview);
            }
        });
    }
    bind(app, &el::<HtmlElement>("remove"), "click", |app, _| remove_photo(app));
    bind(app, &el::<HtmlElement>("zoom"), "click", |_, _| {
        let large = el::<HtmlElement>("photo").class_list().toggle("large").unwrap_or(false);
        set_text("zoom", if large { "Fit photo" } else { "Zoom photo" });
    });
    bind(app, &el::<HtmlElement>("capture"), "click", |_, _| el::<HtmlElement>("camera").click());
    bind(app, &el::<HtmlElement>("browse"), "click", |_, _| el::<HtmlElement>("upload").click());
    bind(app, &el::<HtmlInputElement>("upload"), "change", |app, _| on_photos(app, el("upload")));
    bind(app, &el::<HtmlInputElement>("camera"), "change", |app, _| on_photos(app, el("camera")));
    bind(app, &el::<HtmlInputElement>("ddrfZoom"), "input", |_, _| zoom_changed());
    bind(app, &el::<HtmlElement>("entries"), "input", |app, e| on_field_event(app, e, false));
    bind(app, &el::<HtmlElement>("marks"), "input", |app, e| on_field_event(app, e, true));
    bind(app, &el::<HtmlElement>("marks"), "keydown", |_, e| {
        let Ok(key) = e.dyn_into::<KeyboardEvent>() else { return };
        if key.key() != "Enter" || key.is_composing() {
            return;
        }
        if let Some(target) = key.target().and_then(|t| t.dyn_into::<HtmlElement>().ok()) {
            let _ = target.blur();
        }
    });
}

/// Section label with the suggestion count, as the former `show` built it.
pub fn section_label(st: &State, group: &Group) -> String {
    let count = group
        .items
        .iter()
        .filter(|&&index| st.suggested.contains(&st.fields[index].id))
        .count();
    if count == 0 {
        group.title.clone()
    } else {
        format!("{} • {count} suggestions", group.title)
    }
}

/// Start the sheet at 200% on phones so the text reads without zooming.
pub fn reset_zoom() {
    let narrow = window()
        .inner_width()
        .ok()
        .and_then(|width| width.as_f64())
        .is_some_and(|width| width <= 850.0);
    el::<HtmlInputElement>("ddrfZoom").set_value(if narrow { "200" } else { "100" });
    zoom_changed();
}

pub fn zoom_changed() {
    let value = el::<HtmlInputElement>("ddrfZoom").value();
    set_text("ddrfScale", &format!("{value}%"));
    set_style(&el::<HtmlElement>("sheet"), "width", &format!("{value}%"));
}

fn step(app: &Shared, delta: isize) {
    let current = app.st.borrow().current as isize;
    show(app, (current + delta).max(0) as usize, false);
    let _ = el::<HtmlSelectElement>("sections").focus();
    el::<HtmlElement>("pages").scroll_into_view();
}

/// Draw one section. Preview mode places fields on the page image.
pub fn show(app: &Shared, index: usize, as_preview: bool) {
    let group = {
        let mut st = app.st.borrow_mut();
        if index >= st.groups.len() {
            return;
        }
        st.current = index;
        st.preview = as_preview;
        st.groups[index].clone()
    };
    let preview = as_preview;

    let buttons = children(&el::<HtmlElement>("pages"));
    for (n, button) in buttons.iter().enumerate() {
        let pressed = if n == group.page { "true" } else { "false" };
        set_attr(button, "aria-pressed", pressed);
    }

    let select = el::<HtmlSelectElement>("sections");
    clear(&select);
    {
        let st = app.st.borrow();
        for (i, g) in st.groups.iter().enumerate().filter(|(_, g)| g.page == group.page) {
            select.append_child(&option(&section_label(&st, g), &i.to_string())).ok();
        }
    }
    select.set_value(&index.to_string());

    let last = app.st.borrow().groups.len() - 1;
    el::<HtmlButtonElement>("prev").set_disabled(index == 0);
    el::<HtmlButtonElement>("next").set_disabled(index == last);
    set_hidden("entries", preview);
    set_hidden("sheet", !preview);
    set_text("preview", if preview { "Guided fields" } else { "Type on form" });
    set_hidden("sections", preview);
    set_hidden("sectionLabel", preview);
    if let Some(nav) = el::<HtmlElement>("prev").parent_element() {
        if preview {
            set_attr(&nav, "hidden", "");
        } else {
            remove_attr(&nav, "hidden");
        }
    }
    set_hidden("paperScale", !preview);
    set_hidden("paperFrame", !preview);
    set_text(
        "hint",
        if preview {
            "Tap a highlighted field to type or tick a box. Zoom in for small fields."
        } else {
            "Check highlighted suggestions. Leave unknown fields blank."
        },
    );

    let entries = el::<HtmlElement>("entries");
    let marks = el::<HtmlElement>("marks");
    clear(&entries);
    clear(&marks);

    let (rows, signed, paper) = {
        let st = app.st.borrow();
        let indices: Vec<usize> = if preview {
            st.fields
                .iter()
                .enumerate()
                .filter(|(_, f)| f.page == group.page)
                .map(|(index, _)| index)
                .collect()
        } else {
            group.items.clone()
        };
        let rows: Vec<(Field, Option<Value>, bool)> = indices
            .into_iter()
            .map(|index| {
                let field = st.fields[index].clone();
                let value = st.values.get(&field.id).cloned();
                let suggested = st.suggested.contains(&field.id);
                (field, value, suggested)
            })
            .collect();
        (rows, st.signature.is_some(), st.paper.get(group.page).cloned())
    };

    if preview {
        if signed && group.page == 2 {
            preview_signature(app);
        }
        if let Some(url) = paper {
            el::<HtmlImageElement>("paper").set_src(&url);
        }
    }

    let mut culture: Option<HtmlElement> = None;
    for (field, value, suggested) in rows {
        let optional = !preview && group.title == "Other diagnostic tests" && field.id.starts_with("blood_culture_");
        if optional && culture.is_none() {
            let details = build_culture();
            entries.append_child(&details).ok();
            culture = Some(details);
        }

        let input: HtmlInputElement = make("input");
        set_attr(&input, "type", &field.kind);
        set_attr(&input, "autocomplete", "off");
        set_attr(&input, "spellcheck", "false");
        set_attr(&input, "data-id", &field.id);
        if field.is_checkbox() {
            input.set_checked(matches!(value, Some(Value::Check(true))));
        } else if let Some(Value::Text(text)) = &value {
            input.set_value(text);
        }

        if preview {
            set_attr(&input, "class", "onPaper");
            set_attr(&input, "aria-label", &field.label);
            set_attr(&input, "title", &field.label);
            let node: &HtmlElement = input.as_ref();
            set_style(node, "left", &format!("{}%", field.x / 5.954));
            set_style(node, "top", &format!("{}%", field.y / 8.42));
            set_style(node, "width", &format!("{}%", field.w / 5.954));
            set_style(node, "height", &format!("{}%", field.h / 8.42));
            if suggested {
                let _ = input.class_list().add_1("unverified");
            }
            marks.append_child(&input).ok();
            fit_field(app, &input, &field);
            continue;
        }

        let label: HtmlElement = make("label");
        if field.is_checkbox() {
            set_attr(&label, "class", "check");
            label.append_child(&input).ok();
            label.append_child(&text(&field.label)).ok();
        } else {
            label.append_child(&text(&field.label)).ok();
            label.append_child(&input).ok();
        }
        if suggested {
            let _ = label.class_list().add_1("suggested");
        }
        if optional {
            if value.is_some() {
                if let Some(details) = &culture {
                    set_attr(details, "open", "");
                }
            }
            if let Some(details) = &culture {
                details.append_child(&label).ok();
            }
        } else {
            entries.append_child(&label).ok();
        }
    }
}

fn build_culture() -> HtmlElement {
    let details: HtmlElement = make("details");
    set_attr(&details, "class", "culture");
    let summary: HtmlElement = make("summary");
    summary.set_text_content(Some("Blood culture (optional)"));
    let note: HtmlElement = make("small");
    note.set_text_content(Some(
        "These entries also appear in Cultural studies on page 3. Enter the shared dates and times there.",
    ));
    details.append_child(&summary).ok();
    details.append_child(&note).ok();
    details
}

/// Font size of a guided field. Same rule as the former `fitField`.
pub fn fit_field(app: &Shared, input: &HtmlInputElement, field: &Field) {
    if field.is_checkbox() {
        return;
    }
    let width = app.measure_width(&input.value(), "100px Arial") / 100.0;
    let width = if width == 0.0 { 1.0 } else { width };
    let size = 4f64.max(10f64.min(field.h / 1.38).min(field.w / width));
    let node: &HtmlElement = input.as_ref();
    set_style(node, "font-size", &format!("{}cqw", size / 5.954));
}

fn on_field_event(app: &Shared, event: Event, preview: bool) {
    let Some(input) = event.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) else {
        return;
    };
    if input.get_attribute("data-id").is_some() {
        on_field_input(app, &input, preview);
    }
}

/// Mutually exclusive choices. Ticking one clears the others.
fn exclusive_for(fields: &[Field], id: &str) -> Vec<String> {
    let owned = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<String>>();
    let mut groups = vec![
        owned(&["icu", "er", "ward"]),
        owned(&["male", "female"]),
        owned(&["single", "married", "separated", "widow", "co_habitation"]),
        fields
            .iter()
            .filter(|f| f.id.starts_with("abo_"))
            .map(|f| f.id.clone())
            .collect(),
    ];
    if let Some(base) = id.strip_suffix("_yes").or_else(|| id.strip_suffix("_no")) {
        groups.push(vec![format!("{base}_yes"), format!("{base}_no")]);
    }
    groups
        .into_iter()
        .find(|group| group.iter().any(|item| item == id))
        .unwrap_or_default()
}

fn on_field_input(app: &Shared, input: &HtmlInputElement, preview: bool) {
    let Some(id) = input.get_attribute("data-id") else {
        return;
    };
    let field = app.st.borrow().fields.iter().find(|f| f.id == id).cloned();
    let Some(field) = field else {
        return;
    };
    if field.is_checkbox() && input.checked() {
        let others: Vec<String> = {
            let st = app.st.borrow();
            exclusive_for(&st.fields, &field.id)
                .into_iter()
                .filter(|other| *other != field.id)
                .collect()
        };
        let container = el::<HtmlElement>(if preview { "marks" } else { "entries" });
        for other in others {
            app.st.borrow_mut().values.remove(&other);
            let selector = format!("[data-id=\"{other}\"]");
            if let Some(node) = container.query_selector(&selector).ok().flatten() {
                if let Ok(box_) = node.dyn_into::<HtmlInputElement>() {
                    box_.set_checked(false);
                }
            }
        }
    }

    let value = if field.is_checkbox() {
        input.checked().then_some(Value::Check(true))
    } else {
        let text = input.value();
        (!text.is_empty()).then_some(Value::Text(text))
    };
    {
        let mut st = app.st.borrow_mut();
        match value {
            Some(value) => {
                st.values.insert(field.id.clone(), value);
            }
            None => {
                st.values.remove(&field.id);
            }
        }
        st.suggested.remove(&field.id);
    }

    if preview {
        let _ = input.class_list().remove_1("unverified");
        fit_field(app, input, &field);
        invalidate(app);
        return;
    }
    if let Some(label) = input.closest("label").ok().flatten() {
        let _ = label.class_list().remove_1("suggested");
    }
    refresh_section_option(app);
    invalidate(app);
}

/// Update the visible section option after suggestions change.
pub fn refresh_section_option(app: &Shared) {
    let text = {
        let st = app.st.borrow();
        st.groups.get(st.current).map(|g| section_label(&st, g))
    };
    let Some(text) = text else {
        return;
    };
    let select = el::<HtmlSelectElement>("sections");
    let index = select.selected_index();
    if index >= 0 {
        if let Some(option) = select.children().item(index as u32) {
            option.set_text_content(Some(&text));
        }
    }
}

/// Jump to the next highlighted suggestion.
fn jump(app: &Shared) {
    let (list, last) = {
        let st = app.st.borrow();
        let list: Vec<usize> = st
            .fields
            .iter()
            .enumerate()
            .filter(|(_, f)| st.suggested.contains(&f.id))
            .map(|(index, _)| index)
            .collect();
        (list, st.last_suggestion.clone())
    };
    if list.is_empty() {
        return;
    }
    let position = {
        let st = app.st.borrow();
        last.and_then(|id| list.iter().position(|&index| st.fields[index].id == id))
    };
    let next = position.map_or(0, |p| (p + 1) % list.len());
    let field_index = list[next];
    let group_index = {
        let mut st = app.st.borrow_mut();
        st.last_suggestion = Some(st.fields[field_index].id.clone());
        st.groups.iter().position(|g| g.items.contains(&field_index))
    };
    let Some(group_index) = group_index else {
        return;
    };
    show(app, group_index, false);
    let position = {
        let st = app.st.borrow();
        st.groups[st.current].items.iter().position(|&index| index == field_index)
    };
    let Some(position) = position else {
        return;
    };
    let inputs = el::<HtmlElement>("entries").query_selector_all("input").ok();
    let Some(input) = inputs.and_then(|list| list.item(position as u32)) else {
        return;
    };
    if let Ok(node) = input.dyn_into::<HtmlElement>() {
        let _ = node.focus();
        let options = ScrollIntoViewOptions::new();
        options.set_block(ScrollLogicalPosition::Center);
        node.scroll_into_view_with_scroll_into_view_options(&options);
    }
}

/// Show the signature image and caption on page 3 in preview mode.
fn preview_signature(app: &Shared) {
    let Some(signature) = app.st.borrow().signature.clone() else {
        return;
    };
    let marks = el::<HtmlElement>("marks");
    let image: HtmlImageElement = make("img");
    image.set_src(&signature);
    image.set_alt("Provider signature");
    let node: &HtmlElement = image.as_ref();
    set_style(node, "position", "absolute");
    set_style(node, "left", "6.21%");
    set_style(node, "top", "89.67%");
    set_style(node, "width", "30.23%");
    set_style(node, "height", "5.34%");
    let caption: HtmlElement = make("span");
    caption.set_text_content(Some("Provider signature"));
    set_style(&caption, "left", "6.21%");
    set_style(&caption, "top", "95.4%");
    set_style(&caption, "font-size", "1.4cqw");
    marks.append_child(&image).ok();
    marks.append_child(&caption).ok();
}

/// Clear every photo, its thumbnails and its status. Stale reads compare against `serial`.
pub fn remove_photo(app: &Shared) {
    let urls = {
        let mut st = app.st.borrow_mut();
        st.serial += 1;
        st.reading = 0;
        st.read_text.clear();
        std::mem::take(&mut st.photo_urls)
    };
    for url in urls {
        let _ = Url::revoke_object_url(&url);
    }
    let photo = el::<HtmlElement>("photo");
    remove_attr(&photo, "src");
    let _ = photo.class_list().remove_1("large");
    set_text("zoom", "Zoom photo");
    set_text("raw", "");
    clear(&el::<HtmlElement>("thumbs"));
    clear(&el::<HtmlElement>("ocrLine"));
    set_hidden("ocrLine", true);
    set_hidden("source", true);
    set_hidden("remove", true);
    set_text("scan", SCAN_HINT);
    update(app);
}

/// Add the chosen photos to the list, then read each one in turn.
fn on_photos(app: &Shared, input: HtmlInputElement) {
    let files: Vec<web_sys::File> = input
        .files()
        .map(|list| (0..list.length()).filter_map(|index| list.get(index)).collect())
        .unwrap_or_default();
    input.set_value("");
    if files.is_empty() {
        return;
    }
    if app.st.borrow().photo_urls.len() + files.len() > MAX_PHOTOS {
        set_text("scan", &format!("Up to {MAX_PHOTOS} photos per form. Remove some first."));
        return;
    }
    if files.iter().any(|file| file.size() > PHOTO_LIMIT) {
        set_text("scan", "Choose photos under 12 MB.");
        return;
    }
    let mut urls: Vec<String> = Vec::with_capacity(files.len());
    for file in &files {
        let blob: &Blob = file.as_ref();
        let Ok(url) = Url::create_object_url_with_blob(blob) else {
            for url in &urls {
                let _ = Url::revoke_object_url(url);
            }
            set_text("scan", "Use clear JPEG or PNG photos.");
            return;
        };
        urls.push(url);
    }
    let token = {
        let mut st = app.st.borrow_mut();
        st.reading += files.len();
        st.photo_urls.extend(urls.iter().cloned());
        st.serial
    };
    el::<HtmlImageElement>("photo").set_src(&urls[0]);
    set_hidden("source", false);
    set_hidden("remove", false);
    render_thumbs(app);
    invalidate(app);
    set_text("scan", "Reading printed text…");
    spawn_local(read_photos(app.clone(), files, token));
}

/// Rebuild the thumbnail strip. A tap shows that photo in the preview.
fn render_thumbs(app: &Shared) {
    let urls = app.st.borrow().photo_urls.clone();
    let strip = el::<HtmlElement>("thumbs");
    clear(&strip);
    for (index, url) in urls.into_iter().enumerate() {
        let button: HtmlElement = make("button");
        set_attr(&button, "type", "button");
        set_attr(&button, "aria-label", &format!("Show photo {}", index + 1));
        let image: HtmlImageElement = make("img");
        image.set_src(&url);
        image.set_alt("");
        button.append_child(&image).ok();
        listen(&button, "click", move |_| el::<HtmlImageElement>("photo").set_src(&url));
        strip.append_child(&button).ok();
    }
}

async fn read_photos(app: Shared, files: Vec<web_sys::File>, token: u64) {
    touch_session(&app);
    let pack = app.st.borrow().pack.clone();
    let extra = app.st.borrow().extra.is_some();
    let mut added = 0;
    let mut failure: Option<String> = None;
    for file in files {
        if app.st.borrow().serial != token {
            return;
        }
        let outcome = match &pack {
            Some(pack) => {
                let blob: &Blob = file.as_ref();
                scan_photo(blob, pack).await
            }
            None => Err("Please sign in.".to_string()),
        };
        if app.st.borrow().serial != token {
            return;
        }
        match outcome {
            Ok((text, values)) => {
                if !text.is_empty() {
                    let mut st = app.st.borrow_mut();
                    if !st.read_text.is_empty() {
                        st.read_text.push('\n');
                    }
                    st.read_text.push_str(&text);
                }
                if !extra {
                    added += apply_suggestions(&app, &values);
                }
            }
            Err(message) => failure = Some(message),
        }
        {
            let mut st = app.st.borrow_mut();
            st.reading = st.reading.saturating_sub(1);
        }
        update(&app);
    }
    if app.st.borrow().serial != token {
        return;
    }
    invalidate(&app);
    let read_text = app.st.borrow().read_text.clone();
    let shown = if read_text.is_empty() {
        "No printed text found."
    } else {
        read_text.as_str()
    };
    set_text("raw", shown);
    if extra {
        place::import_lines(&app, &read_text);
        return;
    }
    let status = match (added, failure) {
        (0, Some(message)) => message,
        (0, None) => "No new matches. Compare the photos and enter details manually.".to_string(),
        (count, None) => format!("{count} suggestions added. Check each highlighted entry."),
        (count, Some(_)) => format!("{count} suggestions added. Some photos could not be read."),
    };
    set_text("scan", &status);
}

/// Read printed text with the offline Tesseract reader, then match lines to fields.
/// The photo is scaled to at most `READ_LIMIT` pixels on its longest side.
async fn scan_photo(blob: &Blob, pack: &crate::bundle::Pack) -> Result<(String, BTreeMap<String, String>), String> {
    use js_sys::{Function, Promise, Reflect};
    use wasm_bindgen::JsValue;
    use wasm_bindgen_futures::JsFuture;
    use web_sys::ImageBitmap;

    let unreadable = || "Use a clear JPEG or PNG photo.".to_string();
    let promise = window().create_image_bitmap_with_blob(blob).map_err(|_| unreadable())?;
    let bitmap: ImageBitmap = JsFuture::from(promise)
        .await
        .map_err(|_| unreadable())?
        .dyn_into()
        .map_err(|_| unreadable())?;

    let (iw, ih) = (bitmap.width() as f64, bitmap.height() as f64);
    let scale = (READ_LIMIT / iw.max(ih)).min(1.0);
    let width = (iw * scale).round().max(1.0);
    let height = (ih * scale).round().max(1.0);

    let canvas: web_sys::HtmlCanvasElement = make("canvas");
    canvas.set_width(width as u32);
    canvas.set_height(height as u32);
    let context = context_2d(&canvas);
    context.set_fill_style_str("white");
    context.fill_rect(0.0, 0.0, width, height);
    context
        .draw_image_with_image_bitmap_and_dw_and_dh(&bitmap, 0.0, 0.0, width, height)
        .map_err(|_| unreadable())?;
    bitmap.close();

    let window = window();
    let window_js: &JsValue = window.as_ref();
    let read = Reflect::get(window_js, &"pmodReadText".into())
        .ok()
        .and_then(|value| value.dyn_into::<Function>().ok())
        .ok_or_else(|| READER_MISSING.to_string())?;
    let pending: Promise = read
        .call1(&JsValue::NULL, &canvas)
        .map_err(|_| READER_FAILED.to_string())?
        .dyn_into()
        .map_err(|_| READER_FAILED.to_string())?;
    let text = JsFuture::from(pending)
        .await
        .map_err(|_| READER_FAILED.to_string())?
        .as_string()
        .unwrap_or_default();

    let lines: Vec<String> = text
        .lines()
        .map(ocr::clean_line)
        .filter(|line| !line.is_empty())
        .collect();
    let values = ocr::match_lines(&lines, &pack.fields, &pack.aliases);
    Ok((lines.join("\n"), values))
}

/// Add matched values as highlighted suggestions. Existing entries stay.
fn apply_suggestions(app: &Shared, found: &BTreeMap<String, String>) -> usize {
    let fields = app.st.borrow().fields.clone();
    let mut added: Vec<String> = Vec::new();
    {
        let mut st = app.st.borrow_mut();
        for field in &fields {
            if field.is_checkbox() || st.values.contains_key(&field.id) {
                continue;
            }
            let Some(candidate) = found.get(&field.id) else {
                continue;
            };
            st.values.insert(field.id.clone(), Value::Text(candidate.clone()));
            st.suggested.insert(field.id.clone());
            added.push(field.id.clone());
        }
    }
    if added.is_empty() {
        return 0;
    }
    let (first, preview) = {
        let st = app.st.borrow();
        let index = st.fields.iter().position(|f| f.id == added[0]);
        (index, st.preview)
    };
    let group = first.and_then(|index| app.st.borrow().groups.iter().position(|g| g.items.contains(&index)));
    if let Some(group) = group {
        show(app, group, preview);
    }
    added.len()
}
