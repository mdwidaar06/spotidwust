//! Reporting a bug: a page on GitHub with the form filled in as far as the app
//! can. The person writes the rest there and sends it, or doesn't: the app
//! itself sends nothing.
use super::App;

/// Where the reports go.
const ISSUES: &str = "https://github.com/mdwidaar06/spotidwust/issues/new";

/// The page to open. It says what it runs on and how it's set, and nothing
/// about the account, the music or the computer's files.
pub fn page(app: &App) -> String {
    let p = &app.prefs;
    let about = [
        ("Version", env!("CARGO_PKG_VERSION").to_string()),
        ("System", format!("{} ({})", system(std::env::consts::OS), std::env::consts::ARCH)),
        ("Player", app.engine.engine.label().to_string()),
        ("Design", format!("{}, {}, {}", p.design.label(), p.look.label(), p.shade.label())),
        ("Performance", p.performance.label().to_string()),
    ];
    filled(&about)
}

fn system(os: &str) -> &str {
    match os {
        "windows" => "Windows",
        "macos" => "Mac",
        "linux" => "Linux",
        other => other,
    }
}

fn filled(about: &[(&str, String)]) -> String {
    let about: String = about.iter().map(|(what, is)| format!("- {what}: {is}\n")).collect();
    let body = format!("**What happened?**\n\n\n**What did you do just before?**\n\n\n**What should have happened?**\n\n\nA picture helps: drop it in here.\n\n---\n{about}");
    format!("{ISSUES}?title={}&body={}", encoded("Bug: "), encoded(&body))
}

/// As it has to be written in an address.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_is_one_address_with_everything_in_it() {
        let page = filled(&[("Version", "1.2.3".into()), ("Design", "New & é".into())]);
        assert!(page.starts_with("https://github.com/mdwidaar06/spotidwust/issues/new?title=Bug%3A%20&body=%2A%2AWhat%20happened%3F"));
        assert!(page.ends_with("-%20Version%3A%201.2.3%0A-%20Design%3A%20New%20%26%20%C3%A9%0A"), "{page}");
        assert!(page.is_ascii() && page.len() < 2000 && page.matches('&').count() == 1);
    }
}
