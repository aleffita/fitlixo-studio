use fitlixo_core::domain::qr::{encode_livepix_matrix, livepix_handle};
use gpui::{
    AnyElement, Bounds, Context, Div, Hsla, InteractiveElement, IntoElement, ParentElement,
    PathBuilder, Pixels, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div,
    point, px, rgb,
};

use crate::theme;

pub fn card() -> Div {
    div()
        .w_full()
        .min_w_0()
        .bg(theme::bg_card())
        .border_1()
        .border_color(theme::border_subtle())
        .rounded_xl()
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
}

pub fn neon_card() -> Div {
    div()
        .w_full()
        .min_w_0()
        .bg(theme::bg_card())
        .border_1()
        .border_color(theme::border_neon())
        .rounded_xl()
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
}

pub fn pill(label: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .flex_shrink_0()
        .whitespace_nowrap()
        .px_2p5()
        .py_0p5()
        .rounded_full()
        .border_1()
        .border_color(color)
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(color)
        .child(label.into())
}

pub fn compact_text(input: &str, max_chars: usize) -> String {
    let chars: Vec<char> = input.chars().collect();
    if chars.len() <= max_chars || max_chars < 12 {
        return input.to_string();
    }
    let keep = (max_chars - 3) / 2;
    let head: String = chars[..keep].iter().collect();
    let tail: String = chars[chars.len() - keep..].iter().collect();
    format!("{head}...{tail}")
}

pub fn primary_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
) -> gpui::Stateful<Div> {
    div()
        .id(id.into())
        .px_4()
        .py_2()
        .rounded_lg()
        .bg(theme::neon_button_gradient())
        .text_color(theme::text_primary())
        .text_sm()
        .font_weight(gpui::FontWeight::BOLD)
        .cursor_pointer()
        .hover(|s| s.opacity(0.92))
        .active(|s| s.opacity(0.78))
        .child(label.into())
}

pub fn secondary_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
) -> gpui::Stateful<Div> {
    div()
        .id(id.into())
        .px_3()
        .py_1p5()
        .rounded_lg()
        .bg(theme::bg_elevated())
        .border_1()
        .border_color(theme::border_cyan())
        .text_color(theme::accent_cyan())
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|s| s.bg(theme::bg_surface()))
        .active(|s| s.opacity(0.8))
        .child(label.into())
}

pub fn danger_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
) -> gpui::Stateful<Div> {
    div()
        .id(id.into())
        .px_3()
        .py_1p5()
        .rounded_lg()
        .bg(theme::bg_elevated())
        .border_1()
        .border_color(theme::status_err())
        .text_color(theme::status_err())
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|s| s.opacity(0.85))
        .child(label.into())
}

pub fn disabled_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
) -> gpui::Stateful<Div> {
    div()
        .id(id.into())
        .px_3()
        .py_1p5()
        .rounded_lg()
        .bg(theme::bg_surface())
        .border_1()
        .border_color(theme::border_subtle())
        .text_color(theme::text_muted())
        .opacity(0.55)
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .cursor_default()
        .child(label.into())
}

/// Tactile horizontal segmented selector bar with optional per-option hover tooltips.
pub fn segmented_selector_with_tips<T: 'static, V: Clone + PartialEq + 'static>(
    id_prefix: &'static str,
    options: &[(String, V, Option<String>)],
    current: &V,
    cx: &mut Context<T>,
    on_select: impl Fn(&mut T, V, &mut Context<T>) + Copy + 'static,
) -> Div {
    div()
        .p_0p5()
        .rounded_lg()
        .bg(theme::bg_canvas())
        .border_1()
        .border_color(theme::border_subtle())
        .flex()
        .flex_wrap()
        .items_center()
        .gap_0p5()
        .children(
            options
                .iter()
                .enumerate()
                .map(|(idx, (label, value, tip))| {
                    let active = value == current;
                    let val = value.clone();
                    let base = div()
                        .id(SharedString::from(format!("{id_prefix}-{idx}")))
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .text_xs()
                        .cursor_pointer();
                    let styled = if active {
                        base.bg(theme::bg_elevated())
                            .border_1()
                            .border_color(theme::accent_cyan())
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme::text_primary())
                    } else {
                        base.text_color(theme::text_muted())
                            .hover(|s| s.bg(theme::bg_surface()).text_color(theme::text_primary()))
                    };
                    let mut item = styled
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_select(this, val.clone(), cx);
                            cx.notify();
                        }))
                        .child(label.clone());
                    if let Some(tip_text) = tip {
                        item = item.tooltip(crate::i18n::make_tooltip(tip_text.clone()));
                    }
                    item
                }),
        )
}

