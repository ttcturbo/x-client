//! The Logs page (src/components/LogsView.tsx): the game log as it arrives, the crash banner,
//! Kill logs / Errors only filters (remembered), auto-scroll, Copy and Clear; and the launch
//! overlay (XLoadingOverlay: progress, what it is doing, Cancel).

use crate::shell::Shell;
use crate::theme::*;
use crate::ui_prefs;
use gpui::{
    ClipboardItem, Context, FontWeight, IntoElement, ScrollStrategy, SharedString, UniformListScrollHandle, div, prelude::*, relative,
    uniform_list,
};
use serde_json::Value;
use std::sync::LazyLock;
use std::time::Duration;
use xclient_core::{game_log, js};

/// As many lines as the React view keeps, and as many as it draws.
const MAX_LINES: usize = 8000;
const MAX_RENDER_LINES: usize = 1500;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    All,
    Kills,
    Errors,
}

pub struct LogLine {
    pub time: SharedString,
    pub text: SharedString,
    pub level: SharedString,
    pub kill: bool,
    pub error: bool,
}

pub struct LogsState {
    pub lines: Vec<LogLine>,
    pub filter: Filter,
    pub auto_scroll: bool,
    pub crashed: bool,
    pub copied: bool,
    user_scrolled: bool,
    pub military: bool,
    scroll: UniformListScrollHandle,
}

/// Error lines plus the exception / stack-trace lines that follow them (isErrorLogLine).
pub fn is_error_line(level: &str, text: &str) -> bool {
    static R: LazyLock<[regex::Regex; 4]> = LazyLock::new(|| {
        [
            js::regex(r"\b(ERROR|FATAL|SEVERE)\b", false),
            js::regex(r"\b[\w.$]*(Exception|Error)\b(:|$)", false),
            js::regex(r"^\s*(at [\w.$<>]+\(|Caused by:|\.\.\. \d+ more)", false),
            js::regex(r"\b(exit code|exited with code)\s*-?\d+", true),
        ]
    });
    level == "error" || R.iter().any(|r| r.is_match(text))
}

/// `toLocaleTimeString` with two-digit hour / minute / second, 12- or 24-hour.
pub fn format_time(iso: &str, military: bool) -> String {
    let Ok(t) = chrono::DateTime::parse_from_rfc3339(iso) else { return String::new() };
    let local = t.with_timezone(&chrono::Local);
    local.format(if military { "%H:%M:%S" } else { "%I:%M:%S %p" }).to_string()
}

impl LogsState {
    pub fn load() -> Self {
        let kills = ui_prefs::get_bool(ui_prefs::KILL_LOGS);
        let errors = !kills && ui_prefs::get_bool(ui_prefs::ERRORS_ONLY);
        let mut me = Self {
            lines: vec![],
            filter: if kills { Filter::Kills } else if errors { Filter::Errors } else { Filter::All },
            auto_scroll: true,
            crashed: false,
            copied: false,
            user_scrolled: false,
            military: xclient_core::appearance::load_appearance(&crate::data::app_data())["militaryTime"] == serde_json::Value::Bool(true),
            scroll: UniformListScrollHandle::new(),
        };
        for e in game_log::get_logs() {
            me.push(&e);
        }
        me
    }

