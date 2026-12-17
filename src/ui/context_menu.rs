//! The menu a right press over the text opens. It lists the editing actions and greys out the ones
//! that cannot act now, so it never offers what would do nothing.

use iced::widget::{Space, button, column, container, mouse_area, opaque, responsive, row, stack, text};
use iced::{Alignment, Element, Length, Padding, Point, Size, border};

use crate::app::Message;
use crate::i18n::{self, Key, Lang};
use crate::ui::code_view::Editor;
use crate::ui::theme::{Palette, icon};

const WIDTH: f32 = 200.0;
const ROW: f32 = 28.0;
/// The seven rows, the separator with its margins, and the border: the menu stays inside the window
/// with this height.
const HEIGHT: f32 = 7.0 * ROW + 9.0 + 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
}

/// Which items can act on the active buffer right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Availability {
    undo: bool,
    redo: bool,
    cut: bool,
    copy: bool,
    paste: bool,
    delete: bool,
    select_all: bool,
}

impl Availability {
    /// Undo and redo are not offered on a read-only buffer, and nothing that writes to one is either.
    /// Cut and delete need a selection, since without one they would remove the character at the cursor.
    pub fn of(editor: &Editor, read_only: bool) -> Availability {
        let selected = editor.selection().is_some();
        let editable = !read_only;
        Availability {
            undo: editable && editor.undo_steps() > 0,
            redo: editable && editor.redo_steps() > 0,
            cut: editable && selected,
            copy: selected,
            paste: editable,
            delete: editable && selected,
            select_all: true,
        }
    }

    pub fn allows(&self, item: Item) -> bool {
        match item {
            Item::Undo => self.undo,
            Item::Redo => self.redo,
            Item::Cut => self.cut,
            Item::Copy => self.copy,
            Item::Paste => self.paste,
            Item::Delete => self.delete,
            Item::SelectAll => self.select_all,
        }
    }
}

/// The menu with its top-left corner at `at`, moved in if it would run past the window's edge. The
/// window size is only known while laying out, so the position is worked out there.
pub fn view<'a>(at: Point, avail: Availability, p: &Palette, lang: Lang) -> Element<'a, Message> {
    let p = *p;
    let menu = responsive(move |size: Size| {
        let x = at.x.min(size.width - WIDTH).max(0.0);
        let y = at.y.min(size.height - HEIGHT).max(0.0);
        container(panel(avail, p, lang))
            .padding(Padding {
                top: y,
                left: x,
                ..Padding::ZERO
            })
            .into()
    });
    // A click anywhere else closes the menu, and the editor under it gets no click.
    let scrim = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
        .on_press(Message::ContextClose)
        .on_right_press(Message::ContextClose);
    stack![opaque(scrim), menu].into()
}

fn panel<'a>(avail: Availability, p: Palette, lang: Lang) -> Element<'a, Message> {
    let entry = |item: Item, key: Key, glyph: &'static [u8]| -> Element<'a, Message> {
        let enabled = avail.allows(item);
        button(
            row![
                icon(glyph, 14.0, if enabled { p.secondary } else { p.faint }),
                text(i18n::text(lang, key)).size(14)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fixed(ROW))
        .padding([5, 12])
        .on_press_maybe(enabled.then_some(Message::ContextItem(item)))
        .style(move |_, status| button::Style {
            background: (enabled && matches!(status, button::Status::Hovered | button::Status::Pressed))
                .then(|| p.hover.into()),
            text_color: if enabled { p.fg } else { p.dim },
            border: border::rounded(0),
            ..button::Style::default()
        })
        .into()
    };
    let separator =
        container(
            container(Space::new().height(1.0))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(p.border.into()),
                    ..container::Style::default()
                }),
        )
        .padding([4, 0]);

    let items = column![
        entry(Item::Undo, Key::Undo, include_bytes!("../../assets/ui/undo.svg")),
        entry(Item::Redo, Key::Redo, include_bytes!("../../assets/ui/redo.svg")),
        separator,
        entry(Item::Cut, Key::Cut, include_bytes!("../../assets/ui/cut.svg")),
        entry(Item::Copy, Key::Copy, include_bytes!("../../assets/ui/copy.svg")),
        entry(Item::Paste, Key::Paste, include_bytes!("../../assets/ui/paste.svg")),
        entry(Item::Delete, Key::Delete, include_bytes!("../../assets/ui/delete.svg")),
        entry(
            Item::SelectAll,
            Key::SelectAll,
            include_bytes!("../../assets/ui/select-all.svg")
        ),
    ];
    container(items)
        .width(WIDTH)
        // The border is 1px, so the rows inside must not paint over it.
        .padding(1)
        .style(move |_| container::Style {
            background: Some(p.surface.into()),
            border: iced::Border {
                color: p.border,
                ..p.edge()
            },
            ..container::Style::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::code_view::Document;

    /// An editor over `text` with the cursor at its start, as a freshly opened file has it.
    fn editor(text: &str) -> Editor {
        Editor::new(Document::from_text(text))
    }

    #[test]
    fn nothing_to_undo_or_redo_in_a_new_buffer() {
        let a = Availability::of(&editor("abc"), false);
        assert!(!a.allows(Item::Undo));
        assert!(!a.allows(Item::Redo));
    }

    #[test]
    fn cut_copy_and_delete_need_a_selection() {
        let mut e = editor("abc");
        let a = Availability::of(&e, false);
        assert!(!a.allows(Item::Cut) && !a.allows(Item::Copy) && !a.allows(Item::Delete));
        e.perform(crate::ui::code_view::Action::SelectAll);
        let a = Availability::of(&e, false);
        assert!(a.allows(Item::Cut) && a.allows(Item::Copy) && a.allows(Item::Delete));
    }

    #[test]
    fn a_read_only_buffer_offers_only_copy_and_select_all() {
        let mut e = editor("abc");
        e.perform(crate::ui::code_view::Action::SelectAll);
        let a = Availability::of(&e, true);
        assert!(a.allows(Item::Copy) && a.allows(Item::SelectAll));
        for item in [Item::Undo, Item::Redo, Item::Cut, Item::Paste, Item::Delete] {
            assert!(!a.allows(item), "{item:?} writes, so it is not offered");
        }
    }

    #[test]
    fn undo_and_redo_follow_the_history() {
        let mut e = editor("");
        e.perform(crate::ui::code_view::Action::Insert('a'));
        assert!(Availability::of(&e, false).allows(Item::Undo));
        assert!(!Availability::of(&e, false).allows(Item::Redo));
        e.perform(crate::ui::code_view::Action::Undo);
        assert!(!Availability::of(&e, false).allows(Item::Undo));
        assert!(Availability::of(&e, false).allows(Item::Redo));
    }
}
