//! Small pieces the pages share: a boxed list that is filled again when
//! its lines change, a flat icon button, a row's icon.

use std::cell::RefCell;

use adw::prelude::*;

/// A boxed list (libadwaita's `.boxed-list`) under a group's title, whose
/// rows are made again only when the lines it shows change, so a status
/// that says the same thing every second never rebuilds (nor moves the
/// focus of) what is on screen.
pub(crate) struct Section<T: PartialEq + Clone> {
    pub(crate) group: adw::PreferencesGroup,
    pub(crate) list: gtk::ListBox,
    shown: RefCell<Option<Vec<T>>>,
}

impl<T: PartialEq + Clone> Section<T> {
    /// A section titled `title` (none for an untitled group).
    pub(crate) fn new(title: &str) -> Section<T> {
        let group = adw::PreferencesGroup::builder().title(title).build();
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
        group.add(&list);
        Section { group, list, shown: RefCell::default() }
    }

    /// Shows `lines`, each drawn by `row`; hidden when there are none.
    /// Returns whether the rows were made again.
    pub(crate) fn show(&self, lines: &[T], row: impl Fn(&T) -> gtk::Widget) -> bool {
        self.group.set_visible(!lines.is_empty());
        if self.shown.borrow().as_deref() == Some(lines) {
            return false;
        }
        self.list.remove_all();
        for l in lines {
            self.list.append(&row(l));
        }
        self.shown.replace(Some(lines.to_vec()));
        true
    }
}

/// A flat, round icon button with a tooltip (its accessible name too).
pub(crate) fn icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    let b = gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "circular"])
        .build();
    b.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    b
}

/// A row's leading icon, dimmed as GNOME's lists draw them.
pub(crate) fn row_icon(icon: &str) -> gtk::Image {
    gtk::Image::builder().icon_name(icon).css_classes(["dim-label"]).build()
}

/// A page: a header bar with `title`, and `content` scrolled and kept to
/// a readable width.
pub(crate) fn page(title: &str, tag: &str, content: &impl IsA<gtk::Widget>) -> (adw::NavigationPage, adw::ToolbarView) {
    let clamp = adw::Clamp::builder().maximum_size(600).child(content).build();
    let scroller = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&clamp).build();
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&scroller));
    let page = adw::NavigationPage::builder().title(title).tag(tag).child(&view).build();
    (page, view)
}

/// The vertical box of a page's groups, with GNOME's margins.
pub(crate) fn column() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(24)
        .margin_top(12)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build()
}
