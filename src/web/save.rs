//! PDF export: download, save to folder, and share. Guards match the former app.js.

use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{Blob, File, FilePropertyBag, HtmlAnchorElement, HtmlInputElement, Url};

use super::dom::*;
use super::{bind, Export, Kind, Shared};
use crate::pdf::{export_approved, fill_ddrf, Content, Placement};

const SHARE_UNAVAILABLE: &str = "Sharing unavailable. Use Save PDF and choose your Drive folder.";
const CANCELED: &str = "Export canceled. Your entries are unchanged.";

pub fn wire(app: &Shared) {
    set_hidden("saveAs", !has_save_picker());
    for target in ["save", "saveAs", "share"] {
        bind(app, &el::<web_sys::HtmlElement>(target), "click", move |app, _| {
            spawn_local(export(app.clone(), target));
        });
    }
}

fn has_save_picker() -> bool {
    Reflect::has(window().as_ref(), &"showSaveFilePicker".into()).unwrap_or(false)
}

fn reviewed() -> bool {
    el::<HtmlInputElement>("review").checked()
}

async fn export(app: Shared, target: &'static str) {
    let (token, version, revision, snapshot) = {
        let st = app.st.borrow();
        (st.serial, st.edit_version, st.revision, st.values.clone())
    };
    set_text("status", "Preparing PDF…");
    if let Err(error) = run_export(&app, target, token, version, revision, snapshot).await {
        if app.st.borrow().serial == token {
            set_text("status", &describe(&error));
        }
    }
}

async fn run_export(
    app: &Shared,
    target: &str,
    token: u64,
    version: u64,
    revision: u64,
    snapshot: std::collections::BTreeMap<String, crate::pdf::Value>,
) -> Result<(), JsValue> {
    if app.st.borrow().export.is_none() {
        let bytes = build_pdf(app).map_err(|message| JsValue::from_str(&message))?;
        let stale = {
            let st = app.st.borrow();
            st.edit_version != version
                || st.revision != revision
                || st.serial != token
                || st.values != snapshot
                || !reviewed()
        };
        if stale {
            return Ok(());
        }
        let name = match app.st.borrow().extra.as_ref() {
            Some(extra) => format!("{}.pdf", extra.code),
            None => "DDRF.pdf".to_string(),
        };
        app.st.borrow_mut().export = Some(Export { name, bytes });
    }
    let (name, bytes) = {
        let st = app.st.borrow();
        let export = st
            .export
            .as_ref()
            .ok_or_else(|| JsValue::from_str("Export is not ready. Try again."))?;
        (export.name.clone(), export.bytes.clone())
    };
    let file = pdf_file(&bytes, &name)?;
    match target {
        "share" => share(app, &file, token).await,
        "saveAs" => save_as(app, &file, token).await,
        _ => {
            download(&file)?;
            set_text("status", "Download requested. Check the saved PDF.");
            Ok(())
        }
    }
}

/// Build the PDF from the DDRF values or from the library placements.
fn build_pdf(app: &Shared) -> Result<Vec<u8>, String> {
    let st = app.st.borrow();
    if let Some(extra) = &st.extra {
        let items = st
            .edits
            .iter()
            .map(to_placement)
            .collect::<Result<Vec<Placement>, String>>()?;
        return export_approved(&extra.doc.pdf, &items);
    }
    let pack = st
        .pack
        .as_ref()
        .ok_or_else(|| "Please sign in.".to_string())?;
    let signature = match &st.signature {
        Some(url) => Some(super::data_url_bytes(url)?),
        None => None,
    };
    fill_ddrf(&pack.pdf, &st.fields, &st.values, signature.as_deref())
}

fn to_placement(edit: &super::Edit) -> Result<Placement, String> {
    let content = match &edit.kind {
        Kind::Text(text) => Content::Text(text.clone()),
        Kind::Check => Content::Text("X".to_string()),
        Kind::Image(url) => Content::Image(super::data_url_bytes(url)?),
    };
    Ok(Placement {
        page: edit.page,
        x: edit.x,
        y: edit.y,
        w: edit.w,
        h: edit.h,
        content,
    })
}

