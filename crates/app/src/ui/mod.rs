pub mod bounce;
pub mod drawer;
pub mod drop;
pub mod edge;
pub mod glide;
pub mod grab;
pub mod grow;
pub mod hold;
pub mod icons;
pub mod lights;
pub mod line;
pub mod lyric;
pub mod probe;
pub mod picker;
pub mod progress;
pub mod pull;
pub mod rise;
pub mod sheet;
pub mod slide;
pub mod slider;
pub mod spring;
pub mod stagger;
pub mod switch;
pub mod theme;
pub mod touch;
pub mod trail;
pub mod typeface;
pub mod unfold;

/// Writes the methods of a wrapper widget that only hand on to its `content`,
/// the one child in its tree: `pass_on!(size, children, diff, …)` inside the
/// `impl Widget`. `size` stands for `size_hint` too.
macro_rules! pass_on {
    (@size) => {
        fn size(&self) -> iced::Size<iced::Length> {
            self.content.as_widget().size()
        }

        fn size_hint(&self) -> iced::Size<iced::Length> {
            self.content.as_widget().size_hint()
        }
    };
    (@children) => {
        fn children(&self) -> Vec<iced::advanced::widget::Tree> {
            vec![iced::advanced::widget::Tree::new(&self.content)]
        }
    };
    (@diff) => {
        fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
            tree.diff_children(std::slice::from_ref(&self.content));
        }
    };
    (@layout) => {
        fn layout(&mut self, tree: &mut iced::advanced::widget::Tree, renderer: &iced::Renderer, limits: &iced::advanced::layout::Limits) -> iced::advanced::layout::Node {
            self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
        }
    };
    (@operate) => {
        fn operate(&mut self, tree: &mut iced::advanced::widget::Tree, layout: iced::advanced::Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn iced::advanced::widget::Operation) {
            self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
        }
    };
    (@mouse_interaction) => {
        fn mouse_interaction(
            &self,
            tree: &iced::advanced::widget::Tree,
            layout: iced::advanced::Layout<'_>,
            cursor: iced::mouse::Cursor,
            viewport: &iced::Rectangle,
            renderer: &iced::Renderer,
        ) -> iced::mouse::Interaction {
            self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
        }
    };
    (@overlay) => {
        fn overlay<'b>(
            &'b mut self,
            tree: &'b mut iced::advanced::widget::Tree,
            layout: iced::advanced::Layout<'b>,
            renderer: &iced::Renderer,
            viewport: &iced::Rectangle,
            translation: iced::Vector,
        ) -> Option<iced::advanced::overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
            self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
        }
    };
    ($($method:ident),+) => {
        $(crate::ui::pass_on!(@$method);)+
    };
}
pub(crate) use pass_on;