    pub fn push(&mut self, entry: &Value) {
        let text = js::or_empty(entry.get("text"));
        let level = js::or_empty(entry.get("level"));
        self.lines.push(LogLine {
            time: format_time(&js::or_empty(entry.get("time")), self.military).into(),
            kill: game_log::is_kill_log_line(&text),
            error: is_error_line(&level, &text),
            text: text.into(),
            level: level.into(),
        });
        if self.lines.len() > MAX_LINES {
            self.lines.drain(..self.lines.len() - MAX_LINES);
        }
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Indexes of the lines the filter keeps.
    pub fn filtered(&self) -> Vec<usize> {
        let keep = |l: &LogLine| match self.filter {
            Filter::All => true,
            Filter::Kills => l.kill,
            Filter::Errors => l.error,
        };
        self.lines.iter().enumerate().filter(|(_, l)| keep(l)).map(|(i, _)| i).collect()
    }

    /// Kill logs and Errors only exclude each other, and both are remembered.
    pub fn set_filter(&mut self, f: Filter) {
        self.filter = f;
        ui_prefs::set_bool(ui_prefs::KILL_LOGS, f == Filter::Kills);
        ui_prefs::set_bool(ui_prefs::ERRORS_ONLY, f == Filter::Errors);
    }

    /// Scrolled to within 40 px of the end (or nothing to scroll).
    fn at_bottom(&self) -> bool {
        let st = self.scroll.0.borrow();
        let max = st.base_handle.max_offset().height;
        -st.base_handle.offset().y >= max - px(40.)
    }
}

fn level_color(l: &LogLine) -> gpui::Rgba {
    if l.kill {
        return accent_bright();
    }
    match l.level.as_ref() {
        "error" => danger(),
        "warn" => gpui::rgb(0xfbbf24),
        "debug" => text_mute(),
        _ => text_dim(),
    }
}

fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

impl Shell {
    fn copy_logs(&mut self, cx: &mut Context<Self>) {
        let st = &self.logs;
        // Errors only is copied from the view; otherwise latest.log and the crash report, as
        // the Electron main process does (with or without the kill filter).
        let text = if st.filter == Filter::Errors {
            st.filtered().iter().map(|&i| st.lines[i].text.as_ref()).collect::<Vec<_>>().join("\n")
        } else {
            let game_dir = crate::data::app_data().join(".xclient").to_string_lossy().into_owned();
            js::or_empty(game_log::copy_logs(&game_dir, st.filter == Filter::Kills).get("text"))
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.logs.copied = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1600)).await;
            let _ = this.update(cx, |this, cx| {
                this.logs.copied = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn clear_logs(&mut self, cx: &mut Context<Self>) {
        game_log::clear_logs();
        self.logs.clear();
        self.logs.crashed = false;
        cx.notify();
    }
}

fn check(id: &'static str, label: &'static str, on: bool, cx: &mut Context<Shell>, f: impl Fn(&mut Shell, bool) + 'static) -> impl IntoElement {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(12.))
        .text_color(text_dim())
        .cursor_pointer()
        .child(
            div()
                .size(px(14.))
                .rounded(px(3.))
                .border_1()
                .border_color(if on { accent() } else { line_strong() })
                .when(on, |d| d.bg(accent()))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(10.))
                .text_color(on_accent())
                .when(on, |d| d.child("\u{2713}")),
        )
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            f(this, !on);
            cx.notify();
        }))
}

