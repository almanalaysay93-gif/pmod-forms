use pmod_forms::bundle::{open_form, unlock};

#[test]
fn unlocks_python_built_fixture() {
    let data = std::fs::read("tests/fixtures/form.bin").expect("run make_fixtures.py first");
    let pack = unlock("test-password", &data).expect("unlock");
    assert_eq!(pack.fields.len(), 2);
    assert_eq!(pack.fields[1].kind, "checkbox");
    assert_eq!(pack.labels, vec!["A", "B"]);
    assert_eq!(pack.vectors.len(), 2 * 432);
    assert_eq!(pack.pages.len(), 3);
    assert_eq!(pack.forms[0].code, "TEST-1");
    assert!(pack.pdf.starts_with(b"%PDF"));
}

#[test]
fn rejects_wrong_password() {
    let data = std::fs::read("tests/fixtures/form.bin").expect("run make_fixtures.py first");
    assert!(unlock("wrong", &data).is_err());
}

#[test]
fn opens_approved_form_with_manifest_key() {
    let data = std::fs::read("tests/fixtures/form.bin").unwrap();
    let pack = unlock("test-password", &data).unwrap();
    let form = std::fs::read("tests/fixtures/forms/TEST-1.bin").unwrap();
    let doc = open_form(&pack.forms[0], &form).expect("open form");
    assert_eq!(doc.pages.len(), 3);
    assert!(doc.pdf.starts_with(b"%PDF"));
}
