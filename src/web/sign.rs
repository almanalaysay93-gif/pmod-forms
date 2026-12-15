//! Provider signature pad: draw, upload, and the status line.

use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{
    Blob, Event, HtmlButtonElement, HtmlCanvasElement, HtmlElement, HtmlInputElement, ImageBitmap, PointerEvent,
};

use super::dom::*;
use super::{bind, invalidate, Shared};

const SIGNATURE_LIMIT: f64 = 8.0 * 1024.0 * 1024.0;

pub fn wire(app: &Shared) {
    let pad = el::<HtmlCanvasElement>("signaturePad");
    bind(app, &pad, "pointerdown", |app, e| pointer_down(app, e));
    bind(app, &pad, "pointermove", |app, e| pointer_move(app, e));
    bind(app, &pad, "lostpointercapture", |app, e| pointer_end(app, e));
    bind(app, &el::<HtmlButtonElement>("clearSignature"), "click", |app, _| reset_signature(app));
    bind(app, &el::<HtmlButtonElement>("uploadSignature"), "click", |_, _| {
        el::<HtmlElement>("signatureFile").click();
    });
    bind(app, &el::<HtmlInputElement>("signatureFile"), "change", |app, _| on_signature_file(app));
}

fn pointer(event: Event) -> Option<PointerEvent> {
    event.dyn_into::<PointerEvent>().ok()
}

/// Pad coordinates of a pointer event. Scales for the CSS size of the canvas.
fn point(pad: &HtmlCanvasElement, event: &PointerEvent) -> (f64, f64) {
    let rect = pad.get_bounding_client_rect();
    (
        (event.client_x() as f64 - rect.left()) * pad.width() as f64 / rect.width(),
        (event.client_y() as f64 - rect.top()) * pad.height() as f64 / rect.height(),
    )
}

fn pointer_down(app: &Shared, event: Event) {
    let Some(event) = pointer(event) else {
        return;
    };
    if event.button() != 0 || app.st.borrow().stroke.is_some() {
        return;
    }
    let pad = el::<HtmlCanvasElement>("signaturePad");
    let _ = pad.set_pointer_capture(event.pointer_id());
    app.st.borrow_mut().stroke = Some(event.pointer_id());
    let context = context_2d(&pad);
    let (x, y) = point(&pad, &event);
    context.begin_path();
    context.move_to(x, y);
    context.set_line_width(4.0);
    context.set_line_cap("round");
    context.set_line_join("round");
    context.set_stroke_style_str("#123362");
    app.st.borrow_mut().revision += 1;
    invalidate(app);
}

fn pointer_move(app: &Shared, event: Event) {
    let Some(event) = pointer(event) else {
        return;
    };
    if app.st.borrow().stroke != Some(event.pointer_id()) {
        return;
    }
    let pad = el::<HtmlCanvasElement>("signaturePad");
    let context = context_2d(&pad);
    let (x, y) = point(&pad, &event);
    context.line_to(x, y);
    context.stroke();
}

fn pointer_end(app: &Shared, event: Event) {
    let Some(event) = pointer(event) else {
        return;
    };
    {
        let mut st = app.st.borrow_mut();
        if st.stroke != Some(event.pointer_id()) {
            return;
        }
        st.stroke = None;
    }
    let pad = el::<HtmlCanvasElement>("signaturePad");
    let context = context_2d(&pad);
    let inked = context
        .get_image_data(0.0, 0.0, pad.width() as f64, pad.height() as f64)
        .map(|data| data.data().0.chunks_exact(4).any(|p| p[3] != 0))
        .unwrap_or(false);
    if !inked {
        return;
    }
    if let Ok(url) = pad.to_data_url() {
        app.st.borrow_mut().signature = Some(url);
        signature_changed(app, "Signature added to page 3.");
    }
}

/// Clear the signature and the pad.
pub fn reset_signature(app: &Shared) {
    {
        let mut st = app.st.borrow_mut();
        st.stroke = None;
        st.signature = None;
    }
    let pad = el::<HtmlCanvasElement>("signaturePad");
    context_2d(&pad).clear_rect(0.0, 0.0, pad.width() as f64, pad.height() as f64);
    el::<HtmlInputElement>("signatureFile").set_value("");
    signature_changed(app, "");
}

/// Update the status line, the Clear button, and the page 3 preview.
pub fn signature_changed(app: &Shared, message: &str) {
    let (has_signature, extra, preview, page) = {
        let mut st = app.st.borrow_mut();
        st.revision += 1;
        (
            st.signature.is_some(),
            st.extra.is_some(),
            st.preview,
            st.groups.get(st.current).map(|g| g.page),
        )
    };
    let text = if extra && !message.is_empty() {
        if has_signature {
            "Select Signature and tap the form to place it."
        } else {
            message
        }
    } else {
        message
    };
    set_text("signatureStatus", text);
    el::<HtmlButtonElement>("clearSignature").set_disabled(!has_signature);
    invalidate(app);
    if preview && page == Some(2) {
        let current = app.st.borrow().current;
        super::review::show(app, current, true);
    }
}

fn reject(app: &Shared, token: u64) {
    if app.st.borrow().revision == token {
        set_text("signatureStatus", "Choose a PNG or JPEG up to 8 MB.");
    }
}

fn on_signature_file(app: &Shared) {
    let input = el::<HtmlInputElement>("signatureFile");
    let file = input.files().and_then(|files| files.get(0));
    input.set_value("");
    let Some(file) = file else {
        return;
    };
    let token = {
        let mut st = app.st.borrow_mut();
        st.revision += 1;
        st.revision
    };
    let kind = file.type_();
    if !(kind == "image/png" || kind == "image/jpeg") || file.size() > SIGNATURE_LIMIT {
        reject(app, token);
        return;
    }
    spawn_local(load_signature(app.clone(), file, token));
}

/// Draw the uploaded image centered on the pad. Stale uploads are dropped.
async fn load_signature(app: Shared, file: web_sys::File, token: u64) {
    let blob: &Blob = file.as_ref();
    let bitmap: Option<ImageBitmap> = match window().create_image_bitmap_with_blob(blob) {
        Ok(promise) => JsFuture::from(promise).await.ok().and_then(|v| v.dyn_into().ok()),
        Err(_) => None,
    };
    let Some(bitmap) = bitmap else {
        reject(&app, token);
        return;
    };
    if app.st.borrow().revision != token {
        bitmap.close();
        return;
    }
    let pad = el::<HtmlCanvasElement>("signaturePad");
    let context = context_2d(&pad);
    let (pad_w, pad_h) = (pad.width() as f64, pad.height() as f64);
    let (image_w, image_h) = (bitmap.width() as f64, bitmap.height() as f64);
    let scale = (pad_w / image_w).min(pad_h / image_h);
    let (w, h) = (image_w * scale, image_h * scale);
    context.clear_rect(0.0, 0.0, pad_w, pad_h);
    let _ = context.draw_image_with_image_bitmap_and_dw_and_dh(&bitmap, (pad_w - w) / 2.0, (pad_h - h) / 2.0, w, h);
    bitmap.close();
    match pad.to_data_url() {
        Ok(url) => {
            app.st.borrow_mut().signature = Some(url);
            signature_changed(&app, "Signature added to page 3.");
        }
        Err(_) => reject(&app, token),
    }
}
