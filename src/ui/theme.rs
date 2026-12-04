use iced::{Border, Color};

/// Flat colours; every border is 1px and square.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub fg: Color,
    pub dim: Color,
    pub border: Color,
    pub accent: Color,
    pub selection: Color,
    pub hover: Color,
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
            },
            Variant::Light => Palette {
                bg: Color::from_rgb8(0xFA, 0xFA, 0xFA),
                fg: Color::from_rgb8(0x1A, 0x1A, 0x1C),
                dim: Color::from_rgb8(0x80, 0x80, 0x86),
                border: Color::from_rgb8(0xD0, 0xD0, 0xD4),
                accent: Color::from_rgb8(0x00, 0x66, 0xCC),
                selection: Color::from_rgb8(0xB3, 0xD7, 0xFF),
                hover: Color::from_rgb8(0xEC, 0xEC, 0xEE),
            },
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