/// Tactile horizontal segmented selector bar where every choice is directly selectable.
pub fn segmented_selector<T: 'static, V: Clone + PartialEq + 'static>(
    id_prefix: &'static str,
    options: &[(String, V)],
    current: &V,
    cx: &mut Context<T>,
    on_select: impl Fn(&mut T, V, &mut Context<T>) + Copy + 'static,
) -> Div {
    let lifted: Vec<(String, V, Option<String>)> = options
        .iter()
        .map(|(l, v)| (l.clone(), v.clone(), None))
        .collect();
    segmented_selector_with_tips(id_prefix, &lifted, current, cx, on_select)
}

/// Real sliding capsule toggle switch row.
pub fn switch_control<T: 'static>(
    id: impl Into<gpui::ElementId>,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    checked: bool,
    cx: &mut Context<T>,
    on_toggle: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
) -> gpui::Stateful<Div> {
    let track = div()
        .w(px(36.0))
        .h(px(20.0))
        .rounded_full()
        .p_0p5()
        .flex()
        .items_center()
        .border_1()
        .border_color(if checked {
            theme::accent_cyan()
        } else {
            theme::border_subtle()
        })
        .bg(if checked {
            theme::accent_cyan()
        } else {
            theme::bg_canvas()
        })
        .justify_between()
        .child(if checked {
            div().w(px(14.0)).h(px(14.0))
        } else {
            div()
                .w(px(14.0))
                .h(px(14.0))
                .rounded_full()
                .bg(theme::text_muted())
        })
        .child(if checked {
            div()
                .w(px(14.0))
                .h(px(14.0))
                .rounded_full()
                .bg(theme::bg_canvas())
        } else {
            div().w(px(14.0)).h(px(14.0))
        });

    div()
        .id(id.into())
        .w_full()
        .min_w_0()
        .p_2p5()
        .rounded_lg()
        .bg(theme::bg_surface())
        .border_1()
        .border_color(theme::border_subtle())
        .cursor_pointer()
        .hover(|s| s.bg(theme::bg_elevated()))
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .on_click(cx.listener(move |this, _, _, cx| {
            on_toggle(this, cx);
            cx.notify();
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::text_primary())
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(subtitle.into()),
                ),
        )
        .child(track.flex_shrink_0())
}

/// Selectable radio card with genuine circular radio indicator.
pub fn radio_card<T: 'static>(
    id: impl Into<gpui::ElementId>,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    selected: bool,
    cx: &mut Context<T>,
    on_select: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
) -> gpui::Stateful<Div> {
    let radio_ring = div()
        .flex_shrink_0()
        .w(px(16.0))
        .h(px(16.0))
        .rounded_full()
        .border_2()
        .border_color(if selected {
            theme::accent_cyan()
        } else {
            theme::text_muted()
        })
        .flex()
        .items_center()
        .justify_center()
        .child(if selected {
            div()
                .w(px(8.0))
                .h(px(8.0))
                .rounded_full()
                .bg(theme::accent_cyan())
        } else {
            div()
        });

    div()
        .id(id.into())
        .w_full()
        .min_w_0()
        .p_3()
        .rounded_xl()
        .bg(if selected {
            theme::bg_elevated()
        } else {
            theme::bg_surface()
        })
        .border_1()
        .border_color(if selected {
            theme::accent_cyan()
        } else {
            theme::border_subtle()
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme::bg_elevated()))
        .flex()
        .items_start()
        .gap_3()
        .on_click(cx.listener(move |this, _, _, cx| {
            on_select(this, cx);
            cx.notify();
        }))
        .child(radio_ring)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::text_primary())
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(subtitle.into()),
                ),
        )
}

pub fn five_star_badge(score: u8) -> Div {
    let filled = score.min(5) as usize;
    let stars: String = (0..5).map(|i| if i < filled { '★' } else { '☆' }).collect();
    div()
        .flex()
        .items_center()
        .gap_1()
        .text_sm()
        .text_color(theme::accent_gold())
        .child(stars)
}

