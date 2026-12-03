use gpui::{Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};

use crate::components;
use crate::state::AppState;
use crate::theme;

#[derive(Debug, Clone, Copy)]
pub enum ToolsAction {
    BackupSaves,
    InspectLogs,
}

pub fn render_tools<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, ToolsAction) + Copy + 'static,
) -> impl IntoElement {
    let dxcache_msg = match &state.rig.dxcache {
        Some(dx) if dx.near_4gb_limit => format!(
            "WARNING: NVIDIA DXCache near 4 GB limit ({:.2} GiB) — set Shader Cache Size to Unlimited!",
            dx.largest_nvph_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
        ),
        Some(dx) => format!(
            "NVIDIA DXCache OK (largest .nvph: {:.2} GiB)",
            dx.largest_nvph_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
        ),
        None => "NVIDIA DXCache folder not present yet.".to_string(),
    };

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            components::card()
                .child(div().text_sm().font_weight(gpui::FontWeight::BOLD).text_color(theme::accent_cyan()).child("CUDA UVA & Zero-Patch Memory Diagnostics"))
                .child(div().text_xs().text_color(theme::text_primary()).child(format!(
                    "CUDA Driver: {}  |  Compute Cap: {}  |  UVA Interop: {}",
                    if state.rig.cuda_uma.cuda_driver_present { "Present" } else { "Missing" },
                    state.rig.cuda_uma.compute_cap,
                    if state.rig.cuda_uma.uva_interop_eligible { "Eligible" } else { "No" }
                )))
                .child(div().text_xs().text_color(theme::text_muted()).child(format!(
                    "Lyapunov Workers: {}  |  Recommended KEEP_FREE: {} MiB",
                    state.rig.cuda_uma.recommended_workers,
                    state.rig.cuda_uma.recommended_keep_free_mb
                ))),
        )
        .child(
            components::card()
                .child(div().text_sm().font_weight(gpui::FontWeight::BOLD).text_color(theme::accent_magenta()).child("Saves, Shader Cache & Telemetry"))
                .child(div().text_xs().text_color(theme::text_primary()).child(dxcache_msg))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            components::secondary_button("tool-bkp", "Backup Saves")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, ToolsAction::BackupSaves);
                                    cx.notify();
                                })),
                        )
                        .child(
                            components::secondary_button("tool-logs", "Inspect Latest Log & Frame Times")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, ToolsAction::InspectLogs);
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .child(
            components::card()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_sm().font_weight(gpui::FontWeight::BOLD).text_color(theme::accent_gold()).child("Community Support (Optional, Zero Gates)"))
                        .child(div().text_xs().text_color(theme::text_muted()).child("If FitLixo Studio helped your setup, you can optionally support development via LivePix.")),
                )
                .child(components::livepix_qr_card(92.0)),
        )
}
