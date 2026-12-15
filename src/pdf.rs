//! PDF filling and export. Same drawing rules as the former `local.js` (`createPDF`)
//! and `library.js` (`exportOriginal`), built on `lopdf`.

use std::collections::BTreeMap;
use std::io::Write;

use flate2::{write::ZlibEncoder, Compression};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};

use crate::bundle::Field;
use crate::helvetica_widths::HELVETICA_WIDTHS;

const FONT_RESOURCE: &str = "PMODHelv";
const IMAGE_RESOURCE: &str = "PMODSig";
/// RGB of the ink colour `rgb(.03,.11,.23)` from the former code.
const INK: (f64, f64, f64) = (0.03, 0.11, 0.23);

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Check(bool),
}

/// Entry placed on a form approved by `library.js`. `y` is measured from the top edge.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Text(String),
    /// PNG bytes.
    Image(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub content: Content,
}

/// Width of `text` in points at 1 pt size, in WinAnsi Helvetica.
/// Errors name the first character the font cannot draw.
pub fn text_width_per_point(text: &str) -> Result<f64, char> {
    let mut total = 0u32;
    for ch in text.chars() {
        let code = winansi_code(ch).ok_or(ch)?;
        total += glyph_width(code);
    }
    Ok(f64::from(total) / 1000.0)
}

fn glyph_width(code: u8) -> u32 {
    if code < 32 {
        return 0;
    }
    u32::from(HELVETICA_WIDTHS[usize::from(code - 32)])
}

/// WinAnsi code for a character. Covers printable ASCII, Latin-1, and the
/// typographic punctuation in the 0x80 to 0x9F range.
pub fn winansi_code(ch: char) -> Option<u8> {
    match ch {
        ' '..='~' => Some(ch as u8),
        '\u{A0}'..='\u{FF}' => Some(ch as u8),
        '€' => Some(0x80),
        '‚' => Some(0x82),
        'ƒ' => Some(0x83),
        '„' => Some(0x84),
        '…' => Some(0x85),
        '†' => Some(0x86),
        '‡' => Some(0x87),
        'ˆ' => Some(0x88),
        '‰' => Some(0x89),
        'Š' => Some(0x8A),
        '‹' => Some(0x8B),
        'Œ' => Some(0x8C),
        'Ž' => Some(0x8E),
        '‘' => Some(0x91),
        '’' => Some(0x92),
        '“' => Some(0x93),
        '”' => Some(0x94),
        '•' => Some(0x95),
        '–' => Some(0x96),
        '—' => Some(0x97),
        '˜' => Some(0x98),
        '™' => Some(0x99),
        'š' => Some(0x9A),
        '›' => Some(0x9B),
        'œ' => Some(0x9C),
        'ž' => Some(0x9E),
        'Ÿ' => Some(0x9F),
        _ => None,
    }
}

fn encode_winansi(text: &str) -> Result<Vec<u8>, char> {
    text.chars().map(|c| winansi_code(c).ok_or(c)).collect()
}

/// Escape bytes for a PDF literal string.
fn pdf_string(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![b'('];
    for &b in bytes {
        if matches!(b, b'(' | b')' | b'\\') {
            out.push(b'\\');
        }
        out.push(b);
    }
    out.push(b')');
    out
}

fn ink_color() -> String {
    format!("{} {} {} rg", INK.0, INK.1, INK.2)
}

/// Add a Helvetica font to the document, return its object id.
fn add_helvetica(doc: &mut Document) -> ObjectId {
    doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    })
}

/// Resources dictionary for a page. Inherited resources are copied onto the page.
fn ensure_page_resources(doc: &mut Document, page_id: ObjectId) -> Result<ObjectId, String> {
    let existing = {
        let page = doc.get_dictionary(page_id).map_err(|e| e.to_string())?;
        page.get(b"Resources").ok().cloned()
    };
    if let Some(Object::Reference(id)) = existing {
        return Ok(id);
    }
    let mut resources = match existing {
        Some(Object::Dictionary(d)) => d,
        _ => inherited_resources(doc, page_id)?,
    };
    if !resources.has(b"Font") {
        resources.set("Font", Dictionary::new());
    }
    let id = doc.add_object(Object::Dictionary(resources));
    let page = doc.get_dictionary_mut(page_id).map_err(|e| e.to_string())?;
    page.set("Resources", Object::Reference(id));
    Ok(id)
}

