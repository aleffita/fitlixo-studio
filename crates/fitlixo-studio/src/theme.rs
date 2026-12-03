use gpui::{Hsla, linear_color_stop, linear_gradient, rgb, rgba};

pub fn bg_canvas() -> Hsla {
    rgb(0x0A0714).into()
}

pub fn bg_surface() -> Hsla {
    rgb(0x120C22).into()
}

pub fn bg_card() -> Hsla {
    rgb(0x1A1230).into()
}

pub fn bg_elevated() -> Hsla {
    rgb(0x231740).into()
}

pub fn accent_magenta() -> Hsla {
    rgb(0xFF2A85).into()
}

pub fn accent_cyan() -> Hsla {
    rgb(0x00E5FF).into()
}

pub fn accent_gold() -> Hsla {
    rgb(0xFFB800).into()
}

pub fn accent_orange() -> Hsla {
    rgb(0xFF6B2B).into()
}

pub fn status_ok() -> Hsla {
    rgb(0x2EE6A6).into()
}

pub fn status_warn() -> Hsla {
    rgb(0xFFB800).into()
}

pub fn status_err() -> Hsla {
    rgb(0xFF4769).into()
}

pub fn text_primary() -> Hsla {
    rgb(0xF5F2FF).into()
}

pub fn text_muted() -> Hsla {
    rgb(0x9E95B8).into()
}

pub fn border_neon() -> Hsla {
    rgba(0xFF2A8566).into()
}

pub fn border_cyan() -> Hsla {
    rgba(0x00E5FF66).into()
}

pub fn border_subtle() -> Hsla {
    rgba(0xFFFFFF18).into()
}

pub fn neon_button_gradient() -> gpui::Background {
    linear_gradient(
        135.0,
        linear_color_stop(accent_magenta(), 0.0),
        linear_color_stop(accent_cyan(), 1.0),
    )
    .into()
}

pub fn sunset_banner_gradient() -> gpui::Background {
    linear_gradient(
        90.0,
        linear_color_stop(rgb(0x1B0C2E), 0.0),
        linear_color_stop(rgb(0x2E1038), 1.0),
    )
    .into()
}
