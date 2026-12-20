use gpui::{rgb, rgba, Rgba};

pub struct Theme;

impl Theme {
    pub fn bg_canvas() -> Rgba {
        rgb(0x0D1014)
    }

    pub fn bg_card() -> Rgba {
        rgb(0x151A22)
    }

    pub fn bg_elevated() -> Rgba {
        rgb(0x1D2430)
    }

    pub fn bg_hover() -> Rgba {
        rgb(0x232B39)
    }

    pub fn border() -> Rgba {
        rgb(0x262F3D)
    }

    pub fn border_strong() -> Rgba {
        rgb(0x334155)
    }

    pub fn text_primary() -> Rgba {
        rgb(0xF8FAFC)
    }

    pub fn text_secondary() -> Rgba {
        rgb(0x94A3B8)
    }

    pub fn text_muted() -> Rgba {
        rgb(0x64748B)
    }

    pub fn emerald() -> Rgba {
        rgb(0x10B981)
    }

    pub fn emerald_soft() -> Rgba {
        rgba(0x10B98122)
    }

    pub fn emerald_border() -> Rgba {
        rgba(0x10B98155)
    }

    pub fn amber() -> Rgba {
        rgb(0xF59E0B)
    }

    pub fn amber_soft() -> Rgba {
        rgba(0xF59E0B22)
    }

    pub fn red() -> Rgba {
        rgb(0xEF4444)
    }

    pub fn red_soft() -> Rgba {
        rgba(0xEF444422)
    }

    pub fn zinc() -> Rgba {
        rgb(0x71717A)
    }

    pub fn zinc_soft() -> Rgba {
        rgba(0x71717A26)
    }

    pub fn accent() -> Rgba {
        rgb(0x38BDF8)
    }

    pub fn accent_soft() -> Rgba {
        rgba(0x38BDF81F)
    }
}
