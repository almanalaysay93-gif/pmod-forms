//! DOM helpers. Element ids and classes match index.html and style.css.

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    CanvasRenderingContext2d, Document, Element, Event, EventTarget, HtmlCanvasElement, HtmlElement, Node,
    ScrollIntoViewOptions, ScrollLogicalPosition,
};

pub fn window() -> web_sys::Window {
    web_sys::window().expect("window")
}

pub fn document() -> Document {
    window().document().expect("document")
}

/// Element by id. Panics when the page is missing the element.
pub fn el<T: JsCast>(id: &str) -> T {
    document()
        .get_element_by_id(id)
        .unwrap_or_else(|| panic!("missing #{id}"))
        .dyn_into::<T>()
        .unwrap_or_else(|_| panic!("#{id} has the wrong element type"))
}

pub fn query<T: JsCast>(selector: &str) -> Option<T> {
    document().query_selector(selector).ok().flatten()?.dyn_into::<T>().ok()
}

pub fn make<T: JsCast>(tag: &str) -> T {
    document()
        .create_element(tag)
        .expect("create element")
        .dyn_into::<T>()
        .expect("element type")
}

pub fn text(value: &str) -> web_sys::Text {
    document().create_text_node(value)
}

/// Attach a listener. The closure lives for the page, so it is leaked on purpose.
pub fn listen<T: AsRef<EventTarget> + ?Sized, F: FnMut(Event) + 'static>(target: &T, name: &str, f: F) {
    let callback = Closure::<dyn FnMut(Event)>::new(f);
    target
        .as_ref()
        .add_event_listener_with_callback(name, callback.as_ref().unchecked_ref())
        .expect("add listener");
    callback.forget();
}

pub fn clear(node: &Node) {
    while let Some(child) = node.first_child() {
        let _ = node.remove_child(&child);
    }
}

pub fn set_hidden(id: &str, hidden: bool) {
    el::<HtmlElement>(id).set_hidden(hidden);
}

pub fn set_text(id: &str, value: &str) {
    el::<HtmlElement>(id).set_text_content(Some(value));
}

pub fn set_style(node: &HtmlElement, property: &str, value: &str) {
    let _ = node.style().set_property(property, value);
}

pub fn set_attr(node: &Element, name: &str, value: &str) {
    let _ = node.set_attribute(name, value);
}

pub fn remove_attr(node: &Element, name: &str) {
    let _ = node.remove_attribute(name);
}

pub fn option(label: &str, value: &str) -> HtmlElement {
    let node: HtmlElement = make("option");
    node.set_text_content(Some(label));
    set_attr(&node, "value", value);
    node
}

/// Child elements in document order.
pub fn children(node: &Element) -> Vec<Element> {
    let list = node.children();
    (0..list.length()).filter_map(|i| list.item(i)).collect()
}

pub fn center_into_view(node: &HtmlElement) {
    let options = ScrollIntoViewOptions::new();
    options.set_block(ScrollLogicalPosition::Center);
    node.scroll_into_view_with_scroll_into_view_options(&options);
}

pub fn context_2d(canvas: &HtmlCanvasElement) -> CanvasRenderingContext2d {
    canvas
        .get_context("2d")
        .expect("2d context")
        .expect("2d context")
        .dyn_into()
        .expect("2d context type")
}

pub fn confirm(message: &str) -> bool {
    window().confirm_with_message(message).unwrap_or(false)
}
