use gpui::{Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};

use crate::components;
use crate::state::{AppState, FolderTarget};
use crate::theme;

#[derive(Debug, Clone, Copy)]
pub enum ToolsAction {
    BackupSaves,
    InspectLogs,
    PickFolder(FolderTarget),
    RunSetupWizard,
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

    let pkg_label = state
        .lockfile
        .package_dir
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "(Not set — select game root folder)".to_string());

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            components::card()
                .child(div().text_sm().font_weight(gpui::FontWeight::BOLD).text_color(theme::accent_cyan()).child("GPU Compute & Memory Allocation"))
                .child(div().text_xs().text_color(theme::text_primary()).child(format!(
                    "Compute Driver: {}  |  Capability: {}  |  Shared Interop: {}",
                    if state.rig.cuda_uma.cuda_driver_present { "Present" } else { "Missing" },
                    state.rig.cuda_uma.compute_cap,
                    if state.rig.cuda_uma.uva_interop_eligible { "Supported" } else { "Standard" }
                )))
                .child(div().text_xs().text_color(theme::text_muted()).child(format!(
                    "Recommended Worker Threads: {}  |  Reserved RAM Floor: {} MiB",
                    state.rig.cuda_uma.recommended_workers,
                    state.rig.cuda_uma.recommended_keep_free_mb
                ))),
        )
        .child(
            components::card()
                .child(div().text_sm().font_weight(gpui::FontWeight::BOLD).text_color(theme::accent_magenta()).child("Storage Paths & Maintenance"))
                .child(div().text_xs().text_color(theme::text_primary()).child(format!("Game Package: {pkg_label}")))
                .child(div().text_xs().text_color(theme::text_muted()).child(format!("Runtime Directory: {}", state.lockfile.darner.darner_dir.display())))
                .child(div().text_xs().text_color(theme::text_muted()).child(format!("Cache & Saves Directory: {}", state.lockfile.data_dir.display())))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            components::secondary_button("tool-pkg", "Change Game Folder...")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, ToolsAction::PickFolder(FolderTarget::PackageDir));
                                    cx.notify();
                                })),
                        )
                        .child(
                            components::secondary_button("tool-cache-root", "Change Cache / Build Drive...")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, ToolsAction::PickFolder(FolderTarget::CacheRoot));
                                    cx.notify();
                                })),
                        )
                        .child(
                            components::secondary_button("tool-data", "Change Vault / Saves Dir...")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, ToolsAction::PickFolder(FolderTarget::DataDir));
                                    cx.notify();
                                })),
                        )
                        .child(
                            components::secondary_button("tool-bkp", "Backup Saves")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, ToolsAction::BackupSaves);
                                    cx.notify();
                                })),
                        )
                        .child(
                            components::secondary_button("tool-logs", "Inspect Logs & Frame Times")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, ToolsAction::InspectLogs);
                                    cx.notify();
                                })),
                        )
                        .child(
                            components::secondary_button("tool-wizard", "Re-run Guided Setup Wizard")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, ToolsAction::RunSetupWizard);
                                    cx.notify();
                                })),
                        ),
                )
                .child(div().text_xs().text_color(theme::text_muted()).child(dxcache_msg)),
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
                        .child(div().text_sm().font_weight(gpui::FontWeight::BOLD).text_color(theme::accent_gold()).child("Community Support (Optional)"))
                        .child(div().text_xs().text_color(theme::text_muted()).child("If FitLixo Studio helped your setup, you can optionally support development via LivePix.")),
                )
                .child(components::livepix_qr_card(92.0)),
        )
}
