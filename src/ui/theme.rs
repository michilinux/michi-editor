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
    /// Bars and panels, one step above the editor background.
    pub surface: Color,
    pub fg: Color,
    pub dim: Color,
    /// The palette's secondary text.
    pub secondary: Color,
    /// Placeholders, shortcuts and the status bar's quiet items.
    pub faint: Color,
    /// A secondary button's fill: the palette's elevated surface.
    pub elevated: Color,
    pub border: Color,
    pub accent: Color,
    /// The identity orange as text. On the light theme the palette asks for a darker variant.
    pub accent_text: Color,
    pub error: Color,
    /// The identity orange mixed into the surface (20% on dark, 25% on light): the selected row.
    pub accent_tint: Color,
    pub selection: Color,
    /// The line numbers: the palette's active grey on dark; on light that grey would nearly vanish, so
    /// the dim text colour.
    pub gutter: Color,
    pub hover: Color,
    pub string: Color,
    pub number: Color,
    pub heading: Color,
}

/// A line icon (`currentColor` SVG) tinted `color`.
pub fn icon<'a>(bytes: &'static [u8], size: f32, color: Color) -> iced::widget::Svg<'a> {
    iced::widget::Svg::new(iced::widget::svg::Handle::from_memory(bytes))
        .width(size)
        .height(size)
        .style(move |_, _| iced::widget::svg::Style { color: Some(color) })
}

impl Palette {
    pub fn of(variant: Variant) -> Palette {
        // Michi Carbonfox (michilinux-pkgs/shared/themes). Syntax colours are the functional ones:
        // strings are success, numbers info, headings turquoise.
        match variant {
            Variant::Dark => Palette {
                bg: Color::from_rgb8(0x16, 0x16, 0x16),
                surface: Color::from_rgb8(0x28, 0x28, 0x28),
                fg: Color::from_rgb8(0xF2, 0xF4, 0xF8),
                dim: Color::from_rgb8(0xA8, 0xA8, 0xAA),
                secondary: Color::from_rgb8(0xDF, 0xDF, 0xE0),
                faint: Color::from_rgb8(0x8C, 0x8C, 0x8C),
                elevated: Color::from_rgb8(0x48, 0x48, 0x48),
                border: Color::from_rgb8(0x48, 0x48, 0x48),
                accent: Color::from_rgb8(0xFF, 0x9F, 0x43),
                accent_text: Color::from_rgb8(0xFF, 0x9F, 0x43),
                error: Color::from_rgb8(0xF8, 0x71, 0x71),
                accent_tint: Color::from_rgb8(0x53, 0x40, 0x2D),
                selection: Color::from_rgb8(0x52, 0x52, 0x53),
                gutter: Color::from_rgb8(0x52, 0x52, 0x53),
                hover: Color::from_rgb8(0x2A, 0x2A, 0x2A),
                string: Color::from_rgb8(0x25, 0xBE, 0x6A),
                number: Color::from_rgb8(0x78, 0xA9, 0xFF),
                heading: Color::from_rgb8(0x3D, 0xDB, 0xD9),
            },
            Variant::Light => Palette {
                bg: Color::from_rgb8(0xF4, 0xF4, 0xF2),
                surface: Color::from_rgb8(0xFF, 0xFF, 0xFF),
                fg: Color::from_rgb8(0x24, 0x24, 0x24),
                dim: Color::from_rgb8(0x62, 0x62, 0x62),
                secondary: Color::from_rgb8(0x62, 0x62, 0x62),
                faint: Color::from_rgb8(0x8A, 0x8A, 0x86),
                elevated: Color::from_rgb8(0xEA, 0xEA, 0xE8),
                border: Color::from_rgb8(0xC9, 0xC9, 0xC5),
                accent: Color::from_rgb8(0xFF, 0x9F, 0x43),
                accent_text: Color::from_rgb8(0xA8, 0x54, 0x00),
                error: Color::from_rgb8(0xB9, 0x1C, 0x1C),
                accent_tint: Color::from_rgb8(0xFF, 0xE7, 0xD0),
                selection: Color::from_rgb8(0xD8, 0xD8, 0xD4),
                gutter: Color::from_rgb8(0x62, 0x62, 0x62),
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
            Kind::Key => self.accent_text,
            Kind::Heading => self.heading,
        }
    }

    /// `kind_color` for every `Kind`, in the order the code view indexes them.
    pub fn kind_colors(&self) -> [Color; 6] {
        use Kind::*;
        [Comment, String, Number, Key, Heading, Punct].map(|k| self.kind_color(k))
    }

    /// The same 1px edge with rounded corners.
    pub fn rounded(&self, radius: f32) -> Border {
        Border {
            radius: radius.into(),
            ..self.edge()
        }
    }

    /// A soft dark halo around a modal. The renderer's blurred shadow paints over the content, so the halo is
    /// stacked rounded layers instead.
    pub fn halo<'a, M: 'a>(panel: impl Into<iced::Element<'a, M>>) -> iced::Element<'a, M> {
        let layer = |content: iced::Element<'a, M>, pad: f32, alpha: f32| -> iced::Element<'a, M> {
            iced::widget::container(content)
                .padding(pad)
                .style(move |_| iced::widget::container::Style {
                    background: Some(Color::from_rgba8(0, 0, 0, alpha).into()),
                    border: iced::border::rounded(10.0 + pad * 2.0),
                    ..Default::default()
                })
                .into()
        };
        layer(layer(layer(panel.into(), 4.0, 0.10), 4.0, 0.08), 4.0, 0.06)
    }

    pub fn edge(&self) -> Border {
        Border {
            color: self.border,
            width: 1.0,
            radius: 0.0.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orange_text_is_darker_only_on_the_light_theme() {
        let (dark, light) = (Palette::of(Variant::Dark), Palette::of(Variant::Light));
        assert_eq!(dark.accent_text, dark.accent);
        assert_ne!(light.accent_text, light.accent);
        assert_eq!(light.kind_color(Kind::Key), light.accent_text);
        for kind in [
            Kind::Comment,
            Kind::String,
            Kind::Number,
            Kind::Key,
            Kind::Heading,
            Kind::Punct,
        ] {
            assert_eq!(light.kind_colors()[kind as usize], light.kind_color(kind));
        }
    }

    /// WCAG contrast ratio between two colours.
    fn contrast(a: Color, b: Color) -> f32 {
        let luminance = |c: Color| {
            let linear = |x: f32| {
                if x <= 0.03928 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
        };
        let (hi, lo) = (luminance(a).max(luminance(b)), luminance(a).min(luminance(b)));
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn the_dark_secondary_text_is_clearly_dimmer_than_the_primary_and_still_legible() {
        let dark = Palette::of(Variant::Dark);
        let secondary = contrast(dark.dim, dark.surface);
        assert!(secondary >= 4.5, "too faint to read: {secondary:.2}");
        assert!(secondary <= 7.0, "not dimmer than the primary text: {secondary:.2}");
    }
}