fn pdf_file(bytes: &[u8], name: &str) -> Result<File, JsValue> {
    let parts = Array::new();
    parts.push(&Uint8Array::from(bytes));
    let options = FilePropertyBag::new();
    options.set_type("application/pdf");
    File::new_with_u8_array_sequence_and_options(&parts, name, &options)
}

/// Save with a temporary object URL. The URL is revoked after 30 seconds.
fn download(file: &File) -> Result<(), JsValue> {
    let blob: &Blob = file.as_ref();
    let url = Url::create_object_url_with_blob(blob)?;
    let anchor: HtmlAnchorElement = make("a");
    anchor.set_href(&url);
    anchor.set_download(&file.name());
    anchor.click();
    let revoke = Closure::once_into_js(move || {
        let _ = Url::revoke_object_url(&url);
    });
    window().set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 30_000)?;
    Ok(())
}

async fn share(app: &Shared, file: &File, token: u64) -> Result<(), JsValue> {
    let navigator = window().navigator();
    let navigator_js: &JsValue = navigator.as_ref();
    let payload = Object::new();
    let files = Array::new();
    files.push(file);
    Reflect::set(&payload, &"files".into(), &files)?;

    let can_share = Reflect::get(navigator_js, &"canShare".into())?
        .dyn_into::<Function>()
        .ok()
        .map(|f| f.call1(navigator_js, &payload))
        .transpose()?
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    if !can_share {
        return Err(JsValue::from_str(SHARE_UNAVAILABLE));
    }
    let share_fn = Reflect::get(navigator_js, &"share".into())?.dyn_into::<Function>()?;
    let promise = share_fn.call1(navigator_js, &payload)?.dyn_into::<Promise>()?;
    JsFuture::from(promise).await?;
    if app.st.borrow().serial == token {
        set_text("status", "Check the destination to confirm delivery.");
    }
    Ok(())
}

/// Save to a folder the user picks. Available where `showSaveFilePicker` exists.
async fn save_as(app: &Shared, file: &File, token: u64) -> Result<(), JsValue> {
    let window = window();
    let window_js: &JsValue = window.as_ref();
    let picker = Reflect::get(window_js, &"showSaveFilePicker".into())?.dyn_into::<Function>()?;

    let accept = Object::new();
    let extensions = Array::new();
    extensions.push(&JsValue::from_str(".pdf"));
    Reflect::set(&accept, &"application/pdf".into(), &extensions)?;
    let kind = Object::new();
    Reflect::set(&kind, &"description".into(), &"PDF document".into())?;
    Reflect::set(&kind, &"accept".into(), &accept)?;
    let kinds = Array::new();
    kinds.push(&kind);
    let options = Object::new();
    Reflect::set(&options, &"suggestedName".into(), &file.name().into())?;
    Reflect::set(&options, &"types".into(), &kinds)?;

    let handle = JsFuture::from(picker.call1(window_js, &options)?.dyn_into::<Promise>()?).await?;
    let (serial, has_export) = {
        let st = app.st.borrow();
        (st.serial, st.export.is_some())
    };
    if serial != token || !has_export || !reviewed() {
        return Ok(());
    }

    let create = Reflect::get(&handle, &"createWritable".into())?.dyn_into::<Function>()?;
    let writer = JsFuture::from(create.call0(&handle)?.dyn_into::<Promise>()?).await?;
    let write = Reflect::get(&writer, &"write".into())?.dyn_into::<Function>()?;
    JsFuture::from(write.call1(&writer, file)?.dyn_into::<Promise>()?).await?;
    let close = Reflect::get(&writer, &"close".into())?.dyn_into::<Function>()?;
    JsFuture::from(close.call0(&writer)?.dyn_into::<Promise>()?).await?;
    set_text(
        "status",
        "PDF saved. Check Drive sync if you selected a synced folder.",
    );
    Ok(())
}

/// User-facing text for an export error. A user cancel gets its own message.
fn describe(error: &JsValue) -> String {
    if let Some(message) = error.as_string() {
        return message;
    }
    let name = Reflect::get(error, &"name".into())
        .ok()
        .and_then(|value| value.as_string())
        .unwrap_or_default();
    if name == "AbortError" {
        return CANCELED.to_string();
    }
    Reflect::get(error, &"message".into())
        .ok()
        .and_then(|value| value.as_string())
        .unwrap_or_else(|| "Export failed.".to_string())
}
