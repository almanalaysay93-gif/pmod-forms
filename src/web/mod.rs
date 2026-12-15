//! Browser layer for the coordinator page. It drives the DOM in index.html.
//! Behaviour follows the former app.js, library.js, local.js and signature.js.

mod dom;
mod place;
mod review;
mod save;
mod sign;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use js_sys::Function;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{CanvasRenderingContext2d, Event, EventTarget, HtmlCanvasElement, HtmlElement, HtmlInputElement};

use crate::bundle::{self, Field, FormDoc, Pack};
use crate::pdf::Value;
use dom::*;

/// Session length in milliseconds. Matches the former 30 minute timer.
pub const SESSION_MS: i32 = 1_800_000;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Mode {
    #[default]
    Text,
    Check,
    Sign,
    Erase,
}

impl Mode {
    pub fn parse(name: &str) -> Option<Mode> {
        match name {
            "text" => Some(Mode::Text),
            "check" => Some(Mode::Check),
            "sign" => Some(Mode::Sign),
            "erase" => Some(Mode::Erase),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Text => "text",
            Mode::Check => "check",
            Mode::Sign => "sign",
            Mode::Erase => "erase",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Mode::Text => "Tap the page to type. Select existing text to edit it. Press Enter to finish or Esc to cancel.",
            Mode::Check => "Tap the center of each box you want to mark.",
            Mode::Sign => "Draw or upload a signature first. Then tap the center of the signature line.",
            Mode::Erase => "Tap an entry or signature to remove it.",
        }
    }
}

/// Section of one page in the DDRF review panel.
#[derive(Clone)]
pub struct Group {
    pub page: usize,
    pub title: String,
    /// Indices into `State::fields`.
    pub items: Vec<usize>,
}

/// Content of a placed entry on a library form.
#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    Text(String),
    Check,
    /// PNG data URL, the provider signature.
    Image(String),
}

/// Placed entry on a library form. Coordinates are PDF points from the top edge.
#[derive(Clone, PartialEq, Debug)]
pub struct Edit {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub kind: Kind,
}

/// Library form opened from `forms/<code>.bin`.
pub struct Extra {
    pub code: String,
    pub title: String,
    pub doc: FormDoc,
}

/// Last built PDF. Reused until an entry or the signature changes.
pub struct Export {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub struct State {
    pub pack: Option<Rc<Pack>>,
    /// PNG data URLs of the three DDRF preview pages.
    pub paper: Vec<String>,
    pub fields: Vec<Field>,
    pub groups: Vec<Group>,
    pub current: usize,
    pub preview: bool,
    pub values: BTreeMap<String, Value>,
    pub suggested: BTreeSet<String>,
    pub last_suggestion: Option<String>,
    pub photo_urls: Vec<String>,
    /// Photos still being read. Buttons stay disabled while above zero.
    pub reading: usize,
    /// Text read from every photo, one line per row.
    pub read_text: String,
    /// Bumped on each new photo or removal. Stale scans compare against it.
    pub serial: u64,
    pub export: Option<Export>,
    /// PNG data URL of the signature.
    pub signature: Option<String>,
    pub stroke: Option<i32>,
    /// Bumped on each signature change. Stale uploads compare against it.
    pub revision: u64,
    pub timer: i32,
    pub extra: Option<Extra>,
    pub edits: Vec<Edit>,
    pub history: Vec<(Vec<Edit>, usize)>,
    pub sheet: usize,
    pub mode: Mode,
    pub edit_version: u64,
    pub load_id: u64,
    pub initial_title: String,
    pub default_help: String,
}

pub struct App {
    pub st: RefCell<State>,
    pub measure: CanvasRenderingContext2d,
    timer_cb: RefCell<Option<Closure<dyn FnMut()>>>,
}

pub type Shared = Rc<App>;

impl App {
    /// Width in CSS pixels of `text` in `font`, as `measureText` in the former code.
    pub fn measure_width(&self, text: &str, font: &str) -> f64 {
        self.measure.set_font(font);
        self.measure.measure_text(text).map(|m| m.width()).unwrap_or(0.0)
    }
}

/// Attach a listener that receives the shared app.
pub fn bind<T: AsRef<EventTarget>>(app: &Shared, target: &T, name: &str, f: impl Fn(&Shared, Event) + 'static) {
    let app = app.clone();
    listen(target, name, move |e| f(&app, e));
}

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    let measure = context_2d(&make::<HtmlCanvasElement>("canvas"));
    let state = State {
        initial_title: el::<HtmlElement>("formTitle").text_content().unwrap_or_default(),
        default_help: query::<HtmlElement>("#signatureSection small")
            .and_then(|node| node.text_content())
            .unwrap_or_default(),
        ..State::default()
    };
    let app = Rc::new(App {
        st: RefCell::new(state),
        measure,
        timer_cb: RefCell::new(None),
    });
    let expire = {
        let app = app.clone();
        Closure::<dyn FnMut()>::new(move || lock(&app, "Session expired. Sign in again."))
    };
    *app.timer_cb.borrow_mut() = Some(expire);
    wire(&app);
}