fn button(id: &'static str, label: impl Into<SharedString>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .px(px(12.))
        .py(px(5.))
        .rounded(px(6.))
        .border_1()
        .border_color(line())
        .text_size(px(12.))
        .cursor_pointer()
        .hover(|s| s.bg(bg_hover()))
        .child(label.into())
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    // The wheel moved the list since the last frame: keep following only if it's at the end.
    if shell.logs.user_scrolled {
        shell.logs.user_scrolled = false;
        shell.logs.auto_scroll = shell.logs.at_bottom();
    }
    let st = &shell.logs;
    let filtered = st.filtered();
    let shown: Vec<usize> = filtered[filtered.len().saturating_sub(MAX_RENDER_LINES)..].to_vec();
    if st.auto_scroll && !shown.is_empty() {
        st.scroll.scroll_to_item(shown.len() - 1, ScrollStrategy::Bottom);
    }

    let total = st.len();
    let kills = st.lines.iter().filter(|l| l.kill).count();
    let mut meta = match st.filter {
        Filter::Kills => format!("{} ({kills} matched)", plural(filtered.len(), "kill line")),
        Filter::Errors => format!("{} of {total}", plural(filtered.len(), "error line")),
        Filter::All => format!("{total} lines"),
    };
    if shown.len() < filtered.len() {
        meta.push_str(&format!(" \u{b7} showing last {MAX_RENDER_LINES}"));
    }
    if let Some(p) = crate::applog::path() {
        meta.push_str(&format!(" \u{b7} launcher log: {}", p.display()));
    }
    let (live, on) = if shell.game_running {
        ("LIVE", true)
    } else if st.crashed {
        ("CRASHED", false)
    } else {
        ("IDLE", false)
    };
    // .logs-live (.on: green with a dot; .crash: red text)
    let badge = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .px(px(10.))
        .py(px(3.))
        .rounded(px(R_SM))
        .border_1()
        .text_size(crate::ui::rem(0.68))
        .font_weight(FontWeight::SEMIBOLD)
        .when(on, |d| d.border_color(alpha(success(), 0.38)).bg(alpha(success(), 0.14)).text_color(success()).child(div().size(px(6.)).rounded_full().bg(success())))
        .when(!on, |d| d.border_color(line()).bg(bg_panel()).text_color(if st.crashed { gpui::rgb(0xfca5a5) } else { text_mute() }))
        .child(live);

    let mut page = div().size_full().flex().flex_col().gap(px(10.));
    if st.crashed {
        let report = st.lines.iter().any(|l| {
            let t = l.text.to_lowercase();
            t.contains("crash report") || t.contains("minecraft crashed")
        });
        page = page.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .p(px(12.))
                .rounded(px(8.))
                .bg(gpui::rgba(0xef44441f))
                .border_1()
                .border_color(danger())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(13.)).font_weight(FontWeight::BOLD).child("Minecraft crashed"))
                        .child(div().text_size(px(12.)).text_color(text_dim()).child(format!(
                            "Exit was unexpected. Scroll the log for the crash report{}.",
                            if report { " (report loaded)" } else { " / latest.log tail" }
                        ))),
                )
                .child(button("dismiss-crash", "Dismiss").on_click(cx.listener(|this, _, _, cx| {
                    this.logs.crashed = false;
                    cx.notify();
                }))),
        );
    }

    let filter = st.filter;
    page = page.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .min_w_0()
                    .text_size(px(12.))
                    .text_color(text_mute())
                    .child(badge)
                    .child(div().truncate().child(meta)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(12.))
                    .child(check("filter-kills", "Kill logs", filter == Filter::Kills, cx, |s, on| {
                        s.logs.set_filter(if on { Filter::Kills } else { Filter::All })
                    }))
                    .child(check("filter-errors", "Errors only", filter == Filter::Errors, cx, |s, on| {
                        s.logs.set_filter(if on { Filter::Errors } else { Filter::All })
                    }))
                    .child(check("auto-scroll", "Auto-scroll", st.auto_scroll, cx, |s, on| s.logs.auto_scroll = on))
                    .child(button("copy-logs", if st.copied { "Copied" } else { "Copy" }).on_click(cx.listener(|this, _, _, cx| this.copy_logs(cx))))
                    .child(button("clear-logs", "Clear").on_click(cx.listener(|this, _, _, cx| this.clear_logs(cx)))),
            ),
    );

    let empty = if total == 0 {
        Some("Minecraft logs will appear here when you hit Play. If the game crashes, the crash report is pasted here automatically.")
    } else if filtered.is_empty() && filter == Filter::Errors {
        Some("No errors so far.")
    } else if filtered.is_empty() && filter == Filter::Kills {
        Some("No kill / death lines matched yet. Looking for chat lines like \u{201c}was slain by\u{201d}, \u{201c}died\u{201d}, \u{201c}killed\u{201d}, and similar Minecraft death messages.")
    } else {
        None
    };
    let console = div().flex_1().min_h_0().px(px(16.)).py(px(14.)).rounded(px(R_MD)).bg(bg_void()).border_1().border_color(line());
    let console = match empty {
        Some(msg) => console.child(div().px(px(8.)).py(px(24.)).font_family("Consolas").text_size(crate::ui::rem(0.78)).text_color(text_mute()).child(msg)),
        None => console.child(
            uniform_list(
                "log-lines",
                shown.len(),
                cx.processor(move |this: &mut Shell, range: std::ops::Range<usize>, _, _| {
                    range
                        .filter_map(|r| shown.get(r).and_then(|&i| this.logs.lines.get(i)))
                        .map(|l| {
                            div()
                                .flex()
                                .gap(px(10.))
                                .h(crate::ui::rem(0.78 * 1.5))
                                .whitespace_nowrap()
                                .child(div().flex_none().w(px(72.)).text_color(text_mute()).child(l.time.clone()))
                                .child(div().min_w_0().truncate().text_color(level_color(l)).child(if l.text.is_empty() { " ".into() } else { l.text.clone() }))
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .size_full()
            .font_family("Consolas")
            .text_size(crate::ui::rem(0.78))
            .track_scroll(st.scroll.clone())
            .on_scroll_wheel(cx.listener(|this, _, _, cx| {
                this.logs.user_scrolled = true;
                cx.notify();
            })),
        ),
    };
    page.child(console)
}

pub fn launch_overlay(shell: &Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    let (pct, label) = (&shell.progress.0, &shell.progress.1);
    let label: SharedString = if label.is_empty() { "Launching Minecraft\u{2026}".into() } else { label.clone() };
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::rgba(0x060609c7))
        .child(
            div()
                .w(px(420.))
                .p(px(24.))
                .flex()
                .flex_col()
                .gap(px(14.))
                .rounded(px(12.))
                .bg(bg_elevated())
                .border_1()
                .border_color(line_strong())
                .child(div().text_size(px(40.)).font_weight(FontWeight::BLACK).text_color(accent()).child("X"))
                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(label))
                .child(
                    div()
                        .h(px(6.))
                        .w_full()
                        .rounded_full()
                        .bg(line())
                        .child(div().h_full().rounded_full().bg(accent()).w(relative((pct / 100.0).clamp(0.0, 1.0) as f32))),
                )
                .child(
                    div().flex().justify_between().items_center().child(div().text_size(px(12.)).text_color(text_mute()).child(format!("{}%", pct.round()))).child(
                        div()
                            .id("cancel-launch")
                            .px(px(12.))
                            .py(px(6.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(line())
                            .text_size(px(12.))
                            .cursor_pointer()
                            .hover(|s| s.bg(bg_hover()))
                            .child("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_launch(cx))),
                    ),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_lines_like_react() {
        assert!(is_error_line("error", "anything"));
        assert!(is_error_line("info", "[12:00:00] [Render thread/ERROR]: oops"));
        assert!(is_error_line("info", "java.lang.NullPointerException: x"));
        assert!(is_error_line("info", "java.lang.IllegalStateException"));
        assert!(is_error_line("info", "\tat net.minecraft.Foo.bar(Foo.java:1)"));
        assert!(is_error_line("info", "Caused by: java.io.IOException"));
        assert!(is_error_line("info", "\t... 12 more"));
        assert!(is_error_line("info", "Process exited with code -1"));
        assert!(!is_error_line("info", "Loading 25 mods"));
        assert!(!is_error_line("info", "error-free run"), "lowercase isn't a level");
        assert!(!is_error_line("warn", "ErrorProne config loaded"));
    }

    #[test]
    fn time_format() {
        let t = format_time("2026-11-30T03:48:07.245Z", true);
        assert_eq!(t.len(), 8, "{t}");
        assert!(format_time("2026-11-30T03:48:07.245Z", false).ends_with('M'));
        assert_eq!(format_time("not a time", true), "");
    }
}