pub fn retro_sun_canvas(width_px: f32, height_px: f32) -> AnyElement {
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _cx| {
            let cx_pt = bounds.origin.x + bounds.size.width * 0.5;
            let cy_pt = bounds.origin.y + bounds.size.height * 0.62;
            let r = bounds.size.height * 0.42;

            let bands = 6;
            for i in 0..bands {
                let t = i as f32 / bands as f32;
                let y_top = cy_pt - r + r * 2.0 * t * 0.85;
                let band_h = (r * 2.0 / bands as f32) * (0.85 - t * 0.35);
                let dy = f32::from((y_top - cy_pt).abs());
                let rf = f32::from(r);
                let half_w = if dy < rf {
                    px((rf * rf - dy * dy).sqrt())
                } else {
                    px(0.0)
                };
                if half_w > px(1.0) {
                    let mut builder = PathBuilder::fill();
                    builder.move_to(point(cx_pt - half_w, y_top));
                    builder.line_to(point(cx_pt + half_w, y_top));
                    builder.line_to(point(cx_pt + half_w, y_top + band_h));
                    builder.line_to(point(cx_pt - half_w, y_top + band_h));
                    builder.close();
                    if let Ok(path) = builder.build() {
                        let color = if i < 2 {
                            theme::accent_gold()
                        } else if i < 4 {
                            theme::accent_orange()
                        } else {
                            theme::accent_magenta()
                        };
                        window.paint_path(path, color);
                    }
                }
            }

            let horizon_y = bounds.origin.y + bounds.size.height * 0.88;
            let skyline_bars: [(f32, f32, f32); 9] = [
                (0.05, 0.09, 0.16),
                (0.15, 0.08, 0.24),
                (0.24, 0.10, 0.14),
                (0.35, 0.09, 0.28),
                (0.45, 0.11, 0.20),
                (0.57, 0.08, 0.30),
                (0.66, 0.10, 0.18),
                (0.77, 0.09, 0.23),
                (0.87, 0.08, 0.15),
            ];
            let silhouette_color = theme::bg_card();
            for (x_frac, w_frac, h_frac) in skyline_bars {
                let bx = bounds.origin.x + bounds.size.width * x_frac;
                let bw = bounds.size.width * w_frac;
                let bh = bounds.size.height * h_frac;
                let mut sb = PathBuilder::fill();
                sb.move_to(point(bx, horizon_y - bh));
                sb.line_to(point(bx + bw, horizon_y - bh));
                sb.line_to(point(bx + bw, horizon_y));
                sb.line_to(point(bx, horizon_y));
                sb.close();
                if let Ok(p) = sb.build() {
                    window.paint_path(p, silhouette_color);
                }
            }

            let mut hb = PathBuilder::fill();
            hb.move_to(point(bounds.origin.x, horizon_y));
            hb.line_to(point(bounds.origin.x + bounds.size.width, horizon_y));
            hb.line_to(point(
                bounds.origin.x + bounds.size.width,
                horizon_y + px(2.0),
            ));
            hb.line_to(point(bounds.origin.x, horizon_y + px(2.0)));
            hb.close();
            if let Ok(p) = hb.build() {
                window.paint_path(p, theme::accent_cyan());
            }
        },
    )
    .w(px(width_px))
    .h(px(height_px))
    .into_any_element()
}

