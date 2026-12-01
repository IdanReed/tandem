//! Upstream's colours: the 20-colour palette in its light and dark variants
//! (`core/ui/views/Themes.kt`), the theme greys (`Themes.kt` and the Android
//! `contrast*` attributes in `res/values/styles.xml`), and the colour maths
//! the charts use (`platform/gui/Color.kt`, `utils/ColorUtils.mixColors`).
//!
//! The page follows `prefers-color-scheme`, so every colour that depends on
//! a habit is emitted twice, as `--name-l` / `--name-d` custom properties on a
//! `.tv` element; `app.css` maps them to `--name` for the active scheme.

use std::fmt::Write;

use habits_domain::PaletteColor;

/// An opaque sRGB colour, `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u32);

impl Rgb {
    fn channels(self) -> [f64; 3] {
        [
            ((self.0 >> 16) & 0xff) as f64 / 255.0,
            ((self.0 >> 8) & 0xff) as f64 / 255.0,
            (self.0 & 0xff) as f64 / 255.0,
        ]
    }

    fn from_channels(c: [f64; 3]) -> Rgb {
        let to = |v: f64| ((v * 255.0).round().clamp(0.0, 255.0)) as u32;
        Rgb((to(c[0]) << 16) | (to(c[1]) << 8) | to(c[2]))
    }

    pub fn hex(self) -> String {
        format!("#{:06x}", self.0)
    }

    /// Upstream `Color.luminosity`.
    pub fn luminosity(self) -> f64 {
        let [r, g, b] = self.channels();
        0.21 * r + 0.72 * g + 0.07 * b
    }

    /// Upstream `Color.contrast`.
    pub fn contrast(self, other: Rgb) -> f64 {
        let ratio = (self.luminosity() + 0.05) / (other.luminosity() + 0.05);
        if ratio >= 1.0 { ratio } else { 1.0 / ratio }
    }

    /// Upstream `Color.blendWith`: `weight` of `other`.
    pub fn blend_with(self, other: Rgb, weight: f64) -> Rgb {
        let a = self.channels();
        let b = other.channels();
        Rgb::from_channels(std::array::from_fn(|i| {
            a[i] * (1.0 - weight) + b[i] * weight
        }))
    }

    /// Upstream `ColorUtils.mixColors(self, other, amount)`: `amount` of
    /// `self`, truncated per channel like the Android original.
    pub fn mix(self, other: Rgb, amount: f32) -> Rgb {
        let ch = |c: u32, shift: u32| ((c >> shift) & 0xff) as f32;
        let mut out = 0;
        for shift in [16, 8, 0] {
            let v = ch(self.0, shift) * amount + ch(other.0, shift) * (1.0 - amount);
            out |= ((v as u32) & 0xff) << shift;
        }
        Rgb(out)
    }
}

/// The colours of one scheme.
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    /// Core `Theme.cardBackgroundColor`.
    pub card: Rgb,
    /// Core `Theme.lowContrastTextColor` (OFF squares).
    pub low: Rgb,
    /// Core `Theme.mediumContrastTextColor` (GREY squares, axis text).
    pub medium: Rgb,
    /// Android `contrast20` (chart grids, empty bars).
    pub contrast20: Rgb,
    /// Android `contrast60` (secondary text, archived habits).
    pub contrast60: Rgb,
    palette: [u32; 20],
}

impl Theme {
    /// Core `Theme.color(paletteIndex)`; out-of-range indices are black (light)
    /// or white (dark), as upstream.
    pub fn color(&self, color: PaletteColor) -> Rgb {
        usize::try_from(color.0)
            .ok()
            .and_then(|i| self.palette.get(i))
            .map_or(
                if self.is_dark() {
                    Rgb(0xffffff)
                } else {
                    Rgb(0)
                },
                |&c| Rgb(c),
            )
    }

    fn is_dark(&self) -> bool {
        self.card.luminosity() < 0.5
    }

