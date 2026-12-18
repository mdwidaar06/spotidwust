//! The top right of the title bar, as in Spotify: the friend activity
//! button and the account button (your profile picture), and the account
//! menu that grows out of it.
use super::{icon, icon_button, key_of, scene, tip_for, BOLD, GAP, SEMIBOLD};
use crate::app::account::{initial, Acc};
use crate::app::{App, Message, Pnl};
use crate::gfx::glass;
use crate::prefs::Panel;
use crate::ui::icons::Icon;
use crate::ui::theme;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::widget::{button, column, container, image, mouse_area, opaque, row, space, stack, text, Space};
use iced::{window, Alignment, Background, Border, Color, ContentFit, Element, Event, Length, Padding, Point, Rectangle, Size, Vector};

/// The account menu's width.
const MENU_WIDTH: f32 = 264.0;
/// The picture inside the 32 px button: the bead shows as a ring around it.
const BUTTON_AVATAR: f32 = 26.0;

/// The friend activity button and the account button, side by side.
pub fn top_bar(app: &App) -> Element<'_, Message> {
    let friends_open = app.prefs.panel == Some(Panel::Friends) && !app.panel.full;
    let friends = icon_button(Icon::Users, "Friend activity", Message::Panel(Pnl::Toggle(Panel::Friends)), friends_open);
    row![friends, account_button(app)].spacing(theme::S1).align_y(Alignment::Center).into()
}

/// Who is signed in, as the button and the menu show it.
fn display_name(app: &App) -> &str {
    match app.user_name.as_deref() {
        Some(n) if !n.trim().is_empty() => n,
        // Signed in, with no display name set: the account id.
        _ if app.auth.web => app.me_id.as_deref().unwrap_or("Signed in"),
        _ => "Not signed in",
    }
}

fn signed_in(app: &App) -> bool {
    app.auth.web || app.demo
}

fn account_button(app: &App) -> Element<'_, Message> {
    let open = app.account.menu.is_some();
    let name = display_name(app);
    let pic: Element<'_, Message> = if signed_in(app) { avatar(app, app.account.image.as_deref(), name, BUTTON_AVATAR) } else { icon(Icon::CircleUserRound, theme::ICON_PLAYER + 2.0, theme::DIM) };
    let content = container(pic).center(32);
    let anchored = Element::new(Anchor { content: super::bead("account", 16.0, open, content), held: open, on_press: |b| Message::Account(Acc::Open(b)) });
    tip_for(anchored, name)
}

/// Stand-in colours for people without a picture: quiet, and white text reads on all of them.
const STAND_INS: [Color; 6] = [
    Color::from_rgb(0.40, 0.35, 0.74),
    Color::from_rgb(0.18, 0.50, 0.58),
    Color::from_rgb(0.68, 0.36, 0.28),
    Color::from_rgb(0.27, 0.49, 0.34),
    Color::from_rgb(0.62, 0.30, 0.52),
    Color::from_rgb(0.38, 0.44, 0.56),
];

fn stand_in(name: &str) -> Color {
    let h = name.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    STAND_INS[h as usize % STAND_INS.len()]
}

/// A round profile picture from the image cache, or the first letter of the
/// name on a quiet colour while there's none.
pub fn avatar<'a>(app: &'a App, url: Option<&str>, name: &str, size: f32) -> Element<'a, Message> {
    match url.and_then(|u| app.covers.get(u)).cloned() {
        Some(h) => image(h).width(size).height(size).content_fit(ContentFit::Cover).border_radius(size / 2.0).into(),
        None => {
            let bg = stand_in(name);
            container(text(initial(name)).size((size * 0.44).round()).font(BOLD).color(Color::WHITE))
                .center(size)
                .style(move |_| container::Style { background: Some(Background::Color(bg)), border: Border { radius: (size / 2.0).into(), ..Border::default() }, ..container::Style::default() })
                .into()
        }
    }
}

