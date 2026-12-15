//! Offline text reading for a photo of a printed DDRF. Pure Rust port of `scan`,
//! `readGlyph`, `runs` and `matchLines` from the former `local.js`.
//!
//! Input is the green channel of the photo, scaled, and a blurred copy of it.
//! The browser layer decodes the photo and builds those two buffers.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::bundle::Field;

/// Stop after this many glyph or mark runs, as in the former code.
pub const GLYPH_LIMIT: usize = 3500;
const GLYPH_W: usize = 18;
const GLYPH_H: usize = 24;
const CELLS: usize = GLYPH_W * GLYPH_H;
const MATCH_FLOOR: f64 = 0.77;

/// Glyph templates from the bundle.
pub struct Glyphs<'a> {
    pub labels: &'a [String],
    pub ratios: &'a [f64],
    /// `labels.len() * 432` bytes, values 0 to 255.
    pub vectors: &'a [u8],
}

/// Spans `[start, end)` of consecutive set bits.
pub fn runs(bits: &[u8]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut i = 0;
    while i < bits.len() {
        if bits[i] == 0 {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < bits.len() && bits[i] != 0 {
            i += 1;
        }
        spans.push((start, i));
    }
    spans
}

/// Dark-ink mask from the photo. A pixel is ink when its green value is
/// at least 22 below the blurred neighbourhood. Returns `(mask, rows)`.
pub fn ink_mask(green: &[u8], blurred: &[u8], w: usize) -> (Vec<u8>, Vec<u8>) {
    let h = green.len() / w;
    let mut mask = vec![0u8; green.len()];
    let mut rows = vec![0u8; h];
    for (i, (&g, &b)) in green.iter().zip(blurred).enumerate() {
        if u16::from(g) + 22 < u16::from(b) {
            mask[i] = 1;
            rows[i / w] = 1;
        }
    }
    (mask, rows)
}

/// Remove printed table rules before reading. Same thresholds as `ocr.py`:
/// vertical runs of at least `max(60, w / 6)` pixels first, then horizontal runs
/// of at least `max(60, h / 6)` pixels. Returns the row bands of the cleaned mask.
pub fn strip_rules(mask: &mut [u8], w: usize) -> Vec<u8> {
    let h = mask.len() / w;
    clear_long_runs(mask, w, h, false, (w / 6).max(60));
    clear_long_runs(mask, w, h, true, (h / 6).max(60));
    (0..h).map(|y| u8::from(mask[y * w..(y + 1) * w].iter().any(|&m| m != 0))).collect()
}

/// Zero every run of set pixels at least `min_len` long along rows or columns.
fn clear_long_runs(mask: &mut [u8], w: usize, h: usize, horizontal: bool, min_len: usize) {
    let (outer, inner) = if horizontal { (h, w) } else { (w, h) };
    for o in 0..outer {
        let index = |i: usize| if horizontal { o * w + i } else { i * w + o };
        let line: Vec<u8> = (0..inner).map(|i| mask[index(i)]).collect();
        for (start, end) in runs(&line) {
            if end - start >= min_len {
                for i in start..end {
                    mask[index(i)] = 0;
                }
            }
        }
    }
}

/// Separable box blur, three passes, radius 8. Approximates the canvas
/// `blur(9px)` filter. Edges clamp. This is an assumption, not a measured match.
pub fn blur(src: &[u8], w: usize) -> Vec<u8> {
    let h = src.len() / w;
    let mut a: Vec<u8> = src.to_vec();
    for _ in 0..3 {
        a = box_pass(&a, w, h, true);
        a = box_pass(&a, w, h, false);
    }
    a
}

fn box_pass(src: &[u8], w: usize, h: usize, horizontal: bool) -> Vec<u8> {
    const R: isize = 8;
    let mut out = vec![0u8; src.len()];
    let (outer, inner) = if horizontal { (h, w) } else { (w, h) };
    for o in 0..outer {
        let at = |i: isize| -> u32 {
            let i = i.clamp(0, inner as isize - 1) as usize;
            let idx = if horizontal { o * w + i } else { i * w + o };
            u32::from(src[idx])
        };
        let mut sum: u32 = (-R..=R).map(at).sum();
        for i in 0..inner {
            let idx = if horizontal { o * w + i } else { i * w + o };
            out[idx] = (sum / (2 * R as u32 + 1)) as u8;
            sum = sum + at(i as isize + R + 1) - at(i as isize - R);
        }
    }
    out
}

/// Glyph vector for one column run. Returns the best template label or `?`.
fn read_glyph(mask: &[u8], w: usize, x: usize, y: usize, gw: usize, gh: usize, g: &Glyphs) -> char {
    let mut vec = [0f64; CELLS];
    let mut norm = 0f64;
    for v in 0..GLYPH_H {
        for u in 0..GLYPH_W {
            let mut sum = 0f64;
            for a in 0..3 {
                for b in 0..3 {
                    let sy = y + (((v as f64 + (a as f64 + 0.5) / 3.0) * gh as f64) / GLYPH_H as f64).floor() as usize;
                    let sx = x + (((u as f64 + (b as f64 + 0.5) / 3.0) * gw as f64) / GLYPH_W as f64).floor() as usize;
                    sum += f64::from(mask[sy * w + sx]);
                }
            }
            vec[v * GLYPH_W + u] = sum;
            norm += sum * sum;
        }
    }
    let scale = 255.0 * norm.sqrt();
    let ratio = (gw as f64 / gh as f64).ln();
    let mut best = MATCH_FLOOR;
    let mut answer = '?';
    for (i, label) in g.labels.iter().enumerate() {
        let penalty = 0.16 * (g.ratios[i] - ratio).abs();
        if 1.02 - penalty < best {
            continue;
        }
        let base = i * CELLS;
        let dot: f64 = (0..CELLS).map(|j| vec[j] * f64::from(g.vectors[base + j])).sum();
        let score = dot / scale - penalty;
        if score > best {
            best = score;
            answer = label.chars().next().unwrap_or('?');
        }
    }
    answer
}

/// Read printed lines from the ink mask. Same rules as `scan` in `local.js`.
pub fn read_lines(mask: &[u8], rows: &[u8], w: usize, g: &Glyphs) -> Vec<String> {
    let mut lines = Vec::new();
    let mut count = 0usize;
    'lines: for (top, end) in runs(rows) {
        let height = end - top;
        if !(8..=180).contains(&height) {
            continue;
        }
        let mut cols = vec![0u8; w];
        for y in top..end {
            for x in 0..w {
                cols[x] |= mask[y * w + x];
            }
        }
        let mut line = String::new();
        let mut last = 0usize;
        for (x, r) in runs(&cols) {
            let gw = r - x;
            let mut y0 = end;
            let mut y1 = top;
            let mut n = 0usize;
            for y in top..end {
                if (x..r).any(|u| mask[y * w + u] != 0) {
                    y0 = y0.min(y);
                    y1 = y + 1;
                    n += 1;
                }
            }
            let gh = y1 - y0;
            let hf = height as f64;
            if !line.is_empty() && (x - last) as f64 >= hf * 0.36 {
                line.push(' ');
            }
            if (gh as f64) < hf * 0.35 {
                line.push(if gw as f64 > gh as f64 * 1.6 {
                    '-'
                } else if gh as f64 > gw as f64 * 1.45 {
                    ','
                } else {
                    '.'
                });
            } else if (gw as f64) < hf * 0.28 && (n as f64 / gh as f64) < 0.58 {
                line.push(':');
            } else {
                line.push(read_glyph(mask, w, x, y0, gw, gh, g));
            }
            last = r;
            count += 1;
            if count >= GLYPH_LIMIT {
                break;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        if count >= GLYPH_LIMIT {
            break 'lines;
        }
    }
    lines
}

/// Key for label matching: upper case, letters and digits only, 0 to O, 1 and L to I.
pub fn key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .map(|c| match c {
            '0' => 'O',
            '1' | 'L' => 'I',
            other => other,
        })
        .collect()
}

/// Split `Label: value` or `Label value` where the value starts with a digit.
/// Matches the two regular expressions in `matchLines`.
fn split_line(line: &str) -> Option<(&str, &str)> {
    if let Some(pos) = line.find(':') {
        let left = line[..pos].trim_end();
        let right = &line[pos + 1..];
        if !left.is_empty() && !right.is_empty() {
            return Some((left, right.trim_start_matches(char::is_whitespace)));
        }
    }
    let bytes: Vec<(usize, char)> = line.char_indices().collect();
    for (idx, &(i, c)) in bytes.iter().enumerate().skip(1) {
        if !c.is_whitespace() {
            continue;
        }
        let mut k = idx;
        while k < bytes.len() && bytes[k].1.is_whitespace() {
            k += 1;
        }
        if k < bytes.len() && bytes[k].1.is_ascii_digit() {
            let start = bytes[k].0;
            return Some((&line[..i], &line[start..]));
        }
    }
    None
}

/// Trim stray marks at the start and end of a line read from a photo.
pub fn clean_line(line: &str) -> String {
    line.trim_matches(|c: char| !(c.is_alphanumeric() || "()'\"/&%+.,:-".contains(c)))
        .trim()
        .to_string()
}

/// Find the field ids for a label. Leading tokens of two characters or fewer
/// are noise from the photo, so they are skipped when the full label has no match.
fn find_label<'a>(lookup: &'a HashMap<String, HashSet<String>>, label: &str) -> Option<&'a HashSet<String>> {
    let words: Vec<&str> = label.split_whitespace().collect();
    let mut start = 0;
    while start < words.len() {
        if let Some(ids) = lookup.get(&key(&words[start..].join(" "))) {
            return Some(ids);
        }
        if words[start].chars().count() > 2 {
            break;
        }
        start += 1;
    }
    None
}

