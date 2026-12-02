//! A single-line text box (GPUI 0.2 has none): click to focus, type, Backspace / Delete, arrows,
//! Home / End, Ctrl+A (select all, then typing replaces), Ctrl+C / X / V, Enter submits,
//! Escape clears. Pages watch it through `InputEvent`.

use crate::theme::*;
use gpui::{
    App, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, IntoElement, KeyDownEvent, MouseButton, Render, SharedString, Window, div,
    prelude::*, px,
};

pub enum InputEvent {
    Changed,
    Submit,
}

pub struct TextInput {
    text: String,
    /// Byte offset of the caret.
    cursor: usize,
    all_selected: bool,
    placeholder: SharedString,
    focus: FocusHandle,
}

impl EventEmitter<InputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextInput {
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self { text: String::new(), cursor: 0, all_selected: false, placeholder: placeholder.into(), focus: cx.focus_handle() }
    }

    pub fn set_placeholder(&mut self, text: &str) {
        if self.placeholder.as_ref() != text {
            self.placeholder = text.to_string().into();
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.text != text {
            self.text = text.to_string();
            self.cursor = self.text.len();
            self.all_selected = false;
            cx.emit(InputEvent::Changed);
            cx.notify();
        }
    }

    fn prev(&self) -> usize {
        self.text[..self.cursor].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn next(&self) -> usize {
        self.text[self.cursor..].chars().next().map_or(self.cursor, |c| self.cursor + c.len_utf8())
    }

    fn insert(&mut self, s: &str, cx: &mut Context<Self>) {
        // Single line: line breaks from a paste become spaces.
        let s = s.replace(['\r', '\n'], " ");
        if self.all_selected {
            self.text.clear();
            self.cursor = 0;
            self.all_selected = false;
        }
        self.text.insert_str(self.cursor, &s);
        self.cursor += s.len();
        cx.emit(InputEvent::Changed);
        cx.notify();
    }

    fn delete_range(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from < to {
            self.text.replace_range(from..to, "");
            self.cursor = from;
            cx.emit(InputEvent::Changed);
        }
        cx.notify();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let ctrl = k.modifiers.control || k.modifiers.platform;
        if ctrl {
            match k.key.as_str() {
                "a" => {
                    self.all_selected = !self.text.is_empty();
                    self.cursor = self.text.len();
                    cx.notify();
                }
                "c" | "x" => {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.text.clone()));
                    if k.key == "x" {
                        self.set_text("", cx);
                    }
                }
                "v" => {
                    if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        self.insert(&t, cx);
                    }
                }
                _ => {}
            }
            return;
        }
        match k.key.as_str() {
            "backspace" => {
                if self.all_selected {
                    self.set_text("", cx);
                } else {
                    let from = self.prev();
                    self.delete_range(from, self.cursor, cx);
                }
            }
            "delete" => {
                if self.all_selected {
                    self.set_text("", cx);
                } else {
                    let to = self.next();
                    self.delete_range(self.cursor, to, cx);
                }
            }
            "left" => {
                self.all_selected = false;
                self.cursor = self.prev();
                cx.notify();
            }
            "right" => {
                self.all_selected = false;
                self.cursor = self.next();
                cx.notify();
            }
            "home" => {
                self.all_selected = false;
                self.cursor = 0;
                cx.notify();
            }
            "end" => {
                self.all_selected = false;
                self.cursor = self.text.len();
                cx.notify();
            }
            "enter" => cx.emit(InputEvent::Submit),
            "escape" => self.set_text("", cx),
            _ => {
                if let Some(c) = k.key_char.as_deref().filter(|c| !c.is_empty() && !c.chars().any(char::is_control)) {
                    self.insert(c, cx);
                }
            }
        }
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let mut field = div()
            .id("text-input")
            .track_focus(&self.focus)
            .flex()
            .items_center()
            .h(px(32.))
            .px(px(10.))
            .rounded(px(6.))
            .bg(bg_void())
            .border_1()
            .border_color(if focused { accent() } else { line() })
            .text_size(px(13.))
            .cursor_text()
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus);
                    this.cursor = this.text.len();
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| this.on_key(ev, cx)));
        if self.text.is_empty() {
            if focused {
                field = field.child(div().w(px(1.)).h(px(16.)).bg(text()));
            }
            return field.child(div().text_color(text_mute()).child(self.placeholder.clone()));
        }
        let (before, after) = self.text.split_at(self.cursor);
        if self.all_selected {
            return field.child(div().bg(accent_soft()).child(self.text.clone()));
        }
        field.child(div().whitespace_nowrap().child(before.to_string())).children(focused.then(|| div().w(px(1.)).h(px(16.)).bg(text()))).child(div().whitespace_nowrap().child(after.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn typing_editing_and_events(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|_, cx| TextInput::new("Search", cx));
        let changes = std::rc::Rc::new(std::cell::Cell::new(0));
        let c2 = changes.clone();
        cx.update(|_, app| {
            app.subscribe(&input, move |_, ev: &InputEvent, _| {
                if matches!(ev, InputEvent::Changed) {
                    c2.set(c2.get() + 1);
                }
            })
            .detach();
        });
        cx.update(|window, app| window.focus(&input.focus_handle(app)));
        cx.simulate_input("sodium");
        input.read_with(cx, |i, _| assert_eq!(i.text(), "sodium"));
        cx.simulate_keystrokes("backspace left left delete");
        input.read_with(cx, |i, _| assert_eq!(i.text(), "sodu"));
        cx.simulate_keystrokes("home x");
        input.read_with(cx, |i, _| assert_eq!(i.text(), "xsodu"));
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input("é");
        input.read_with(cx, |i, _| assert_eq!(i.text(), "é"));
        cx.simulate_keystrokes("backspace");
        input.read_with(cx, |i, _| assert_eq!(i.text(), ""));
        assert!(changes.get() >= 8, "{}", changes.get());
        cx.simulate_input("abc");
        cx.simulate_keystrokes("escape");
        input.read_with(cx, |i, _| assert_eq!(i.text(), ""));
    }
}
