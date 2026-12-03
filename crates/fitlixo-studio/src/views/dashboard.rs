use fitlixo_core::domain::lockfile::RuntimeBackend;
use fitlixo_core::domain::string_vault::{sid, sv};
use gpui::{Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};

use crate::components;
use crate::state::AppState;
use crate::theme;

#[derive(Debug, Clone, Copy)]
pub enum DashAction {
    SelectRuntime(RuntimeBackend),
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
    let rt = state.lockfile.active_runtime;
    let pkg_ok = state.pkg_validation.as_ref().is_some_and(|v| v.is_valid);
    let rt_ready = match rt {
        RuntimeBackend::Darner => state.darner_sdk.darner_exe_present,
        RuntimeBackend::XMem => state.lockfile.xmem.xmem_dir.join("run.sh").exists(),
        RuntimeBackend::SourceLayer => state.source_repo.exists,
    };
    let stars = [
        pkg_ok,
        rt_ready,
        state.rig.git_ok,
        state.rig.cuda_uma.uva_interop_eligible,
        state.boot_certified,
    ]
    .into_iter()
    .filter(|&b| b)
    .count() as u8;

    let active_profile = state.lockfile.active_profile_cfg();
    let rt_opts = vec![
        ("Windows Layer".to_string(), RuntimeBackend::Darner),
        ("Linux / WSL".to_string(), RuntimeBackend::XMem),
        ("Custom Source".to_string(), RuntimeBackend::SourceLayer),
    ];

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .rounded_xl()
                .border_1()
                .border_color(theme::border_subtle())
                .bg(theme::sunset_banner_gradient())
                .p_5()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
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
                                    "Profile: {}  |  GPU: {} ({} MiB)",
                                    active_profile.display_name,
                                    state.rig.cuda_uma.gpu_name,
                                    state.rig.cuda_uma.vram_mb,
                                )),
                        )
                        .child(div().mt_1().flex().items_center().child(
                            components::segmented_selector(
                                "dash-rt-sel",
                                &rt_opts,
                                &rt,
                                cx,
                                move |this, backend, _| {
                                    on_action(this, DashAction::SelectRuntime(backend));
                                },
                            ),
                        )),
                )
                .child(components::retro_sun_canvas(120.0, 90.0)),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .child(
                    components::primary_button(
                        "btn-launch",
                        if state.busy { "RUNNING..." } else { "LAUNCH" },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_action(this, DashAction::Launch(false));
                        cx.notify();
                    })),
                )
                .child(
                    components::secondary_button("btn-dry-run", "Dry Run").on_click(cx.listener(
                        move |this, _, _, cx| {
                            on_action(this, DashAction::Launch(true));
                            cx.notify();
                        },
                    )),
                )
                .child(
                    components::secondary_button("btn-certify", "Prepare Shader Cache").on_click(
                        cx.listener(move |this, _, _, cx| {
                            on_action(this, DashAction::FastShadersAndCertify);
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    components::secondary_button("btn-hud", "Open Quick HUD").on_click(
                        cx.listener(move |this, _, _, cx| {
                            on_action(this, DashAction::OpenCompanionHud);
                            cx.notify();
                        }),
                    ),
                ),
        )
        .child(
            div()
                .flex()
                .gap_3()
                .child(
                    components::card()
                        .flex_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::accent_cyan())
                                .child("Application & Runtime"),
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
                                    "Package: Not configured (select in Tools & Storage)"
                                        .to_string()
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
                                    "Runtime Binary: Ready"
                                } else {
                                    "Runtime Binary: Install via Updates or Setup Wizard"
                                }),
                        ),
                )
                .child(
                    components::card()
                        .flex_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::accent_magenta())
                                .child("System Memory & GPU Bridge"),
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
                        ),
                ),
        )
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
