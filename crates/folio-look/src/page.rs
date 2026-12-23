//! The look of folio's page over a kit: its text styles, the surfaces of its parts, its spacing,
//! and where the accent colour is used. [`Page::of`] gives folio's own; a host that shows the
//! page in its window changes what it wants (`Host::restyle` in folio-ui).

use rune::{Color, El, TextStyle};
use rune_kit::Kit;

use crate::theme::Tokens;

/// The text styles of the page. A style has its own size, line height and weight; the `_strong`
/// ones stand beside their plain ones, so a host that changes a size changes both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Texts {
    /// The title of the page.
    pub title: TextStyle,
    /// The title of a section.
    pub section: TextStyle,
    /// The title of a block.
    pub block: TextStyle,
    /// The words of a block, and the fields they are written in.
    pub body: TextStyle,
    /// Messages, the TL;DR, an own answer, what holds Done.
    pub small: TextStyle,
    /// The question of a decision and the labels of its options.
    pub small_strong: TextStyle,
    /// Quotes, reasons, statuses, refusals.
    pub note: TextStyle,
    pub note_strong: TextStyle,
}

/// A box of the page. The border takes no room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub fill: Color,
    pub border: Color,
    /// The width of the border on each side: top, right, bottom, left.
    pub border_widths: [f32; 4],
    pub radius: f32,
    /// The room inside: left and right, top and bottom.
    pub padding: [f32; 2],
}

impl Surface {
    /// A box with no border.
    pub const fn plain(fill: Color, radius: f32, padding: [f32; 2]) -> Surface {
        Surface {
            fill,
            border: Color::TRANSPARENT,
            border_widths: [0.0; 4],
            radius,
            padding,
        }
    }

    /// The same box with nothing drawn: a row that is not the chosen one.
    pub fn clear(self) -> Surface {
        Surface::plain(Color::TRANSPARENT, self.radius, self.padding)
    }

    /// `el` as this box.
    pub fn on(self, el: El) -> El {
        el.px(self.padding[0])
            .py(self.padding[1])
            .radius(self.radius)
            .fill(self.fill)
            .border_sides(self.border_widths, self.border)
    }
}

/// The room between the parts of the page, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spacing {
    /// The widest the text column gets.
    pub column_width: f32,
    /// Around the page, beside the footer, and before the host's side column.
    pub page: f32,
    /// Between the head, the host's part after it, and the document.
    pub parts: f32,
    /// Between the lines of the head: the title, notices, the TL;DR.
    pub head: f32,
    /// Between sections, and between blocks with no section.
    pub blocks: f32,
    /// Between a section's title and its blocks.
    pub section: f32,
    /// Between the parts of a block, of a decision, of a suggestion.
    pub block: f32,
    /// Before a block's words; the mark of what is new stands there.
    pub block_inset: f32,
    /// The width of that mark.
    pub mark: f32,
    /// Between the quote, the messages and the reply of a thread; between the TL;DR's lines.
    pub lines: f32,
    /// Between the options of a decision, and other lines that belong together.
    pub tight: f32,
    /// Between things in one row: a sign and its words, buttons.
    pub inline: f32,
    /// Between a row's words and what stands apart at its end.
    pub apart: f32,
    /// Inside the capsule that says who decided: left and right, top and bottom.
    pub pill: [f32; 2],
    /// Above and below the footer's words, and before its button.
    pub footer: f32,
}

/// The colours of the main button: Done, and the button that sends or saves a field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MainButton {
    pub fill: Color,
    pub ink: Color,
}

/// The look of the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    pub text: Texts,
    pub space: Spacing,
    /// The list of a decision's options.
    pub decision: Surface,
    /// The chosen option in it; the other options have its room and draw nothing.
    pub option: Surface,
    /// An open thread. One with a new answer has its border in the accent colour.
    pub thread: Surface,
    /// A closed thread, folded to a line.
    pub folded: Surface,
    /// A suggestion in a thread.
    pub suggestion: Surface,
    pub tldr: Surface,
    /// The marks of a choice: the check, «recommended», the capsule of what the person chose.
    pub choice: Color,
    /// `None`: the kit's neutral button.
    pub main: Option<MainButton>,
}

impl Page {
    /// folio's own page in a theme.
    pub fn of(t: &Tokens, k: &Kit) -> Page {
        let (c, ty) = (&k.c, &k.ty);
        Page {
            text: Texts {
                title: ty.body_medium,
                section: ty.ui_medium,
                block: ty.body_medium,
                body: ty.body,
                small: ty.small,
                small_strong: ty.small_medium,
                note: ty.text_xsmall,
                note_strong: ty.text_xsmall_medium,
            },
            space: Spacing {
                column_width: 880.0,
                page: 24.0,
                parts: 18.0,
                head: 10.0,
                blocks: 16.0,
                section: 10.0,
                block: 6.0,
                block_inset: 10.0,
                mark: 3.0,
                lines: 4.0,
                tight: 2.0,
                inline: 6.0,
                apart: 8.0,
                pill: [10.0, 4.0],
                footer: 12.0,
            },
            decision: Surface::plain(c.layer_01, 10.0, [4.0, 4.0]),
            option: Surface::plain(c.layer_02, 6.0, [8.0, 6.0]),
            thread: Surface {
                border: t.look,
                border_widths: [0.0, 0.0, 0.0, 3.0],
                ..Surface::plain(c.surface_raised_base, 8.0, [10.0, 10.0])
            },
            folded: Surface::plain(c.layer_01, 8.0, [10.0, 6.0]),
            suggestion: Surface::plain(c.layer_01, 6.0, [8.0, 8.0]),
            tldr: Surface::plain(c.layer_01, 10.0, [12.0, 12.0]),
            choice: t.accent,
            main: None,
        }
    }
}