/// Map OCR lines to field values. A value is used only when one label maps
/// to one field and the field has one distinct value.
pub fn match_lines(lines: &[String], fields: &[Field], aliases: &HashMap<String, Vec<String>>) -> BTreeMap<String, String> {
    let mut lookup: HashMap<String, HashSet<String>> = HashMap::new();
    for f in fields.iter().filter(|f| f.kind == "text") {
        let mut names = vec![f.id.clone(), f.label.clone(), f.id.strip_suffix("_1").unwrap_or(&f.id).to_string()];
        if let Some(extra) = aliases.get(&f.id) {
            names.extend(extra.iter().cloned());
        }
        for name in names {
            lookup.entry(key(&name)).or_default().insert(f.id.clone());
        }
    }
    let mut candidates: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    for line in lines {
        if line.contains('?') {
            continue;
        }
        let Some((label, raw)) = split_line(line) else { continue };
        let Some(ids) = find_label(&lookup, label) else { continue };
        if ids.len() != 1 {
            continue;
        }
        let id = ids.iter().next().cloned().unwrap_or_default();
        let mut value = raw.trim().to_string();
        if is_numeric_field(&id) {
            value = value.replace(['O', 'o'], "0").replace(['l', 'I'], "1");
            if value.is_empty() || !value.chars().all(|c| c.is_ascii_digit() || ".:/-".contains(c)) {
                continue;
            }
        }
        candidates.entry(id).or_default().insert(value);
    }
    candidates
        .into_iter()
        .filter(|(_, v)| v.len() == 1)
        .map(|(k, v)| (k, v.into_iter().next().unwrap_or_default()))
        .collect()
}

