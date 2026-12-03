use gpui::{Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};

use crate::components;
use crate::state::AppState;
use crate::theme;

#[derive(Debug, Clone, Copy)]
pub enum UpdatesAction {
    FetchSourceLayer,
    DownloadDarner,
    ProvisionAllSdks,
    CheckStudioUpdate,
}

pub fn render_updates<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, UpdatesAction) + Copy + 'static,
) -> impl IntoElement {
    let studio_status = match &state.studio_update {
        Some(Ok(res)) if res.update_available => {
            format!(
                "Update available: v{} -> v{}",
                res.current_version, res.latest_version
            )
        }
        Some(Ok(res)) => format!("Up to date (v{})", res.current_version),
        Some(Err(e)) => format!("Check failed: {e}"),
        None => format!("Current: v{} (not checked yet)", env!("CARGO_PKG_VERSION")),
    };

    let d = &state.deps_status;

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            components::card()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::accent_cyan())
                        .child("1. Darner Runtime & Official SDK Stack"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(format!(
                            "Darner Tag: {} | Agility D3D12: {} | NVIDIA Streamline: {}/8 | AMD FSR 3: {}",
                            state.lockfile.darner.release_tag,
                            if d.agility_d3d12 { "OK" } else { "Missing" },
                            d.streamline_present_count,
                            if d.amd_fsr3 { "OK" } else { "Missing" },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            components::primary_button("upd-sdks", "Provision / Verify Full SDK Stack")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, UpdatesAction::ProvisionAllSdks);
                                    cx.notify();
                                })),
                        )
                        .child(
                            components::secondary_button("upd-darner", "Update darner.exe")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, UpdatesAction::DownloadDarner);
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .child(
            components::card()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::accent_magenta())
                        .child("2. Upstream Git Repositories & Patch Stack"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(format!(
                            "HEAD: {}  |  Branch: {}  |  Behind: {}",
                            state.source_repo.head_short,
                            state.source_repo.branch,
                            state.source_repo.commits_behind
                        )),
                )
                .child(
                    div().flex().child(
                        components::secondary_button("upd-fetch", "Fetch Upstream").on_click(
                            cx.listener(move |this, _, _, cx| {
                                on_action(this, UpdatesAction::FetchSourceLayer);
                                cx.notify();
                            }),
                        ),
                    ),
                ),
        )
        .child(
            components::card()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::accent_gold())
                        .child("3. FitLixo Studio & fitlixo PKI Releases"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_primary())
                        .child(studio_status),
                )
                .child(
                    div().flex().child(
                        components::secondary_button("upd-self", "Check GitHub Releases").on_click(
                            cx.listener(move |this, _, _, cx| {
                                on_action(this, UpdatesAction::CheckStudioUpdate);
                                cx.notify();
                            }),
                        ),
                    ),
                ),
        )
}
