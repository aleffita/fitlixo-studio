use gpui::{Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};

use crate::components;
use crate::state::AppState;
use crate::theme;

#[derive(Debug, Clone, Copy)]
pub enum UpdatesAction {
    FetchSourceLayer,
    DownloadDarner,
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
                        .child("1. Darner (tyr0nsur/Darner)"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(format!(
                            "Installed Tag: {}",
                            state.lockfile.darner.release_tag
                        )),
                )
                .child(
                    components::primary_button("upd-darner", "Download Latest darner.exe")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_action(this, UpdatesAction::DownloadDarner);
                            cx.notify();
                        })),
                ),
        )
        .child(
            components::card()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::accent_magenta())
                        .child("2. SourceLayer Git Repository"),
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
                    components::secondary_button("upd-fetch", "Fetch Upstream").on_click(
                        cx.listener(move |this, _, _, cx| {
                            on_action(this, UpdatesAction::FetchSourceLayer);
                            cx.notify();
                        }),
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
                        .child("3. FitLixo Studio & fitlixo PKI"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_primary())
                        .child(studio_status),
                )
                .child(
                    components::secondary_button("upd-self", "Check GitHub Releases").on_click(
                        cx.listener(move |this, _, _, cx| {
                            on_action(this, UpdatesAction::CheckStudioUpdate);
                            cx.notify();
                        }),
                    ),
                ),
        )
}
