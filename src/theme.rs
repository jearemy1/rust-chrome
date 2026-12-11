use serde::Serialize;

/// Chrome-inspired color theme presets (`id`, `label`, `seed_hex`).
pub const THEME_PRESETS: &[(&str, &str, &str)] = &[
    ("default", "Default Chrome", "#1a73e8"),
    ("blue", "Ocean Blue", "#1a73e8"),
    ("teal", "Seafoam Teal", "#00796b"),
    ("green", "Sage Green", "#1e8e3e"),
    ("amber", "Warm Ochre", "#e37400"),
    ("coral", "Terracotta", "#d95f30"),
    ("rose", "Dusty Rose", "#c5226e"),
    ("purple", "Violet", "#7b4dff"),
    ("indigo", "Cool Indigo", "#3f51b5"),
];

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ThemePalette {
    pub dark: bool,
    pub color_id: String,
    pub seed_hex: String,
    pub strip: String,
    pub tb: String,
    pub bg: String,
    pub card: String,
    pub omni: String,
    pub fg: String,
    pub fg2: String,
    pub border: String,
    pub hover: String,
    pub tab_hover: String,
    pub accent: String,
    pub accent_fg: String,
    pub accent_soft: String,
    pub ntp_bg: String,
    pub warn_bg: String,
    pub warn_fg: String,
    pub danger: String,
    pub danger_soft: String,
    pub ok_bg: String,
    pub ok_fg: String,
}

impl ThemePalette {
    /// Background color as `(R, G, B, A)` for native WebView2 default fill.
    pub fn bg_rgba(&self) -> (u8, u8, u8, u8) {
        let (r, g, b) = parse_hex(&self.bg).unwrap_or(if self.dark {
            (32, 33, 36)
        } else {
            (255, 255, 255)
        });
        (r, g, b, 255)
    }

    /// Win32 COLORREF (`0x00BBGGRR`) for blending the native title bar with the tab strip.
    pub fn strip_colorref(&self) -> u32 {
        hex_to_colorref(&self.strip, if self.dark { (32, 33, 36) } else { (222, 225, 230) })
    }

    /// Win32 COLORREF (`0x00BBGGRR`) for the native window title text.
    pub fn fg_colorref(&self) -> u32 {
        hex_to_colorref(&self.fg, if self.dark { (232, 234, 237) } else { (32, 33, 36) })
    }

    /// Win32 COLORREF (`0x00BBGGRR`) for the split divider & window rim.
    pub fn border_colorref(&self) -> u32 {
        hex_to_colorref(&self.border, if self.dark { (60, 64, 67) } else { (218, 220, 224) })
    }

    /// CSS custom properties matching the active Chrome theme & dark/light polarity.
    pub fn css_vars(&self) -> String {
        let scheme = if self.dark { "dark" } else { "light" };
        format!(
            ":root {{ color-scheme:{scheme}; --strip:{}; --tb:{}; --bg:{}; --card:{}; --omni:{}; --fg:{}; --fg2:{}; --bord:{}; --hover:{}; --tab-hov:{}; --accent:{}; --accent-fg:{}; --accent-soft:{}; --ntp-bg:{}; --warn-bg:{}; --warn-fg:{}; --danger:{}; --danger-soft:{}; --ok-bg:{}; --ok-fg:{}; }}",
            self.strip,
            self.tb,
            self.bg,
            self.card,
            self.omni,
            self.fg,
            self.fg2,
            self.border,
            self.hover,
            self.tab_hover,
            self.accent,
            self.accent_fg,
            self.accent_soft,
            self.ntp_bg,
            self.warn_bg,
            self.warn_fg,
            self.danger,
            self.danger_soft,
            self.ok_bg,
            self.ok_fg,
        )
    }
}

/// Valid, normalized hex color string (`#rrggbb`), or empty string when invalid.
pub fn sanitize_part_color(raw: &str) -> String {
    let t = raw.trim().to_ascii_lowercase();
    if t.len() == 7 && t.starts_with('#') && t[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        t
    } else {
        String::new()
    }
}

/// Apply per-chrome-part color overrides (`strip`, `toolbar`, `omnibox`) on top of a
/// computed palette. Invalid / unknown colors are ignored so the base palette stays intact.
pub fn apply_part_overrides(pal: &ThemePalette, overrides: &std::collections::HashMap<String, String>) -> ThemePalette {
    let mut p = pal.clone();
    if let Some(h) = overrides.get("strip").map(|s| sanitize_part_color(s)).filter(|s| !s.is_empty()) {
        p.strip = h;
    }
    if let Some(h) = overrides.get("toolbar").map(|s| sanitize_part_color(s)).filter(|s| !s.is_empty()) {
        p.tb = h;
    }
    if let Some(h) = overrides.get("omnibox").map(|s| sanitize_part_color(s)).filter(|s| !s.is_empty()) {
        p.omni = h;
    }
    p
}

