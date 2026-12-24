//! Asks the laid-out interface where a scrolling list is: its bounds in its
//! window and how far it is scrolled. A drag that leaves one window for the
//! other uses it to find the rows under the pointer there, since the other
//! window gets no pointer events while the button is held. Also where a part
//! of a long page starts, to scroll to it.
use iced::advanced::widget::operation::{Operation, Outcome, Scrollable};
use iced::advanced::widget::{operate, Id};
use iced::{Rectangle, Task, Vector};

/// A scrolling list as laid out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    /// Where the list shows, in its window's coordinates.
    pub bounds: Rectangle,
    /// How far its content is scrolled down.
    pub offset: f32,
}

impl Area {
    /// A point of the window, as a distance from the top of the list's content,
    /// when the point is over the list.
    pub fn content_y(&self, at: iced::Point) -> Option<f32> {
        self.bounds.contains(at).then_some(at.y - self.bounds.y + self.offset)
    }
}

/// Where the scrollable with this id is, in whichever window has it.
pub fn scroll_area(id: Id) -> Task<Option<Area>> {
    operate(Find { id, found: None })
}

struct Find {
    id: Id,
    found: Option<Area>,
}

impl Operation<Option<Area>> for Find {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Option<Area>>)) {
        if self.found.is_none() {
            operate(self);
        }
    }

    fn scrollable(&mut self, id: Option<&Id>, bounds: Rectangle, _content: Rectangle, translation: Vector, _state: &mut dyn Scrollable) {
        if id == Some(&self.id) {
            self.found = Some(Area { bounds, offset: translation.y });
        }
    }

    fn finish(&self) -> Outcome<Option<Area>> {
        Outcome::Some(self.found)
    }
}

/// How far down the content of the scrollable `list` the container `target`
/// starts: where to scroll to bring it to the top.
pub fn place(list: Id, target: Id) -> Task<Option<f32>> {
    operate(Place { list, target, top: None, found: None })
}

struct Place {
    list: Id,
    target: Id,
    top: Option<f32>,
    found: Option<f32>,
}

impl Operation<Option<f32>> for Place {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Option<f32>>)) {
        if self.found.is_none() {
            operate(self);
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if let Some(top) = self.top.filter(|_| id == Some(&self.target)) {
            self.found = Some((bounds.y - top).max(0.0));
        }
    }

    fn scrollable(&mut self, id: Option<&Id>, _bounds: Rectangle, content: Rectangle, _translation: Vector, _state: &mut dyn Scrollable) {
        if id == Some(&self.list) {
            self.top = Some(content.y);
        }
    }

    fn finish(&self) -> Outcome<Option<f32>> {
        Outcome::Some(self.found)
    }
}

/// How far down the content of the scrollable `list` each of these containers starts.
pub fn places(list: Id, targets: Vec<Id>) -> Task<Vec<f32>> {
    operate(Places { list, top: None, found: vec![None; targets.len()], targets })
}

struct Places {
    list: Id,
    targets: Vec<Id>,
    top: Option<f32>,
    found: Vec<Option<f32>>,
}

impl Operation<Vec<f32>> for Places {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Vec<f32>>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if let (Some(top), Some(i)) = (self.top, id.and_then(|id| self.targets.iter().position(|t| t == id))) {
            self.found[i] = Some(bounds.y - top);
        }
    }

    fn scrollable(&mut self, id: Option<&Id>, _bounds: Rectangle, content: Rectangle, _translation: Vector, _state: &mut dyn Scrollable) {
        if id == Some(&self.list) {
            self.top = Some(content.y);
        }
    }

    fn finish(&self) -> Outcome<Vec<f32>> {
        Outcome::Some(self.found.iter().copied().flatten().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Point;

    #[test]
    fn a_point_over_the_list_is_measured_from_its_content_top() {
        let a = Area { bounds: Rectangle::new(Point::new(10.0, 100.0), iced::Size::new(200.0, 300.0)), offset: 40.0 };
        assert_eq!(a.content_y(Point::new(20.0, 100.0)), Some(40.0));
        assert_eq!(a.content_y(Point::new(20.0, 250.0)), Some(190.0));
        assert_eq!(a.content_y(Point::new(5.0, 250.0)), None, "left of it");
        assert_eq!(a.content_y(Point::new(20.0, 420.0)), None, "below it");
    }
}