fn wire(app: &Shared) {
    let pass = el::<HtmlInputElement>("pass");
    let toggle = el::<HtmlInputElement>("showPassword");
    {
        let source = toggle.clone();
        listen(&toggle, "change", move |_| {
            pass.set_type(if source.checked() { "text" } else { "password" });
        });
    }
    bind(app, &el::<HtmlElement>("login"), "submit", |app, e| {
        e.prevent_default();
        spawn_local(login(app.clone()));
    });
    bind(app, &el::<HtmlElement>("exit"), "click", |app, _| {
        if confirm("Sign out and clear this draft?") {
            lock(app, "");
        }
    });
    bind(app, &el::<HtmlElement>("reset"), "click", |app, _| {
        if confirm("Remove the photo and all entries?") {
            clear_form(app);
        }
    });
    {
        let app = app.clone();
        listen(&window(), "pagehide", move |_| lock(&app, ""));
    }
    review::wire(app);
    place::wire(app);
    sign::wire(app);
    save::wire(app);
}

/// Bytes of a URL. Returns `None` on a network or HTTP error.
pub async fn fetch_bytes(url: &str) -> Option<Vec<u8>> {
    let response: web_sys::Response = JsFuture::from(window().fetch_with_str(url)).await.ok()?.dyn_into().ok()?;
    if !response.ok() {
        return None;
    }
    let buffer = JsFuture::from(response.array_buffer().ok()?).await.ok()?;
    Some(js_sys::Uint8Array::new(&buffer).to_vec())
}

pub fn png_url(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", B64.encode(bytes))
}

pub fn data_url_bytes(url: &str) -> Result<Vec<u8>, String> {
    let (_, data) = url.split_once(',').ok_or("Signature image is not valid.")?;
    B64.decode(data).map_err(|e| e.to_string())
}

async fn login(app: Shared) {
    let pass = el::<HtmlInputElement>("pass");
    let button = query::<web_sys::HtmlButtonElement>("#login button").expect("sign in button");
    button.set_disabled(true);
    set_text("loginError", "");
    match unlock_form(&pass.value()).await {
        Ok(pack) => open_session(&app, pack),
        Err(message) => set_text("loginError", &message),
    }
    pass.set_value("");
    pass.set_type("password");
    el::<HtmlInputElement>("showPassword").set_checked(false);
    button.set_disabled(false);
}

async fn unlock_form(password: &str) -> Result<Pack, String> {
    let url = format!("form.bin?access={}", js_sys::Date::now() as u64);
    let data = fetch_bytes(&url)
        .await
        .ok_or_else(|| "Could not load the form. Reload the page.".to_string())?;
    bundle::unlock(password, &data)
}

fn open_session(app: &Shared, pack: Pack) {
    let paper: Vec<String> = pack.pages.iter().map(|page| png_url(page)).collect();
    let fields = pack.fields.clone();
    let groups = build_groups(&fields);
    {
        let mut st = app.st.borrow_mut();
        st.pack = Some(Rc::new(pack));
        st.paper = paper;
        st.fields = fields;
        st.groups = groups;
    }
    touch_session(app);
    set_hidden("work", false);
    set_hidden("exit", false);
    set_hidden("gate", true);
    place::init_library(app);
    clear_form(app);
}

