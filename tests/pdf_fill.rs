use std::collections::BTreeMap;
use pmod_forms::bundle::unlock;
use pmod_forms::pdf::{fill_ddrf, Value};

#[test]
fn fills_fixture_and_writes_readable_pdf() {
    let data = std::fs::read("tests/fixtures/form.bin").expect("run make_fixtures.py first");
    let pack = unlock("test-password", &data).unwrap();
    let mut values = BTreeMap::new();
    values.insert("donor_name".to_string(), Value::Text("JUAN CRUZ".into()));
    values.insert("female".to_string(), Value::Check(true));
    let out = fill_ddrf(&pack.pdf, &pack.fields, &values, None).expect("fill");
    let dest = std::env::var("PMOD_PDF_OUT").unwrap_or_else(|_| "target/filled.pdf".into());
    std::fs::write(&dest, &out).unwrap();
    assert!(out.starts_with(b"%PDF"));
}
