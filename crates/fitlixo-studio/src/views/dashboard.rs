use fitlixo_core::domain::lockfile::RuntimeBackend;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div,
};

use crate::components;
use crate::state::{AppState, NavSection};
use crate::theme;

#[derive(Debug, Clone, Copy)]
pub enum DashAction {
    SelectRuntime(RuntimeBackend),
    Launch(bool),
    CertifyBoot,
    KillZombies,
    GoTo(NavSection),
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

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .rounded_xl()
                .border_1()
                .border_color(theme::border_neon())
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
                                        .child("FITLIXO STUDIO"),
                                )
                                .child(components::five_star_badge(stars))
                                .child(if state.boot_certified {
                                    components::pill(
                                        "O(1) SMART BOOT CERTIFIED",
                                        theme::status_ok(),
                                    )
                                } else {
                                    components::pill(
                                        "WARMUP / PRECOMPILE NEEDED",
                                        theme::status_warn(),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme::text_muted())
                                .child(format!(
                                    "Profile: {}  |  GPU: {} ({} MiB)  |  CUDA UVA: {}",
                                    active_profile.display_name,
                                    state.rig.cuda_uma.gpu_name,
                                    state.rig.cuda_uma.vram_mb,
                                    if state.rig.cuda_uma.uva_interop_eligible {
                                        "ELIGIBLE"
                                    } else {
                                        "N/A"
                                    }
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .mt_2()
                                .child(rt_pill(
                                    "rt-darner",
                                    "Darner (Prebuilt / Rig)",
                                    rt == RuntimeBackend::Darner,
                                    RuntimeBackend::Darner,
                                    cx,
                                    on_action,
                                ))
                                .child(rt_pill(
                                    "rt-xmem",
                                    "XMem (Linux UMA)",
                                    rt == RuntimeBackend::XMem,
                                    RuntimeBackend::XMem,
                                    cx,
                                    on_action,
                                ))
                                .child(rt_pill(
                                    "rt-src",
                                    "SourceLayer (Custom)",
                                    rt == RuntimeBackend::SourceLayer,
                                    RuntimeBackend::SourceLayer,
                                    cx,
                                    on_action,
                                )),
                        ),
                )
                .child(components::retro_sun_canvas(120.0, 90.0)),
        )
        .child(
            div()
                .flex()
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
                    components::secondary_button("btn-dry-run", "DRY RUN").on_click(cx.listener(
                        move |this, _, _, cx| {
                            on_action(this, DashAction::Launch(true));
                            cx.notify();
                        },
                    )),
                )
                .child(
                    components::secondary_button("btn-certify", "CERTIFY O(1) BOOT").on_click(
                        cx.listener(move |this, _, _, cx| {
                            on_action(this, DashAction::CertifyBoot);
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    components::secondary_button("btn-setup-wiz", "ONBOARDING").on_click(
                        cx.listener(move |this, _, _, cx| {
                            on_action(this, DashAction::GoTo(NavSection::Onboarding));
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
                                .child("Package & Runtime"),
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
                                    format!(
                                        "GDK Package: Valid ({})",
                                        state.lockfile.package_exe_name
                                    )
                                } else {
                                    "GDK Package: Missing or incomplete (set in Onboarding)"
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
                                    "Active Runtime: Ready"
                                } else {
                                    "Active Runtime: Not provisioned yet"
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
                                .child("Lyapunov & CUDA UVA Doctor"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme::text_primary())
                                .child(format!(
                                    "Free RAM: {} MiB  |  Free Commit: {} MiB  |  CC: {}",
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
                                    "Workers: {}  |  KEEP_FREE: {} MiB  |  FG: {}",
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
                        components::danger_button("btn-kill-zombies", "TERMINATE").on_click(
                            cx.listener(move |this, _, _, cx| {
                                on_action(this, DashAction::KillZombies);
                                cx.notify();
                            }),
                        ),
                    ),
            )
        })
}

fn rt_pill<T: 'static>(
    id: &'static str,
    label: &'static str,
    active: bool,
    backend: RuntimeBackend,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, DashAction) + Copy + 'static,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_lg()
        .cursor_pointer()
        .border_1()
        .border_color(if active {
            theme::accent_cyan()
        } else {
            theme::border_subtle()
        })
        .bg(if active {
            theme::bg_elevated()
        } else {
            theme::bg_surface()
        })
        .text_xs()
        .text_color(if active {
            theme::text_primary()
        } else {
            theme::text_muted()
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            on_action(this, DashAction::SelectRuntime(backend));
            cx.notify();
        }))
        .child(label)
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