/// Group fields by page and section. Blood culture cells also appear under
/// "Other diagnostic tests", as in the former `local.js` flow.
fn build_groups(fields: &[Field]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for (index, field) in fields.iter().enumerate() {
        match groups
            .iter_mut()
            .find(|g| g.page == field.page && g.title == field.section)
        {
            Some(group) => group.items.push(index),
            None => groups.push(Group {
                page: field.page,
                title: field.section.clone(),
                items: vec![index],
            }),
        }
    }
    if let Some(diagnostics) = groups.iter().position(|g| g.title == "Other diagnostic tests") {
        let culture = fields
            .iter()
            .enumerate()
            .filter(|(_, f)| f.id.starts_with("blood_culture_"))
            .map(|(index, _)| index);
        groups[diagnostics].items.extend(culture);
    }
    groups.sort_by_key(|g| g.page);
    groups
}

/// Clear the draft and return to the sign-in gate.
pub fn lock(app: &Shared, message: &str) {
    place::close_library(app);
    clear_timer(app);
    {
        let mut st = app.st.borrow_mut();
        st.pack = None;
        st.paper.clear();
        st.groups.clear();
        st.fields.clear();
    }
    clear_form(app);
    clear(&el::<HtmlElement>("entries"));
    clear(&el::<HtmlElement>("marks"));
    remove_attr(&el::<HtmlElement>("paper"), "src");
    set_hidden("work", true);
    set_hidden("exit", true);
    set_hidden("gate", false);
    set_text("loginError", message);
    let _ = el::<HtmlElement>("pass").focus();
}

/// Reset the DDRF and library draft. Used by Clear form and by sign in.
pub fn clear_form(app: &Shared) {
    place::reset_placements(app);
    app.st.borrow_mut().values.clear();
    sign::reset_signature(app);
    app.st.borrow_mut().suggested.clear();
    review::remove_photo(app);
    invalidate(app);
    el::<HtmlInputElement>("ddrfZoom").set_value("100");
    review::zoom_changed();
    let (has_groups, preview) = {
        let st = app.st.borrow();
        (!st.groups.is_empty(), st.extra.is_none())
    };
    if has_groups {
        review::show(app, 0, preview);
    }
}

/// Drop the cached PDF and reset the review checkbox. Called after each change.
pub fn invalidate(app: &Shared) {
    app.st.borrow_mut().export = None;
    el::<HtmlInputElement>("review").set_checked(false);
    set_text("status", "");
    update(app);
}

/// Refresh the counts and the enabled state of the buttons.
pub fn update(app: &Shared) {
    let (count, suggestions, pending) = {
        let st = app.st.borrow();
        let count = if st.extra.is_some() {
            st.edits.len()
        } else {
            st.values.len()
        };
        (count, st.suggested.len(), st.reading > 0)
    };
    set_hidden("jump", suggestions == 0);
    set_text(
        "count",
        &format!("{count} entries • {suggestions} highlighted suggestions"),
    );
    let reviewed = el::<HtmlInputElement>("review").checked();
    let save_disabled = count == 0 || !reviewed || pending;
    for id in ["save", "saveAs", "share"] {
        el::<web_sys::HtmlButtonElement>(id).set_disabled(save_disabled);
    }
    for id in ["capture", "browse"] {
        el::<web_sys::HtmlButtonElement>(id).set_disabled(pending);
    }
}

fn clear_timer(app: &Shared) {
    let id = std::mem::take(&mut app.st.borrow_mut().timer);
    window().clear_timeout_with_handle(id);
}

/// Restart the 30 minute session timer. Only runs while signed in.
pub fn touch_session(app: &Shared) {
    if app.st.borrow().pack.is_none() {
        return;
    }
    clear_timer(app);
    let callback = app.timer_cb.borrow();
    let Some(callback) = callback.as_ref() else {
        return;
    };
    let function: &Function = callback.as_ref().unchecked_ref();
    if let Ok(id) = window().set_timeout_with_callback_and_timeout_and_arguments_0(function, SESSION_MS) {
        app.st.borrow_mut().timer = id;
    }
}
