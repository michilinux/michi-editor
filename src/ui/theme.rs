use iced::{Border, Color};

use crate::syntax::Kind;

/// Flat colours; every border is 1px and square.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub bg: Color,
    pub fg: Color,
    pub dim: Color,
    pub border: Color,
    pub accent: Color,
    pub selection: Color,
    pub hover: Color,
    pub string: Color,
    pub number: Color,
    pub heading: Color,
}

impl Palette {
    pub fn of(variant: Variant) -> Palette {
        // Michi Carbonfox (michilinux-pkgs/shared/themes). Syntax colours are the functional ones:
        // strings are success, numbers info, headings turquoise.
        match variant {
            Variant::Dark => Palette {
                bg: Color::from_rgb8(0x16, 0x16, 0x16),
                fg: Color::from_rgb8(0xF2, 0xF4, 0xF8),
                // The secondary text (#DFDFE0) at 60% over the background, so the gutter and
                // punctuation sit visibly below the primary text.
                dim: Color::from_rgb8(0x8F, 0x8F, 0x90),
                border: Color::from_rgb8(0x48, 0x48, 0x48),
                accent: Color::from_rgb8(0xFF, 0x9F, 0x43),
                selection: Color::from_rgb8(0x52, 0x52, 0x53),
                hover: Color::from_rgb8(0x2A, 0x2A, 0x2A),
                string: Color::from_rgb8(0x25, 0xBE, 0x6A),
                number: Color::from_rgb8(0x78, 0xA9, 0xFF),
                heading: Color::from_rgb8(0x3D, 0xDB, 0xD9),
            },
            Variant::Light => Palette {
                bg: Color::from_rgb8(0xF4, 0xF4, 0xF2),
                fg: Color::from_rgb8(0x24, 0x24, 0x24),
                dim: Color::from_rgb8(0x62, 0x62, 0x62),
                border: Color::from_rgb8(0xC9, 0xC9, 0xC5),
                // The palette allows a darker orange for small text on light backgrounds.
                accent: Color::from_rgb8(0xA8, 0x54, 0x00),
                selection: Color::from_rgb8(0xD8, 0xD8, 0xD4),
                hover: Color::from_rgb8(0xE5, 0xE5, 0xE2),
                string: Color::from_rgb8(0x16, 0x86, 0x4A),
                number: Color::from_rgb8(0x28, 0x68, 0xB2),
                heading: Color::from_rgb8(0x16, 0x8F, 0x8D),
            },
        }
    }

    pub fn kind_color(&self, kind: Kind) -> Color {
        match kind {
            Kind::Comment | Kind::Punct => self.dim,
            Kind::String => self.string,
            Kind::Number => self.number,
            Kind::Key => self.accent,
            Kind::Heading => self.heading,
        }
    }

    pub fn edge(&self) -> Border {
        Border {
            color: self.border,
            width: 1.0,
            radius: 0.0.into(),
        }
    }
}