fn is_numeric_field(id: &str) -> bool {
    id == "age" || id.ends_with("_1") || id.contains("date") || id.contains("time")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(id: &str, label: &str) -> Field {
        Field {
            id: id.into(),
            label: label.into(),
            page: 0,
            section: "s".into(),
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            kind: "text".into(),
        }
    }

    #[test]
    fn runs_finds_spans() {
        assert_eq!(runs(&[0, 1, 1, 0, 1]), vec![(1, 3), (4, 5)]);
        assert!(runs(&[0, 0]).is_empty());
    }

    #[test]
    fn key_maps_lookalikes() {
        assert_eq!(key("Hb 1"), "HBI");
        assert_eq!(key("D0B"), "DOB");
        assert_eq!(key("Date of birth"), "DATEOFBIRTH");
    }

    #[test]
    fn split_colon_form() {
        assert_eq!(split_line("DOB: 05/23/1980"), Some(("DOB", "05/23/1980")));
    }

    #[test]
    fn split_space_then_digit_form() {
        assert_eq!(split_line("Hb 12.5"), Some(("Hb", "12.5")));
        assert_eq!(split_line("Hb text"), None);
    }

    #[test]
    fn match_one_field() {
        let fields = vec![field("donor_name", "Donor name")];
        let lines = vec!["Donor name: JUAN CRUZ".to_string()];
        let out = match_lines(&lines, &fields, &HashMap::new());
        assert_eq!(out.get("donor_name").map(String::as_str), Some("JUAN CRUZ"));
    }

    #[test]
    fn numeric_field_fixes_lookalikes() {
        let fields = vec![field("hgb_1", "Hgb")];
        let lines = vec!["Hgb: 1O.5".to_string()];
        let out = match_lines(&lines, &fields, &HashMap::new());
        assert_eq!(out.get("hgb_1").map(String::as_str), Some("10.5"));
    }

    #[test]
    fn conflicting_values_are_dropped() {
        let fields = vec![field("donor_name", "Donor name")];
        let lines = vec!["Donor name: A".to_string(), "Donor name: B".to_string()];
        assert!(match_lines(&lines, &fields, &HashMap::new()).is_empty());
    }

    #[test]
    fn blur_keeps_flat_image() {
        let flat = vec![200u8; 40 * 30];
        assert!(blur(&flat, 40).iter().all(|&v| v == 200));
    }

    #[test]
    fn ink_mask_marks_dark_pixels() {
        let green = vec![250u8, 250, 100, 250];
        let blurred = vec![250u8, 250, 250, 250];
        let (mask, rows) = ink_mask(&green, &blurred, 2);
        assert_eq!(mask, vec![0, 0, 1, 0]);
        assert_eq!(rows, vec![0, 1]);
    }

    #[test]
    fn strip_rules_removes_long_rules_and_keeps_text() {
        let (w, h) = (60usize, 60usize);
        let mut mask = vec![0u8; w * h];
        for x in 0..w {
            mask[5 * w + x] = 1;
            mask[50 * w + x] = 1;
        }
        for x in 20..24 {
            mask[30 * w + x] = 1;
        }
        let rows = strip_rules(&mut mask, w);
        assert_eq!(mask.iter().filter(|&&m| m != 0).count(), 4);
        assert_eq!(runs(&rows), vec![(30, 31)]);
    }

    #[test]
    fn strip_rules_removes_long_vertical_rule() {
        let (w, h) = (60usize, 60usize);
        let mut mask = vec![0u8; w * h];
        for y in 0..h {
            mask[y * w + 3] = 1;
        }
        let rows = strip_rules(&mut mask, w);
        assert_eq!(mask.iter().filter(|&&m| m != 0).count(), 0);
        assert!(rows.iter().all(|&r| r == 0));
    }

    #[test]
    fn clean_line_drops_stray_marks() {
        assert_eq!(clean_line("Dr. Carla Mendoza —"), "Dr. Carla Mendoza");
        assert_eq!(clean_line("Age: 47 ="), "Age: 47");
        assert_eq!(clean_line("Admission diagnosis: Severe Traumatic Brain Injury |"), "Admission diagnosis: Severe Traumatic Brain Injury");
        assert_eq!(clean_line("| |"), "");
    }

    #[test]
    fn match_skips_noise_before_label() {
        let fields = vec![field("admission_date", "Date of birth")];
        let lines = vec!["i Hg Date of birth: 04/18/1979".to_string()];
        let found = match_lines(&lines, &fields, &HashMap::new());
        assert_eq!(found.get("admission_date").map(String::as_str), Some("04/18/1979"));
    }
}
