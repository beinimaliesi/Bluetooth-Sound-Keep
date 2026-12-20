use gpui::{rgb, Rgba};

/// Google Material 3 Light color tokens
pub struct Theme;

impl Theme {
    pub fn ui_font() -> &'static str {
        #[cfg(target_os = "macos")]
        {
            ".AppleSystemUIFont"
        }
        #[cfg(windows)]
        {
            "Microsoft YaHei UI"
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            "sans-serif"
        }
    }

    pub fn mono_font() -> &'static str {
        #[cfg(target_os = "macos")]
        {
            "Menlo"
        }
        #[cfg(windows)]
        {
            "Consolas"
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            "monospace"
        }
    }

    pub fn audio_backend_badge() -> &'static str {
        #[cfg(target_os = "macos")]
        {
            "CoreAudio"
        }
        #[cfg(windows)]
        {
            "WASAPI"
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            "AUDIO"
        }
    }

    /// Google Grey 50 canvas
    pub fn bg_canvas() -> Rgba {
        rgb(0xF8F9FA)
    }

    /// Pure white card surface
    pub fn bg_card() -> Rgba {
        rgb(0xFFFFFF)
    }

    /// Google Grey 100 tonal surface (segmented tracks, subtle containers)
    pub fn bg_tonal() -> Rgba {
        rgb(0xF1F3F4)
    }

    /// Hover surface (Google Grey 200)
    pub fn bg_hover() -> Rgba {
        rgb(0xE8EAED)
    }

    pub fn border() -> Rgba {
        rgb(0xE0E3E7)
    }

    pub fn border_strong() -> Rgba {
        rgb(0xBDC1C6)
    }

    /// Google Grey 900
    pub fn text_primary() -> Rgba {
        rgb(0x202124)
    }

    /// Google Grey 700
    pub fn text_secondary() -> Rgba {
        rgb(0x5F6368)
    }

    /// Google Grey 600
    pub fn text_muted() -> Rgba {
        rgb(0x80868B)
    }

    pub fn on_solid() -> Rgba {
        rgb(0xFFFFFF)
    }

    // Google Blue (primary brand & interactive accent)
    pub fn blue() -> Rgba {
        rgb(0x1A73E8)
    }

    pub fn blue_hover() -> Rgba {
        rgb(0x1765CC)
    }

    pub fn blue_soft() -> Rgba {
        rgb(0xE8F0FE)
    }

    pub fn blue_border() -> Rgba {
        rgb(0xAECBFA)
    }

    pub fn blue_text() -> Rgba {
        rgb(0x1967D2)
    }

    // Google Green (active / keep-alive running)
    pub fn green() -> Rgba {
        rgb(0x1E8E3E)
    }

    pub fn green_bright() -> Rgba {
        rgb(0x34A853)
    }

    pub fn green_soft() -> Rgba {
        rgb(0xE6F4EA)
    }

    pub fn green_border() -> Rgba {
        rgb(0xA8DAB5)
    }

    pub fn green_text() -> Rgba {
        rgb(0x137333)
    }

    // Google Yellow / Amber (waiting / reconnecting)
    pub fn yellow() -> Rgba {
        rgb(0xF9AB00)
    }

    pub fn yellow_soft() -> Rgba {
        rgb(0xFEF7E0)
    }

    pub fn yellow_border() -> Rgba {
        rgb(0xFDE293)
    }

    pub fn yellow_text() -> Rgba {
        rgb(0xB06000)
    }

    // Google Red (error / close hover)
    pub fn red() -> Rgba {
        rgb(0xD93025)
    }

    pub fn red_soft() -> Rgba {
        rgb(0xFCE8E6)
    }

    pub fn red_border() -> Rgba {
        rgb(0xF6AEA9)
    }

    // Neutral (paused)
    pub fn neutral() -> Rgba {
        rgb(0x5F6368)
    }

    pub fn neutral_soft() -> Rgba {
        rgb(0xF1F3F4)
    }
}
