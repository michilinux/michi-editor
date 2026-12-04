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
        match variant {
            Variant::Dark => Palette {
                bg: Color::from_rgb8(0x14, 0x14, 0x16),
                fg: Color::from_rgb8(0xE6, 0xE6, 0xE6),
                dim: Color::from_rgb8(0x7A, 0x7A, 0x80),
                border: Color::from_rgb8(0x2E, 0x2E, 0x33),
                accent: Color::from_rgb8(0x4D, 0xA3, 0xFF),
                selection: Color::from_rgb8(0x26, 0x4F, 0x78),
                hover: Color::from_rgb8(0x20, 0x20, 0x24),
                string: Color::from_rgb8(0x8F, 0xCB, 0x7A),
                number: Color::from_rgb8(0xE5, 0xA0, 0x5B),
                heading: Color::from_rgb8(0xC5, 0x8B, 0xE8),
            },
            Variant::Light => Palette {
                bg: Color::from_rgb8(0xFA, 0xFA, 0xFA),
                fg: Color::from_rgb8(0x1A, 0x1A, 0x1C),
                dim: Color::from_rgb8(0x80, 0x80, 0x86),
                border: Color::from_rgb8(0xD0, 0xD0, 0xD4),
                accent: Color::from_rgb8(0x00, 0x66, 0xCC),
                selection: Color::from_rgb8(0xB3, 0xD7, 0xFF),
                hover: Color::from_rgb8(0xEC, 0xEC, 0xEE),
                string: Color::from_rgb8(0x1E, 0x7A, 0x34),
                number: Color::from_rgb8(0xB3, 0x5A, 0x00),
                heading: Color::from_rgb8(0x8A, 0x2B, 0xB5),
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