/// The account menu, under the account button, while it's open.
pub fn menu(app: &App) -> Option<Element<'_, Message>> {
    let at = app.account.menu?;
    let name = display_name(app);
    let detail = if app.demo {
        Some("Demo account".to_string())
    } else if app.auth.web {
        app.account.detail()
    } else {
        Some("Sign in from the start page".to_string())
    };
    let pic: Element<'_, Message> = if signed_in(app) { avatar(app, app.account.image.as_deref(), name, 40.0) } else { container(icon(Icon::CircleUserRound, 28.0, theme::DIM)).center(40).into() };
    let mut who = column![text(name).size(theme::T_LABEL).font(SEMIBOLD).wrapping(text::Wrapping::None)].spacing(1).width(Length::Fill).clip(true);
    if let Some(d) = detail {
        who = who.push(text(d).size(theme::T_SMALL).color(theme::DIM).wrapping(text::Wrapping::None));
    }
    let head = row![pic, who].spacing(theme::S3).align_y(Alignment::Center).padding(Padding { top: theme::S1, right: theme::S2, bottom: theme::S2, left: theme::S2 });

    let mut col = column![head, super::controls::divider()].spacing(2);
    if signed_in(app) {
        col = col.push(entry(Icon::CircleUserRound, "Account", Some(Icon::ExternalLink), false, Acc::Account));
        if app.account.profile.is_some() {
            col = col.push(entry(Icon::User, "Profile", Some(Icon::ExternalLink), false, Acc::Profile));
        }
        let friends_open = app.prefs.panel == Some(Panel::Friends) && !app.panel.full;
        col = col.push(entry(Icon::Users, "Friend activity", None, friends_open, Acc::FriendActivity));
    }
    col = col.push(entry(Icon::Settings, "Settings", None, false, Acc::Settings));
    if signed_in(app) {
        col = col.push(container(super::controls::divider()).padding([theme::S1, 0.0]));
        // Hold to confirm, as on the Settings page.
        let sign_out = row![icon(Icon::LogOut, theme::ICON_ROW, theme::DIM), crate::ui::hold::hold("Sign out", Message::SignOut).danger(true)].spacing(theme::S3).align_y(Alignment::Center);
        col = col.push(container(sign_out).padding(Padding { top: 2.0, right: theme::S1, bottom: 2.0, left: theme::S2 }));
    }

    let card = container(col).padding(theme::S2).width(MENU_WIDTH);
    let card: Element<'_, Message> = if theme::clean() { card.style(theme::popup).into() } else { glass::glass(key_of("popover-account"), super::controls::POPOVER_GLASS, scene(), card).into() };
    // It grows out of the bottom of the button, and lines up with its right edge.
    let origin = Point::new(at.center_x(), at.y + at.height);
    let card = crate::ui::grow::grow(opaque(card), origin, app.motion_on());
    let right = (app.window_size.width - (at.x + at.width)).max(GAP);
    let placed = container(card).align_right(Length::Fill).padding(Padding { top: at.y + at.height + theme::S1 + 2.0, right, bottom: 0.0, left: 0.0 });
    let close = Message::Account(Acc::Close);
    let scrim = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(close.clone()).on_right_press(close).interaction(mouse::Interaction::Idle);
    Some(stack![scrim, placed].into())
}

/// A menu row: icon, label, and a mark on the right (opens in the browser,
/// or a tick while that panel is open).
fn entry<'a>(i: Icon, label: &'a str, trailing: Option<Icon>, on: bool, msg: Acc) -> Element<'a, Message> {
    let accent = theme::accent();
    let mut line = row![icon(i, theme::ICON_ROW, if on { accent } else { theme::DIM }), text(label).size(theme::T_BODY).color(if on { accent } else { theme::TEXT }), space::horizontal()]
        .spacing(theme::S3)
        .align_y(Alignment::Center);
    if let Some(t) = trailing {
        line = line.push(icon(t, 14.0, theme::FAINT));
    }
    if on {
        line = line.push(icon(Icon::Check, 14.0, accent));
    }
    button(line).width(Length::Fill).padding([7.0, theme::S2]).style(super::controls::menu_row(false)).on_press(Message::Account(msg)).into()
}

/// Wraps the account button, bead and all, and when it's pressed reports
/// where it is in the window, so the menu opens under it.
struct Anchor<'a> {
    content: Element<'a, Message>,
    /// The bead inside is held on (the menu is open).
    held: bool,
    on_press: fn(Rectangle) -> Message,
}

impl Widget<Message, iced::Theme, iced::Renderer> for Anchor<'_> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &iced::Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if !self.held && matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            // A held bead stops following the pointer, so once the menu
            // closes it may still think the pointer is over it: look again.
            let moved = Event::Mouse(mouse::Event::CursorMoved { position: cursor.position().unwrap_or(Point::ORIGIN) });
            self.content.as_widget_mut().update(tree, &moved, layout, cursor, renderer, clipboard, shell, viewport);
        }
        self.content.as_widget_mut().update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
        if shell.is_event_captured() {
            return;
        }
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            if cursor.is_over(layout.bounds()) {
                // The title bar doesn't scroll: these are window coordinates.
                shell.publish((self.on_press)(layout.bounds()));
                shell.capture_event();
            }
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            self.content.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
        }
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(tree, layout, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stand_in_colours_stay_the_same_for_a_name() {
        assert_eq!(stand_in("Demo"), stand_in("Demo"));
        let all: std::collections::HashSet<String> = ["Ada", "Bo", "Cy", "Dee", "Eli", "Fay", "Gus", "Hal"].iter().map(|n| format!("{:?}", stand_in(n))).collect();
        assert!(all.len() >= 3, "names spread over the colours");
    }
}
