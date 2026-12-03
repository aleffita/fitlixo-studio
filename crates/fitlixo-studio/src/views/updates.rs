use gpui::{Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};

use crate::components;
use crate::i18n::UiLang;
use crate::state::AppState;
use crate::theme;

#[derive(Debug, Clone, Copy)]
pub enum UpdatesAction {
    VerifyBootChain,
    DownloadDarner,
    ProvisionAllSdks,
    CheckStudioUpdate,
}

pub fn render_updates<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, UpdatesAction) + Copy + 'static,
) -> impl IntoElement {
    let lang = state.ui_lang;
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
    let busy = state.busy;
    let chain_status = match &state.darner_repo_probe {
        Some(Ok(h)) => format!("Verified cleanly ({h})"),
        Some(Err(e)) => format!("Verification failed: {e}"),
        None => "Boot Chain & Encrypted Source Vaults active".to_string(),
    };

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            components::card()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::accent_cyan())
                                .child(if lang == UiLang::PtBr {
                                    "1. Runtime Assinado & Pilha Oficial de SDKs"
                                } else {
                                    "1. Signed Patched Runtime & Official SDK Stack"
                                }),
                        )
                        .child(components::pill(
                            if d.core_ready_for_darner() {
                                "ALL CORE READY"
                            } else {
                                "REPAIR NEEDED"
                            },
                            if d.core_ready_for_darner() {
                                theme::status_ok()
                            } else {
                                theme::status_warn()
                            },
                        )),
                )
                .child(components::two_col_row(
                    components::status_badge_row(
                        "Signed Patched Runtime Binary",
                        &state.lockfile.darner.darner_dir.display().to_string(),
                        d.darner_exe,
                    ),
                    components::status_badge_row(
                        "Direct3D 12 Agility SDK 1.614.1",
                        "SHA-256 + Microsoft signature verified",
                        d.agility_d3d12,
                    ),
                ))
                .child(components::two_col_row(
                    components::status_badge_row(
                        "NVIDIA Streamline SDK 2.14.16",
                        &format!(
                            "{}/8 verified runtime libraries",
                            d.streamline_present_count
                        ),
                        d.streamline_dlss,
                    ),
                    components::status_badge_row(
                        "AMD FidelityFX FSR 3 SDK 2.4.0",
                        "Loader & frame generation DLLs verified",
                        d.amd_fsr3,
                    ),
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(if busy {
                            components::disabled_button(
                                "upd-sdks-busy",
                                "Installing / Verifying...",
                            )
                            .into_any_element()
                        } else {
                            components::primary_button(
                                "upd-sdks",
                                if lang == UiLang::PtBr {
                                    "Instalar / Verificar SDKs e Runtime"
                                } else {
                                    "Install / Verify Runtime & SDKs"
                                },
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_action(this, UpdatesAction::ProvisionAllSdks);
                                cx.notify();
                            }))
                            .into_any_element()
                        })
                        .child(
                            components::secondary_button(
                                "upd-darner",
                                "Update Signed Runtime Binary",
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    on_action(this, UpdatesAction::DownloadDarner);
                                    cx.notify();
                                },
                            )),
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
                        .child(if lang == UiLang::PtBr {
                            "2. Cadeia de Confiança (Boot Chain) e Blobs Criptografados"
                        } else {
                            "2. Boot Chain of Trust & Encrypted Vault Integrity"
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(chain_status),
                )
                .child(
                    div().flex().child(
                        components::secondary_button(
                            "upd-verify-chain",
                            if lang == UiLang::PtBr {
                                "Verificar Cadeia e Blobs"
                            } else {
                                "Verify Boot Chain & Blobs"
                            },
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_action(this, UpdatesAction::VerifyBootChain);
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
                        .text_color(theme::accent_gold())
                        .child("3. FitLixo Studio & fitlixo PKI Releases"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_primary())
                        .child(studio_status),
                )
                .child(div().flex().child(
                    components::secondary_button("upd-self", "Check GitHub Releases").on_click(
                        cx.listener(move |this, _, _, cx| {
                            on_action(this, UpdatesAction::CheckStudioUpdate);
                            cx.notify();
                        }),
                    ),
                )),
        )
}
