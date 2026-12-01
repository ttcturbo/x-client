//! Microsoft sign-in, as msmc's Electron window does it: Microsoft's page in an embedded
//! browser (WebView2), and the `code` from the redirect to `oauth20_desktop.srf`.
//!
//! The browser window runs in a helper process (this exe with `--ms-login`) so its event loop
//! never meets GPUI's. It prints `CODE <code>`, or `ERR <msmc error code>` when closed.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

const CLIENT_ID: &str = "00000000402b5328";
const REDIRECT: &str = "https://login.live.com/oauth20_desktop.srf";

/// msmc's `createLink()` with `prompt=select_account` (always ask which account).
pub fn login_url() -> String {
    format!(
        "https://login.live.com/oauth20_authorize.srf?client_id={CLIENT_ID}&response_type=code&redirect_uri={}&scope=XboxLive.signin%20offline_access&prompt=select_account&mkt=en-US",
        "https%3A%2F%2Flogin.live.com%2Foauth20_desktop.srf"
    )
}

/// The `code` query value of a redirect URL; None for any other page.
pub fn code_from_redirect(url: &str) -> Option<Option<String>> {
    let rest = url.strip_prefix(REDIRECT)?;
    let query = rest.split_once('?').map(|(_, q)| q).unwrap_or("");
    let query = query.split('#').next().unwrap_or("");
    Some(query.split('&').find_map(|kv| kv.strip_prefix("code=")).map(|c| percent_decode(c)))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
                out.push(b'%');
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Ask the helper for a code (blocks until the window answers or closes).
pub fn get_code() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = Command::new(exe).arg("--ms-login").stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| {
        crate::applog::error(&format!("sign-in window didn't start: {e}"));
        e.to_string()
    })?;
    // Whatever the helper says on stderr (a WebView2 failure, a panic) goes to the launcher log.
    if let Some(err) = child.stderr.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                crate::applog::warn(&format!("sign-in window: {line}"));
            }
        });
    }
    let out = child.stdout.take().ok_or("no output")?;
    let mut answer = Err("error.gui.closed".to_string());
    for line in BufReader::new(out).lines().map_while(Result::ok) {
        if let Some(c) = line.strip_prefix("CODE ") {
            answer = Ok(c.trim().to_string());
            break;
        }
        if let Some(e) = line.strip_prefix("ERR ") {
            answer = Err(e.trim().to_string());
            break;
        }
    }
    let status = child.wait();
    match &answer {
        Ok(_) => crate::applog::info("sign-in window returned a code"),
        Err(e) => crate::applog::info(&format!("sign-in window returned {e} (exit {:?})", status.ok().and_then(|s| s.code()))),
    }
    answer
}

/// `--ms-login`: show the window and print the answer.
pub fn run_helper() {
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::window::WindowBuilder;
    use wry::WebViewBuilder;

    #[derive(Debug)]
    enum Done {
        Code(String),
    }

    let event_loop = EventLoopBuilder::<Done>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("X Client: Sign in with Microsoft")
        .with_inner_size(tao::dpi::LogicalSize::new(520.0, 700.0))
        .build(&event_loop)
        .expect("sign-in window");
    let webview = WebViewBuilder::new()
        .with_url(login_url())
        .with_background_color((5, 5, 8, 255))
        .with_navigation_handler(move |url| match code_from_redirect(&url) {
            // The redirect page itself is blank: stop there and hand the code back.
            Some(code) => {
                let _ = proxy.send_event(Done::Code(code.unwrap_or_default()));
                false
            }
            None => true,
        })
        .build(&window)
        .expect("WebView2");

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let _ = &webview;
        match event {
            Event::UserEvent(Done::Code(code)) => {
                if code.is_empty() {
                    println!("ERR error.gui.closed");
                } else {
                    println!("CODE {code}");
                }
                *flow = ControlFlow::Exit;
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                println!("ERR error.gui.closed");
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_code() {
        assert_eq!(code_from_redirect("https://login.live.com/oauth20_desktop.srf?code=M.C5_BAY.2.U.abc%2Dd&lc=1033"), Some(Some("M.C5_BAY.2.U.abc-d".into())));
        assert_eq!(code_from_redirect("https://login.live.com/oauth20_desktop.srf?error=access_denied"), Some(None));
        assert_eq!(code_from_redirect("https://login.live.com/oauth20_authorize.srf?x=1"), None);
        assert!(login_url().contains("redirect_uri=https%3A%2F%2Flogin.live.com%2Foauth20_desktop.srf"));
    }
}
