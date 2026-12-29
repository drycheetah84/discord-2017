//! 2017 Discord design tokens derived from the archived 2017-11-11 stylesheet
//! (see `docs/ui-spec/tokens.json`; 7,047 rules, 3,074 classes, 1,504 hashed CSS modules).
//!
//! Colors are `0xRRGGBB` for `gpui::rgb(...)`. Layout numbers are logical px at 1x.

/// Core palette (frequency-ranked from the 2017 CSS).
pub mod palette {
    /// `#fff` — primary text / headings (509 uses).
    pub const WHITE: u32 = 0xffffff;
    /// `#7289da` — Blurple brand color (189 uses).
    pub const BLURPLE: u32 = 0x7289da;
    /// `#4f545c` — input/button grey (158 uses).
    pub const GREY_4F: u32 = 0x4f545c;
    /// `#72767d` — muted grey (119 uses).
    pub const GREY_72: u32 = 0x72767d;
    /// `#f04747` — danger red (116 uses).
    pub const RED: u32 = 0xf04747;
    /// `#f6f6f7` — off-white panels/text (100 uses).
    pub const OFFWHITE_F6: u32 = 0xf6f6f7;
    /// `#2f3136` — channel sidebar / channel welcome (91 uses).
    pub const SIDEBAR_2F: u32 = 0x2f3136;
    /// `#43b581` — online / success green (84 uses).
    pub const GREEN: u32 = 0x43b581;
    /// `#b9bbbe` — muted text (74 uses).
    pub const GREY_B9: u32 = 0xb9bbbe;
    /// `#dcddde` — message body text (65 uses).
    pub const GREY_DC: u32 = 0xdcddde;
    /// `#36393f` — chat area background (55 uses).
    pub const CHAT_36: u32 = 0x36393f;
    /// `#737f8d` — secondary grey (51 uses).
    pub const GREY_73: u32 = 0x737f8d;
    /// `#99aab5` — legacy light grey (49 uses).
    pub const GREY_99: u32 = 0x99aab5;
    /// `#202225` — guild rail / darkest background (38 uses).
    pub const RAIL_20: u32 = 0x202225;
    /// `#faa61a` — idle / warning yellow.
    pub const YELLOW: u32 = 0xfaa61a;
}

/// 2017 layout constants (verified from bundle/host code and CSS).
pub mod layout {
    /// Guild rail width.
    pub const GUILD_RAIL_W: f32 = 72.0;
    /// Channel sidebar width.
    pub const CHANNEL_SIDEBAR_W: f32 = 240.0;
    /// Member list width.
    pub const MEMBER_LIST_W: f32 = 240.0;
    /// Channel header height.
    pub const HEADER_H: f32 = 48.0;
    /// Minimum host window size (`MIN_WIDTH`/`MIN_HEIGHT` in host code).
    pub const MIN_WIDTH: f32 = 940.0;
    pub const MIN_HEIGHT: f32 = 500.0;
    /// Default host window size.
    pub const DEFAULT_WIDTH: f32 = 1280.0;
    pub const DEFAULT_HEIGHT: f32 = 720.0;
    /// `LEFT_PANEL_WIDTH` constant from the 2017 client.
    pub const LEFT_PANEL_WIDTH: f32 = 320.0;
}

/// Type scale (px values from the CSS, most frequent first).
pub mod typography {
    pub const FONT_STACK: &str = "Whitney, Helvetica Neue, Helvetica, Arial, sans-serif";
    pub const FONT_MONO: &str = "Menlo, Consolas, Monaco, monospace";
    pub const SIZE_10: f32 = 10.0;
    pub const SIZE_11: f32 = 11.0;
    pub const SIZE_12: f32 = 12.0;
    pub const SIZE_13: f32 = 13.0;
    pub const SIZE_14: f32 = 14.0;
    pub const SIZE_15: f32 = 15.0;
    pub const SIZE_16: f32 = 16.0;
    pub const SIZE_18: f32 = 18.0;
    pub const SIZE_20: f32 = 20.0;
    pub const SIZE_24: f32 = 24.0;
}

/// Corner radii observed in the CSS.
pub mod radius {
    pub const SM: f32 = 2.0;
    pub const DEFAULT: f32 = 3.0;
    pub const MD: f32 = 4.0;
    pub const LG: f32 = 5.0;
    pub const XL: f32 = 7.0;
    pub const XXL: f32 = 12.0;
}

/// Semantic dark theme (mirrors the 2017 `.theme-dark` CSS vars).
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub guild_rail_bg: u32,
    pub sidebar_bg: u32,
    pub chat_bg: u32,
    pub member_list_bg: u32,
    pub header_bg: u32,
    pub input_bg: u32,
    pub input_text: u32,
    pub text_normal: u32,
    pub text_muted: u32,
    pub text_link: u32,
    pub text_positive: u32,
    pub text_danger: u32,
    pub channel_selected: u32,
    pub channel_hover: u32,
    pub channel_unread: u32,
    pub divider: u32,
    pub blurple: u32,
    pub green: u32,
    pub red: u32,
    pub yellow: u32,
    pub scrollbar_thumb: u32,
    pub scrollbar_track: u32,
}

pub const DARK: Theme = Theme {
    guild_rail_bg: palette::RAIL_20,
    sidebar_bg: palette::SIDEBAR_2F,
    chat_bg: palette::CHAT_36,
    member_list_bg: palette::SIDEBAR_2F,
    header_bg: palette::CHAT_36,
    input_bg: 0x484b52,
    input_text: palette::GREY_DC,
    text_normal: palette::GREY_DC,
    text_muted: palette::GREY_72,
    text_link: 0x00aff4,
    text_positive: palette::GREEN,
    text_danger: palette::RED,
    channel_selected: 0x42464d,
    channel_hover: 0x3a3d44,
    channel_unread: palette::WHITE,
    divider: 0x3c3f45,
    blurple: palette::BLURPLE,
    green: palette::GREEN,
    red: palette::RED,
    yellow: palette::YELLOW,
    scrollbar_thumb: palette::RAIL_20,
    scrollbar_track: palette::SIDEBAR_2F,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_matches_2017_css() {
        assert_eq!(palette::CHAT_36, 0x36393f);
        assert_eq!(palette::BLURPLE, 0x7289da);
        assert_eq!(DARK.chat_bg, 0x36393f);
        assert_eq!(layout::MIN_WIDTH, 940.0);
    }
}