/// Optional community QR card painted natively.
pub fn livepix_qr_card(size_px: f32) -> Div {
    let matrix = encode_livepix_matrix();
    let n = matrix.len();
    let handle = livepix_handle();
    let qr_canvas = canvas(
        |_bounds, _window, _cx| {},
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _cx| {
            let quiet = 2.0f32;
            let total_mods = n as f32 + quiet * 2.0;
            let mod_px = f32::from(bounds.size.width) / total_mods;
            let dark_color: gpui::Hsla = rgb(0x0A0714).into();

            for (y, row) in matrix.iter().enumerate() {
                for (x, &dark) in row.iter().enumerate() {
                    if dark {
                        let x0 = bounds.origin.x + px((x as f32 + quiet) * mod_px);
                        let y0 = bounds.origin.y + px((y as f32 + quiet) * mod_px);
                        let mut b = PathBuilder::fill();
                        b.move_to(point(x0, y0));
                        b.line_to(point(x0 + px(mod_px + 0.3), y0));
                        b.line_to(point(x0 + px(mod_px + 0.3), y0 + px(mod_px + 0.3)));
                        b.line_to(point(x0, y0 + px(mod_px + 0.3)));
                        b.close();
                        if let Ok(p) = b.build() {
                            window.paint_path(p, dark_color);
                        }
                    }
                }
            }
        },
    )
    .w(px(size_px))
    .h(px(size_px))
    .bg(gpui::white())
    .rounded_md();

    div()
        .p_2p5()
        .rounded_xl()
        .bg(theme::bg_card())
        .border_1()
        .border_color(theme::border_subtle())
        .flex()
        .flex_col()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme::accent_gold())
                .child("COMMUNITY SUPPORT"),
        )
        .child(qr_canvas)
        .child(
            div()
                .px_2p5()
                .py_0p5()
                .rounded_full()
                .bg(theme::bg_elevated())
                .border_1()
                .border_color(theme::border_cyan())
                .text_xs()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme::accent_cyan())
                .child(format!("LivePix {handle}")),
        )
}

pub fn step_pill(num: u8, label: &str, active: bool, done: bool) -> Div {
    let border = if active {
        theme::accent_magenta()
    } else if done {
        theme::status_ok()
    } else {
        theme::border_subtle()
    };
    let bg = if active {
        theme::bg_elevated()
    } else {
        theme::bg_surface()
    };
    let text_color = if active {
        theme::text_primary()
    } else if done {
        theme::status_ok()
    } else {
        theme::text_muted()
    };
    let prefix = if done { "✓" } else { "•" };

    div()
        .px_2p5()
        .py_0p5()
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .gap_1()
        .text_xs()
        .font_weight(if active {
            gpui::FontWeight::BOLD
        } else {
            gpui::FontWeight::MEDIUM
        })
        .text_color(text_color)
        .child(format!("{prefix} {num}. {label}"))
}

pub fn progress_bar(ratio: f32) -> Div {
    let clamped = ratio.clamp(0.0, 1.0);
    div()
        .w_full()
        .h(px(10.0))
        .rounded_full()
        .bg(theme::bg_surface())
        .border_1()
        .border_color(theme::border_subtle())
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui::relative(clamped))
                .rounded_full()
                .bg(theme::neon_button_gradient()),
        )
}

pub fn status_badge_row(title: &str, detail: &str, ready: bool) -> Div {
    div()
        .w_full()
        .min_w_0()
        .p_2p5()
        .rounded_lg()
        .bg(theme::bg_surface())
        .border_1()
        .border_color(theme::border_subtle())
        .flex()
        .items_center()
        .justify_between()
        .gap_2p5()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::text_primary())
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(compact_text(detail, 46)),
                ),
        )
        .child(pill(
            if ready { "READY" } else { "PENDING" },
            if ready {
                theme::status_ok()
            } else {
                theme::status_warn()
            },
        ))
}

pub fn two_col_row(left: impl IntoElement, right: impl IntoElement) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_row()
        .items_start()
        .gap_3()
        .child(div().flex_1().min_w_0().overflow_hidden().child(left))
        .child(div().flex_1().min_w_0().overflow_hidden().child(right))
}

pub fn nav_tab<T: 'static>(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&mut T, &gpui::ClickEvent, &mut Window, &mut Context<T>) + 'static,
    cx: &mut Context<T>,
) -> gpui::Stateful<Div> {
    let base = div()
        .id(id.into())
        .px_3()
        .py_2()
        .rounded_lg()
        .cursor_pointer()
        .text_sm()
        .font_weight(if active {
            gpui::FontWeight::BOLD
        } else {
            gpui::FontWeight::MEDIUM
        });

    let styled = if active {
        base.bg(theme::bg_elevated())
            .border_1()
            .border_color(theme::border_cyan())
            .text_color(theme::text_primary())
    } else {
        base.text_color(theme::text_muted())
            .hover(|s| s.bg(theme::bg_card()).text_color(theme::text_primary()))
    };

    styled.on_click(cx.listener(on_click)).child(label.into())
}
