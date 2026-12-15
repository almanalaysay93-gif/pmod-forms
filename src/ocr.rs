//! Label matching for text read from a photo. Lines come from Tesseract.js
//! (see `ocr/reader.js`). `clean_line` drops stray marks at line ends, and
//! `match_lines` maps `Label: value` lines to form fields.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::bundle::Field;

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
