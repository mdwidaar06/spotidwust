//! The account button at the top right: who is signed in, with their
//! profile picture, and a small menu (Account, Profile, Friend activity,
//! Settings, Sign out).
use super::{App, Message, Page, Pnl};
use crate::prefs::Panel;
use iced::{Rectangle, Task};
use serde_json::Value;

/// Spotify's account page.
pub const ACCOUNT_URL: &str = "https://www.spotify.com/account/overview/";

/// What `/me` says about the account, beyond the name and id the app
/// already keeps (`App::user_name`, `App::me_id`).
#[derive(Debug, Default)]
pub struct Account {
    /// The profile picture: the smallest that's at least 64 px.
    pub image: Option<String>,
    /// "Premium", "Free"…
    pub plan: Option<String>,
    /// Only with the `user-read-email` scope, which the app doesn't ask for.
    pub email: Option<String>,
    /// Their open.spotify.com page.
    pub profile: Option<String>,
    /// The menu, open under the button at these bounds (window coordinates).
    pub menu: Option<Rectangle>,
}

impl Account {
    /// Reads a `/me` answer.
    pub fn read(me: &Value) -> Account {
        let text = |v: &Value| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let plan = text(&me["product"]).map(|p| match p.as_str() {
            "premium" => "Premium".to_string(),
            "free" | "open" => "Free".to_string(),
            _ => {
                let mut c = p.chars();
                c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
            }
        });
        let profile = text(&me["external_urls"]["spotify"])
            .filter(|u| u.starts_with("https://"))
            .or_else(|| text(&me["id"]).map(|id| format!("https://open.spotify.com/user/{}", urlencoding_lite(&id))));
        Account { image: avatar_url(&me["images"]), plan, email: text(&me["email"]), profile, menu: None }
    }

    /// The second line under the name in the menu.
    pub fn detail(&self) -> Option<String> {
        let parts: Vec<&str> = [self.plan.as_deref(), self.email.as_deref()].into_iter().flatten().collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
}

/// The smallest picture that's at least 64 px, else the biggest there is.
/// Spotify lists sizes biggest first, sometimes without sizes at all.
pub fn avatar_url(images: &Value) -> Option<String> {
    let list = images.as_array()?;
    let sized: Vec<(u64, &str)> = list.iter().filter_map(|i| Some((i["width"].as_u64().unwrap_or(0), i["url"].as_str().filter(|u| u.starts_with("https://"))?))).collect();
    sized
        .iter()
        .filter(|(w, _)| *w >= 64)
        .min_by_key(|(w, _)| *w)
        .or_else(|| sized.iter().max_by_key(|(w, _)| *w))
        .map(|(_, u)| u.to_string())
}

/// Spotify user ids are letters and digits, sometimes with dots, dashes or
/// underscores; anything else is percent-encoded for the profile link.
fn urlencoding_lite(id: &str) -> String {
    id.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// The first letter of a name, for the picture's stand-in.
pub fn initial(name: &str) -> String {
    name.trim().chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into())
}

#[derive(Debug, Clone)]
pub enum Acc {
    /// The button was pressed, at these bounds: open the menu, or close it.
    Open(Rectangle),
    Close,
    Account,
    Profile,
    FriendActivity,
    Settings,
    /// The address to give Spotify, to paste there.
    CopyRedirect,
}

impl From<Acc> for Message {
    fn from(a: Acc) -> Self {
        Message::Account(a)
    }
}

impl App {
    pub(super) fn account_update(&mut self, msg: Acc) -> Task<Message> {
        if !matches!(msg, Acc::Open(_)) {
            self.account.menu = None;
        }
        match msg {
            Acc::Open(bounds) => {
                if self.account.menu.take().is_none() {
                    self.account.menu = Some(bounds);
                    self.ctl.popover = None;
                    self.menu = None;
                }
            }
            Acc::Close => {}
            Acc::CopyRedirect => {
                self.toast("Copied. Paste it as the redirect URI in Spotify's dashboard.");
                return iced::clipboard::write(self.auth.redirect_uri.clone());
            }
            Acc::Account => return self.update(Message::OpenUrl(ACCOUNT_URL.into())),
            Acc::Profile => {
                if let Some(url) = self.account.profile.clone() {
                    return self.update(Message::OpenUrl(url));
                }
            }
            Acc::FriendActivity => return self.update(Message::Panel(Pnl::Toggle(Panel::Friends))),
            Acc::Settings => return self.update(Message::Go(Page::Settings)),
        }
        Task::none()
    }

    /// After `/me`: keep the picture, plan and profile link, and load the picture.
    pub(super) fn account_from_me(&mut self, me: &Value) -> Task<Message> {
        let menu = self.account.menu.take();
        self.account = Account { menu, ..Account::read(me) };
        match self.account.image.clone() {
            Some(url) => self.cover(&url, crate::covers::THUMB_PX),
            None => Task::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_account_from_me() {
        let me = json!({
            "id": "example.user",
            "display_name": "Example User",
            "product": "premium",
            "external_urls": { "spotify": "https://open.spotify.com/user/example.user" },
            "images": [
                { "url": "https://example.com/big.jpg", "width": 300, "height": 300 },
                { "url": "https://example.com/small.jpg", "width": 64, "height": 64 }
            ]
        });
        let a = Account::read(&me);
        assert_eq!(a.image.as_deref(), Some("https://example.com/small.jpg"));
        assert_eq!(a.plan.as_deref(), Some("Premium"));
        assert_eq!(a.email, None);
        assert_eq!(a.profile.as_deref(), Some("https://open.spotify.com/user/example.user"));
        assert_eq!(a.detail().as_deref(), Some("Premium"));

        // Little to go on: no pictures, no link, an odd plan.
        let a = Account::read(&json!({ "id": "a b", "product": "student", "email": "x@example.com", "images": [] }));
        assert_eq!(a.image, None);
        assert_eq!(a.plan.as_deref(), Some("Student"));
        assert_eq!(a.profile.as_deref(), Some("https://open.spotify.com/user/a%20b"));
        assert_eq!(a.detail().as_deref(), Some("Student · x@example.com"));
        assert_eq!(Account::read(&json!({})).detail(), None);
        assert_eq!(Account::read(&json!({ "product": "free" })).plan.as_deref(), Some("Free"));
    }

    #[test]
    fn picks_a_picture_big_enough_for_the_button() {
        let pick = |v: Value| avatar_url(&v);
        assert_eq!(pick(json!([{ "url": "https://e.com/640", "width": 640 }, { "url": "https://e.com/300", "width": 300 }, { "url": "https://e.com/64", "width": 64 }])).as_deref(), Some("https://e.com/64"));
        assert_eq!(pick(json!([{ "url": "https://e.com/40", "width": 40 }, { "url": "https://e.com/32", "width": 32 }])).as_deref(), Some("https://e.com/40"));
        assert_eq!(pick(json!([{ "url": "https://e.com/any" }])).as_deref(), Some("https://e.com/any"), "no sizes");
        assert_eq!(pick(json!([{ "url": "file:///x", "width": 64 }])), None);
        assert_eq!(pick(json!(null)), None);
    }

    #[test]
    fn the_stand_in_shows_the_first_letter() {
        assert_eq!(initial("demo"), "D");
        assert_eq!(initial("  émile"), "É");
        assert_eq!(initial(""), "?");
    }
}
