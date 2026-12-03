use fitlixo_core::domain::string_vault::{sid, sv};
use gpui::{Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};

use crate::components;
use crate::i18n::UiLang;
use crate::state::AppState;
use crate::theme;

#[derive(Debug, Clone, Copy)]
pub enum DashAction {
    Launch(bool),
    FastShadersAndCertify,
    OpenCompanionHud,
    KillZombies,
}

pub fn render_dashboard<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, DashAction) + Copy + 'static,
) -> impl IntoElement {
    let lang = state.ui_lang;
    let pkg_ok = state.pkg_validation.as_ref().is_some_and(|v| v.is_valid);
    let rt_ready = state.darner_sdk.darner_exe_present;
    let stars = [
        pkg_ok,
        rt_ready,
        state.deps_status.agility_d3d12,
        state.rig.cuda_uma.uva_interop_eligible,
        state.boot_certified,
    ]
    .into_iter()
    .filter(|&b| b)
    .count() as u8;

    let active_profile = state.lockfile.active_profile_cfg();
    let res_label = match state.f1_settings.get("DARNER_MENU_RES") {
        "720" => "720p (Compact)",
        "1080" => "1080p",
        "1080to1440" => "1080p→1440p",
        "1440" => "1440p",
        "4k" => "4K (2160p)",
        other if !other.is_empty() => other,
        _ => "1440p",
    };
    let preset_label = state.f1_settings.get("DARNER_MENU_PRESET");
    let dlss_label = state.f1_settings.get("DARNER_MENU_DLSS");
    let fg_label = state.f1_settings.get("DARNER_MENU_FRAMEGEN");
    let fg_type = state.f1_settings.get("DARNER_MENU_FG_TYPE");
    let fps_cap = state.f1_settings.get("DARNER_MENU_FPS");
    let cache_root = state.lockfile.runtime_root();

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .w_full()
                .min_w_0()
                .rounded_xl()
                .border_1()
                .border_color(theme::border_subtle())
                .bg(theme::sunset_banner_gradient())
                .p_5()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .text_xl()
                                        .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                        .text_color(theme::text_primary())
                                        .child(sv(sid::APP_NAME)),
                                )
                                .child(components::five_star_badge(stars))
                                .child(if state.boot_certified {
                                    components::pill(sv(sid::BOOT_READY_BADGE), theme::status_ok())
                                } else {
                                    components::pill(
                                        sv(sid::BOOT_NEEDED_BADGE),
                                        theme::status_warn(),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme::text_muted())
                                .child(format!(
                                    "{}: {}  |  GPU: {} ({} MiB)",
                                    if lang == UiLang::PtBr {
                                        "Perfil"
                                    } else {
                                        "Profile"
                                    },
                                    active_profile.display_name,
                                    state.rig.cuda_uma.gpu_name,
                                    state.rig.cuda_uma.vram_mb,
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(components::pill(
                                    if lang == UiLang::PtBr {
                                        "RUNTIME INTEGRADO FITLIXO"
                                    } else {
                                        "INTEGRATED FITLIXO RUNTIME"
                                    },
                                    theme::accent_cyan(),
                                ))
                                .child(components::pill(
                                    format!("RES: {res_label}"),
                                    theme::accent_gold(),
                                ))
                                .child(components::pill(
                                    format!("PRESET: {}", preset_label.to_uppercase()),
                                    theme::accent_magenta(),
                                )),
                        ),
                )
                .child(components::retro_sun_canvas(110.0, 82.0)),
        )
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_wrap()
                .gap_3()
                .child(
                    components::primary_button(
                        "btn-launch",
                        if state.busy {
                            crate::i18n::nav_label(lang, "running")
                        } else {
                            crate::i18n::nav_label(lang, "launch")
                        },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_action(this, DashAction::Launch(false));
                        cx.notify();
                    })),
                )
                .child(
                    components::secondary_button(
                        "btn-dry-run",
                        if lang == UiLang::PtBr {
                            "Teste Sem Abrir"
                        } else {
                            "Dry Run"
                        },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_action(this, DashAction::Launch(true));
                        cx.notify();
                    })),
                )
                .child(
                    components::secondary_button(
                        "btn-certify",
                        if lang == UiLang::PtBr {
                            "Preparar Cache de Shaders"
                        } else {
                            "Prepare Shader Cache"
                        },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_action(this, DashAction::FastShadersAndCertify);
                        cx.notify();
                    })),
                )
                .child(
                    components::secondary_button("btn-hud", "Open Quick HUD").on_click(cx.listener(
                        move |this, _, _, cx| {
                            on_action(this, DashAction::OpenCompanionHud);
                            cx.notify();
                        },
                    )),
                ),
        )
        .child(components::two_col_row(
            components::card()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::accent_cyan())
                        .child(if lang == UiLang::PtBr {
                            "Aplicativo e Configuração Ativa"
                        } else {
                            "Application & Active Launch Config"
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(if pkg_ok {
                            theme::status_ok()
                        } else {
                            theme::status_err()
                        })
                        .child(if pkg_ok {
                            format!("Package: Ready ({})", state.lockfile.package_exe_name)
                        } else {
                            "Package: Not configured (select in Tools & Storage)".to_string()
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(if rt_ready {
                            theme::status_ok()
                        } else {
                            theme::status_warn()
                        })
                        .child(if rt_ready {
                            format!(
                                "Signed Runtime Binary: Ready ({})",
                                state.lockfile.darner.release_tag
                            )
                        } else {
                            "Signed Runtime Binary: Install via Updates & SDKs".to_string()
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_primary())
                        .child(format!(
                            "Target: {res_label} | Upscaler: {dlss_label} | FG: {fg_label} ({fg_type}) | FPS: {fps_cap}"
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(format!(
                            "Cache Home: {}",
                            components::compact_text(&cache_root.display().to_string(), 62)
                        )),
                ),
            components::card()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::accent_magenta())
                        .child(if lang == UiLang::PtBr {
                            "Memória do Sistema e GPU Bridge"
                        } else {
                            "System Memory & GPU Bridge"
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_primary())
                        .child(format!(
                            "Free RAM: {} MiB  |  Commit Headroom: {} MiB  |  CC: {}",
                            state.rig.avail_phys_mb,
                            state.rig.avail_commit_mb,
                            state.rig.cuda_uma.compute_cap
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(format!(
                            "Worker Threads: {}  |  Reserve Floor: {} MiB  |  FG: {}",
                            state.rig.cuda_uma.recommended_workers,
                            state.rig.cuda_uma.recommended_keep_free_mb,
                            state.rig.recommended_frame_gen
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(format!(
                            "SDK Stack: Agility={} | Streamline={}/8 | FSR3={}",
                            if state.deps_status.agility_d3d12 {
                                "OK"
                            } else {
                                "Missing"
                            },
                            state.deps_status.streamline_present_count,
                            if state.deps_status.amd_fsr3 {
                                "OK"
                            } else {
                                "Missing"
                            }
                        )),
                ),
        ))
        .when(!state.rig.running_runtime_processes.is_empty(), |this| {
            this.child(
                components::neon_card()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::status_warn())
                            .child(format!(
                                "Active Runtime Processes: {}",
                                state.rig.running_runtime_processes.join(", ")
                            )),
                    )
                    .child(
                        components::danger_button("btn-kill-zombies", "Terminate").on_click(
                            cx.listener(move |this, _, _, cx| {
                                on_action(this, DashAction::KillZombies);
                                cx.notify();
                            }),
                        ),
                    ),
            )
        })
}

trait DivExt {
    fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self
    where
        Self: Sized;
}

impl DivExt for gpui::Div {
    fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }
}