fn inherited_resources(doc: &Document, page_id: ObjectId) -> Result<Dictionary, String> {
    let mut node = Some(page_id);
    while let Some(id) = node {
        let dict = doc.get_dictionary(id).map_err(|e| e.to_string())?;
        if let Ok(res) = dict.get(b"Resources") {
            return match res {
                Object::Dictionary(d) => Ok(d.clone()),
                Object::Reference(r) => doc
                    .get_dictionary(*r)
                    .map(|d| d.clone())
                    .map_err(|e| e.to_string()),
                _ => Ok(Dictionary::new()),
            };
        }
        node = dict.get(b"Parent").ok().and_then(|p| p.as_reference().ok());
    }
    Ok(Dictionary::new())
}

/// Register a named resource in the page's resource dictionary.
fn register_resource(doc: &mut Document, page_id: ObjectId, category: &[u8], name: &str, target: ObjectId) -> Result<(), String> {
    let res_id = ensure_page_resources(doc, page_id)?;
    let res = doc.get_dictionary_mut(res_id).map_err(|e| e.to_string())?;
    let needs_inline = !matches!(res.get(category), Ok(Object::Reference(_)));
    if needs_inline {
        if !res.has(category) {
            res.set(category.to_vec(), Dictionary::new());
        }
        let sub = res
            .get_mut(category)
            .and_then(Object::as_dict_mut)
            .map_err(|e| e.to_string())?;
        sub.set(name, Object::Reference(target));
    } else if let Ok(Object::Reference(sub_id)) = res.get(category).cloned() {
        let sub = doc.get_dictionary_mut(sub_id).map_err(|e| e.to_string())?;
        sub.set(name, Object::Reference(target));
    }
    Ok(())
}

/// Append a content stream to the page after its existing content.
fn append_content(doc: &mut Document, page_id: ObjectId, ops: &[u8]) -> Result<(), String> {
    let stream_id = doc.add_object(Stream::new(Dictionary::new(), ops.to_vec()));
    let page = doc.get_dictionary_mut(page_id).map_err(|e| e.to_string())?;
    let mut contents: Vec<Object> = match page.get(b"Contents").cloned() {
        Ok(Object::Array(a)) => a,
        Ok(other) => vec![other],
        Err(_) => Vec::new(),
    };
    contents.push(Object::Reference(stream_id));
    page.set("Contents", Object::Array(contents));
    Ok(())
}

fn page_ids(doc: &Document) -> Vec<ObjectId> {
    doc.get_pages().values().copied().collect()
}

fn page_size(doc: &Document, page_id: ObjectId) -> Result<(f64, f64), String> {
    let mut node = Some(page_id);
    while let Some(id) = node {
        let dict = doc.get_dictionary(id).map_err(|e| e.to_string())?;
        if let Ok(media) = dict.get(b"MediaBox") {
            let arr = media.as_array().map_err(|e| e.to_string())?;
            let num = |o: &Object| o.as_float().map(f64::from).unwrap_or(0.0);
            let w = num(&arr[2]) - num(&arr[0]);
            let h = num(&arr[3]) - num(&arr[1]);
            return Ok((w, h));
        }
        node = dict.get(b"Parent").ok().and_then(|p| p.as_reference().ok());
    }
    Err("Page has no size".into())
}

/// Draw one text entry at the given PDF point position.
fn text_ops(text: &str, x: f64, baseline: f64, size: f64) -> Result<Vec<u8>, char> {
    let bytes = encode_winansi(text)?;
    let mut ops = format!(
        "q {ink} BT /{FONT_RESOURCE} {size} Tf 1 0 0 1 {x} {baseline} Tm ",
        ink = ink_color(),
    )
    .into_bytes();
    ops.extend(pdf_string(&bytes));
    ops.extend(b" Tj ET Q\n");
    Ok(ops)
}