impl ThemePalette {
    /// Palette with per-part color overrides from user settings applied.
    pub fn with_part_overrides(
        &self,
        overrides: &std::collections::HashMap<String, String>,
    ) -> ThemePalette {
        apply_part_overrides(self, overrides)
    }
}

pub fn sanitize_theme_name(raw: &str) -> String {
    if raw.trim().eq_ignore_ascii_case("dark") {
        "dark".into()
    } else {
        "light".into()
    }
}

pub fn sanitize_theme_color(raw: &str) -> String {
    let t = raw.trim().to_ascii_lowercase();
    if let Some((id, _, _)) = THEME_PRESETS.iter().find(|(id, _, _)| *id == t) {
        return (*id).to_string();
    }
    if t.len() == 7 && t.starts_with('#') && t[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        return t;
    }
    "default".to_string()
}

fn parse_hex(hex: &str) -> Option<(u8, u8, u8)> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some((r, g, b))
}

fn hex_to_colorref(hex: &str, fallback: (u8, u8, u8)) -> u32 {
    let (r, g, b) = parse_hex(hex).unwrap_or(fallback);
    ((b as u32) << 16) | ((g as u32) << 8) | (r as u32)
}

fn fmt_hex(rgb: (u8, u8, u8)) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2)
}

/// Linearly blend `a` toward `b` by `t` in `[0.0, 1.0]`.
fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    (
        (a.0 as f32 * inv + b.0 as f32 * t).round().clamp(0.0, 255.0) as u8,
        (a.1 as f32 * inv + b.1 as f32 * t).round().clamp(0.0, 255.0) as u8,
        (a.2 as f32 * inv + b.2 as f32 * t).round().clamp(0.0, 255.0) as u8,
    )
}