    /// The day-number colour on a history square of colour `square`
    /// (upstream `HistoryChart.drawSquare`).
    pub fn square_text(&self, square: Rgb) -> Rgb {
        let c1 = square.contrast(self.card);
        let c2 = square.contrast(self.medium);
        if c1 > c2 { self.card } else { self.medium }
    }
}

/// Upstream `LightTheme` (core) with the Android light `contrast*` greys.
pub const LIGHT: Theme = Theme {
    card: Rgb(0xfafafa),
    low: Rgb(0xe0e0e0),
    medium: Rgb(0x9e9e9e),
    contrast20: Rgb(0xe0e0e0),
    contrast60: Rgb(0x9e9e9e),
    palette: [
        0xD32F2F, 0xE64A19, 0xF57C00, 0xFF8F00, 0xF9A825, 0xAFB42B, 0x7CB342, 0x388E3C, 0x00897B,
        0x00ACC1, 0x039BE5, 0x1976D2, 0x303F9F, 0x5E35B1, 0x8E24AA, 0xD81B60, 0x5D4037, 0x424242,
        0x757575, 0x9E9E9E,
    ],
};

/// Upstream `DarkTheme` (core) with the Android dark `contrast*` greys.
pub const DARK: Theme = Theme {
    card: Rgb(0x303030),
    low: Rgb(0x424242),
    medium: Rgb(0x9e9e9e),
    contrast20: Rgb(0x424242),
    contrast60: Rgb(0x9e9e9e),
    palette: [
        0xEF9A9A, 0xFFAB91, 0xFFCC80, 0xFFECB3, 0xFFF59D, 0xE6EE9C, 0xC5E1A5, 0x69F0AE, 0x80CBC4,
        0x80DEEA, 0x81D4FA, 0x64B5F6, 0x9FA8DA, 0xB39DDB, 0xCE93D8, 0xF48FB1, 0xBCAAA4, 0xF5F5F5,
        0xE0E0E0, 0x9E9E9E,
    ],
};

/// Builds a `style` attribute value of `--name-l` / `--name-d` pairs.
#[derive(Default)]
pub struct Vars(String);

impl Vars {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `--name-l` and `--name-d`, computed from each theme.
    pub fn with(mut self, name: &str, f: impl Fn(&Theme) -> Rgb) -> Self {
        let _ = write!(
            self.0,
            "--{name}-l:{};--{name}-d:{};",
            f(&LIGHT).hex(),
            f(&DARK).hex()
        );
        self
    }

    /// The habit accent `--h`: its palette colour, or contrast60 when
    /// archived (upstream `HabitCard.getActiveColor`).
    pub fn accent(self, color: PaletteColor, archived: bool) -> Self {
        self.with("h", move |t| {
            if archived {
                t.contrast60
            } else {
                t.color(color)
            }
        })
    }

    pub fn finish(self) -> String {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_lookup() {
        assert_eq!(LIGHT.color(PaletteColor(15)).hex(), "#d81b60");
        assert_eq!(DARK.color(PaletteColor(15)).hex(), "#f48fb1");
        assert_eq!(LIGHT.color(PaletteColor(42)), Rgb(0));
        assert_eq!(DARK.color(PaletteColor(-1)), Rgb(0xffffff));
    }

    #[test]
    fn blend_and_mix() {
        assert_eq!(Rgb(0x000000).blend_with(Rgb(0xffffff), 0.5), Rgb(0x808080));
        // mixColors truncates: 0.66 * 0xe0 + 0.34 * 0 = 147.84 -> 147.
        assert_eq!(Rgb(0xe0e0e0).mix(Rgb(0), 0.66), Rgb(0x939393));
    }

    #[test]
    fn square_text_follows_contrast() {
        // A saturated colour on a light card: the card colour wins.
        assert_eq!(LIGHT.square_text(LIGHT.color(PaletteColor(15))), LIGHT.card);
        // The OFF grey: medium grey has more contrast than the card.
        assert_eq!(LIGHT.square_text(LIGHT.low), LIGHT.medium);
    }
}