/// Stroke an X inside a checkbox box. Same two lines as `createPDF`.
fn check_ops(x: f64, top_y: f64) -> Vec<u8> {
    let mut ops = Vec::new();
    for d in [0.0, 6.0] {
        ops.extend(
            format!(
                "q {ink} RG 1 w {x1} {y1} m {x2} {y2} l S Q\n",
                ink = format!("{} {} {}", INK.0, INK.1, INK.2),
                x1 = x + d,
                y1 = top_y,
                x2 = x + 6.0 - d,
                y2 = top_y - 6.0,
            )
            .as_bytes(),
        );
    }
    ops
}

/// Embed a PNG as an image XObject. Alpha becomes a soft mask.
fn embed_png(doc: &mut Document, png_bytes: &[u8]) -> Result<ObjectId, String> {
    let mut decoder = png::Decoder::new(png_bytes);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width as usize, info.height as usize);
    let pixels = &buf[..info.buffer_size()];
    let (rgb, alpha): (Vec<u8>, Option<Vec<u8>>) = match info.color_type {
        png::ColorType::Rgba => {
            let mut rgb = Vec::with_capacity(w * h * 3);
            let mut a = Vec::with_capacity(w * h);
            for px in pixels.chunks_exact(4) {
                rgb.extend_from_slice(&px[..3]);
                a.push(px[3]);
            }
            (rgb, Some(a))
        }
        png::ColorType::Rgb => (pixels.to_vec(), None),
        png::ColorType::GrayscaleAlpha => {
            let mut rgb = Vec::with_capacity(w * h * 3);
            let mut a = Vec::with_capacity(w * h);
            for px in pixels.chunks_exact(2) {
                rgb.extend_from_slice(&[px[0], px[0], px[0]]);
                a.push(px[1]);
            }
            (rgb, Some(a))
        }
        png::ColorType::Grayscale => {
            let rgb = pixels.iter().flat_map(|&g| [g, g, g]).collect();
            (rgb, None)
        }
        png::ColorType::Indexed => return Err("Indexed PNG not supported".into()),
    };
    let smask = match alpha {
        Some(a) => Some(doc.add_object(image_stream(w, h, "DeviceGray", &a)?)),
        None => None,
    };
    let mut stream = image_stream(w, h, "DeviceRGB", &rgb)?;
    if let (Some(id), Object::Stream(s)) = (smask, &mut stream) {
        s.dict.set("SMask", Object::Reference(id));
    }
    Ok(doc.add_object(stream))
}

fn image_stream(w: usize, h: usize, space: &str, data: &[u8]) -> Result<Object, String> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).map_err(|e| e.to_string())?;
    let compressed = encoder.finish().map_err(|e| e.to_string())?;
    let dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Image",
        "Width" => w as i64,
        "Height" => h as i64,
        "ColorSpace" => space,
        "BitsPerComponent" => 8,
        "Filter" => "FlateDecode",
    };
    Ok(Object::Stream(Stream::new(dict, compressed)))
}

/// Draw a signature image on a page. Coordinates are PDF points from the bottom.
fn draw_image(doc: &mut Document, page_id: ObjectId, png: &[u8], x: f64, y: f64, w: f64, h: f64) -> Result<(), String> {
    let image_id = embed_png(doc, png)?;
    register_resource(doc, page_id, b"XObject", IMAGE_RESOURCE, image_id)?;
    let ops = format!("q {w} 0 0 {h} {x} {y} cm /{IMAGE_RESOURCE} Do Q\n");
    append_content(doc, page_id, ops.as_bytes())
}