fn luminance(rgb: (u8, u8, u8)) -> f32 {
    let chan = |c: u8| {
        let s = c as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * chan(rgb.0) + 0.7152 * chan(rgb.1) + 0.0722 * chan(rgb.2)
}

fn seed_for(color_id: &str) -> (bool, (u8, u8, u8)) {
    if color_id == "default" {
        return (false, (26, 115, 232));
    }
    if let Some((_, _, hex)) = THEME_PRESETS.iter().find(|(id, _, _)| *id == color_id) {
        return (true, parse_hex(hex).unwrap_or((26, 115, 232)));
    }
    if let Some(rgb) = parse_hex(color_id) {
        return (true, rgb);
    }
    (false, (26, 115, 232))
}

/// Compute a Material You / Chrome-style color palette for toolbar and internal pages.
pub fn compute_palette(theme: &str, theme_color: &str, incognito: bool) -> ThemePalette {
    let dark = incognito || theme == "dark";
    let color_id = if incognito {
        "default".to_string()
    } else {
        sanitize_theme_color(theme_color)
    };
    let (tinted, seed) = seed_for(&color_id);

    // Ensure high-contrast accents in both light and dark modes.
    let accent_rgb = if dark {
        let lum = luminance(seed);
        if lum < 0.35 {
            mix(seed, (255, 255, 255), 0.44)
        } else {
            seed
        }
    } else {
        let lum = luminance(seed);
        if lum > 0.55 {
            mix(seed, (20, 24, 30), 0.32)
        } else {
            seed
        }
    };
    let accent_fg = if luminance(accent_rgb) > 0.42 {
        "#202124".to_string()
    } else {
        "#ffffff".to_string()
    };

    if dark {
        let base_strip = if incognito { (24, 25, 28) } else { (32, 33, 36) };
        let base_tb = if incognito { (36, 37, 41) } else { (41, 42, 45) };
        let base_bg = if incognito { (28, 29, 32) } else { (32, 33, 36) };
        let base_card = (41, 42, 46);
        let base_omni = if incognito { (22, 23, 26) } else { (31, 32, 35) };
        let base_bord = (60, 64, 67);
        let base_hover = (60, 64, 67);
        let base_tab_hov = (51, 53, 57);

        let (strip, tb, bg, card, omni, border, hover, tab_hover, ntp_bg) = if tinted {
            let s = mix(base_strip, seed, 0.24);
            let t = mix(base_tb, seed, 0.14);
            let b = mix(base_bg, seed, 0.10);
            let c = mix(base_card, seed, 0.12);
            let o = mix(base_omni, seed, 0.18);
            let br = mix(base_bord, seed, 0.20);
            let hv = mix(base_hover, seed, 0.22);
            let th = mix(base_tab_hov, seed, 0.24);
            let nb = fmt_hex(mix(base_bg, seed, 0.15));
            (s, t, b, c, o, br, hv, th, nb)
        } else {
            (
                base_strip,
                base_tb,
                base_bg,
                base_card,
                base_omni,
                base_bord,
                base_hover,
                base_tab_hov,
                fmt_hex(base_bg),
            )
        };

        ThemePalette {
            dark: true,
            color_id,
            seed_hex: fmt_hex(seed),
            strip: fmt_hex(strip),
            tb: fmt_hex(tb),
            bg: fmt_hex(bg),
            card: fmt_hex(card),
            omni: fmt_hex(omni),
            fg: "#e8eaed".into(),
            fg2: "#9aa0a6".into(),
            border: fmt_hex(border),
            hover: fmt_hex(hover),
            tab_hover: fmt_hex(tab_hover),
            accent: fmt_hex(accent_rgb),
            accent_fg,
            accent_soft: fmt_hex(mix(tb, accent_rgb, 0.22)),
            ntp_bg,
            warn_bg: "#423315".into(),
            warn_fg: "#fdd663".into(),
            danger: "#f28b82".into(),
            danger_soft: "#442726".into(),
            ok_bg: "#1e3a29".into(),
            ok_fg: "#81c995".into(),
        }
    } else {
        let base_strip = (222, 225, 230);
        let base_tb = (255, 255, 255);
        let base_bg = (248, 249, 250);
        let base_card = (255, 255, 255);
        let base_omni = (241, 243, 244);
        let base_bord = (218, 220, 224);
        let base_hover = (232, 234, 237);
        let base_tab_hov = (211, 214, 218);

        let (strip, tb, bg, card, omni, border, hover, tab_hover, ntp_bg) = if tinted {
            let s = mix(base_strip, seed, 0.26);
            let t = mix(base_tb, seed, 0.08);
            let b = mix(base_bg, seed, 0.05);
            let c = mix(base_card, seed, 0.03);
            let o = mix(base_omni, seed, 0.11);
            let br = mix(base_bord, seed, 0.16);
            let hv = mix(base_hover, seed, 0.14);
            let th = mix(base_tab_hov, seed, 0.24);
            let nb = fmt_hex(mix((255, 255, 255), seed, 0.08));
            (s, t, b, c, o, br, hv, th, nb)
        } else {
            (
                base_strip,
                base_tb,
                base_bg,
                base_card,
                base_omni,
                base_bord,
                base_hover,
                base_tab_hov,
                "#ffffff".into(),
            )
        };

        ThemePalette {
            dark: false,
            color_id,
            seed_hex: fmt_hex(seed),
            strip: fmt_hex(strip),
            tb: fmt_hex(tb),
            bg: fmt_hex(bg),
            card: fmt_hex(card),
            omni: fmt_hex(omni),
            fg: "#202124".into(),
            fg2: "#5f6368".into(),
            border: fmt_hex(border),
            hover: fmt_hex(hover),
            tab_hover: fmt_hex(tab_hover),
            accent: fmt_hex(accent_rgb),
            accent_fg,
            accent_soft: fmt_hex(mix((255, 255, 255), accent_rgb, 0.14)),
            ntp_bg,
            warn_bg: "#fef7e0".into(),
            warn_fg: "#b06000".into(),
            danger: "#c5221f".into(),
            danger_soft: "#fce8e6".into(),
            ok_bg: "#e6f4ea".into(),
            ok_fg: "#137333".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_presets_and_custom_hex() {
        assert_eq!(sanitize_theme_color("teal"), "teal");
        assert_eq!(sanitize_theme_color("PURPLE"), "purple");
        assert_eq!(sanitize_theme_color("#AA33FF"), "#aa33ff");
        assert_eq!(sanitize_theme_color("red; background:url(x)"), "default");
        assert_eq!(sanitize_theme_color("#12345"), "default");
    }

    #[test]
    fn applies_and_sanitizes_part_overrides() {
        assert_eq!(sanitize_part_color("#AABBCC"), "#aabbcc");
        assert_eq!(sanitize_part_color("red"), "");
        assert_eq!(sanitize_part_color("#12345"), "");
        let base = compute_palette("light", "default", false);
        let mut overrides = std::collections::HashMap::new();
        overrides.insert("strip".to_string(), "#123456".to_string());
        overrides.insert("toolbar".to_string(), "not-a-color".to_string());
        let mixed = base.with_part_overrides(&overrides);
        assert_eq!(mixed.strip, "#123456");
        assert_eq!(mixed.tb, base.tb);
        assert_eq!(mixed.omni, base.omni);
        // Resetting with an invalid value keeps the base palette intact.
        let reset = base.with_part_overrides(&overrides);
        assert_eq!(reset.omni, base.omni);
    }

    #[test]
    fn computes_distinct_light_dark_and_incognito_palettes() {
        let light = compute_palette("light", "teal", false);
        let dark = compute_palette("dark", "teal", false);
        let inco = compute_palette("light", "teal", true);

        assert!(!light.dark);
        assert!(dark.dark);
        assert!(inco.dark);
        assert_eq!(inco.color_id, "default");
        assert_ne!(light.strip, "#dee1e6");
        assert_ne!(light.bg, dark.bg);
        assert!(dark.css_vars().contains("color-scheme:dark"));
        assert_ne!(light.strip_colorref(), dark.strip_colorref());
        assert_ne!(light.fg_colorref(), dark.fg_colorref());
    }
}