/// Fill a blank DDRF PDF. Same rules as `createPDF` in the former `local.js`.
pub fn fill_ddrf(
    template: &[u8],
    fields: &[Field],
    values: &BTreeMap<String, Value>,
    signature_png: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    let mut doc = Document::load_mem(template).map_err(|e| e.to_string())?;
    let pages = page_ids(&doc);
    let font = add_helvetica(&mut doc);
    for &page_id in &pages {
        register_resource(&mut doc, page_id, b"Font", FONT_RESOURCE, font)?;
    }
    for f in fields {
        let Some(value) = values.get(&f.id) else { continue };
        let page_id = *pages.get(f.page).ok_or("Field page is missing")?;
        let (_, page_h) = page_size(&doc, page_id)?;
        let top = page_h - f.y;
        if f.is_checkbox() {
            if matches!(value, Value::Check(true)) {
                append_content(&mut doc, page_id, &check_ops(f.x, top))?;
            }
            continue;
        }
        let Value::Text(raw) = value else { continue };
        let text = raw.trim();
        if text.is_empty() {
            continue;
        }
        let len = text_width_per_point(text)
            .map_err(|_| format!("Use standard Latin characters in {}", f.label))?;
        let size = 10f64.min(f.h / 1.38).min(f.w / len);
        if size < 4.0 {
            return Err(format!("Shorten the entry for {}", f.label));
        }
        let baseline = top - f.h / 2.0 - size * 0.39;
        let ops = text_ops(text, f.x, baseline, size)
            .map_err(|_| format!("Use standard Latin characters in {}", f.label))?;
        append_content(&mut doc, page_id, &ops)?;
    }
    if let Some(png) = signature_png {
        let page_id = *pages.get(2).ok_or("Page 3 is missing")?;
        draw_image(&mut doc, page_id, png, 37.0, 42.0, 180.0, 45.0)?;
        let caption = text_ops("Provider signature", 37.0, 31.0, 8.0)
            .map_err(|_| "Use standard Latin characters in the signature caption".to_string())?;
        append_content(&mut doc, page_id, &caption)?;
    }
    save(&mut doc)
}

/// Export an approved form with the entries placed by the coordinator.
/// Same rules as `exportOriginal` in the former `library.js`.
pub fn export_approved(template: &[u8], items: &[Placement]) -> Result<Vec<u8>, String> {
    let mut doc = Document::load_mem(template).map_err(|e| e.to_string())?;
    let pages = page_ids(&doc);
    let font = add_helvetica(&mut doc);
    for &page_id in &pages {
        register_resource(&mut doc, page_id, b"Font", FONT_RESOURCE, font)?;
    }
    for item in items {
        let page_id = *pages.get(item.page).ok_or("Entry page is missing")?;
        let (page_w, page_h) = page_size(&doc, page_id)?;
        let y = page_h - item.y;
        match &item.content {
            Content::Image(png) => {
                draw_image(&mut doc, page_id, png, item.x, y - item.h, item.w, item.h)?;
            }
            Content::Text(text) => {
                let len = text_width_per_point(text).map_err(|_| {
                    format!("Use Latin characters and standard punctuation on page {}.", item.page + 1)
                })?;
                let size = item.h.min((page_w - item.x) / len);
                let ops = text_ops(text, item.x, y - 0.84 * item.h, size).map_err(|_| {
                    format!("Use Latin characters and standard punctuation on page {}.", item.page + 1)
                })?;
                append_content(&mut doc, page_id, &ops)?;
            }
        }
    }
    save(&mut doc)
}

fn save(doc: &mut Document) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_of_space_and_a() {
        assert_eq!(text_width_per_point(" ").unwrap(), 0.278);
        assert_eq!(text_width_per_point("A").unwrap(), 0.667);
    }

    #[test]
    fn rejects_non_latin() {
        assert_eq!(text_width_per_point("日").unwrap_err(), '日');
        assert!(encode_winansi("日").is_err());
    }

    #[test]
    fn pdf_string_escapes_delimiters() {
        assert_eq!(pdf_string(b"a(b)c\\"), b"(a\\(b\\)c\\\\)".to_vec());
    }

    #[test]
    fn winansi_maps_typographic_quotes() {
        assert_eq!(winansi_code('“'), Some(0x93));
        assert_eq!(winansi_code('é'), Some(0xE9));
    }
}
