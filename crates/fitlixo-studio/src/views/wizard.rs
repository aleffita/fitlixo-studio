use fitlixo_core::domain::f1_settings::F1Preset;
use fitlixo_core::domain::lockfile::RuntimeBackend;
use fitlixo_core::domain::string_vault::{sid, sv};
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, px,
};

use crate::components;
use crate::state::{AppState, FolderTarget};
use crate::theme;

#[derive(Debug, Clone, Copy)]
pub enum WizardAction {
    GoStep(u8),
    RefreshDoctor,
    PickFolder(FolderTarget),
    SelectRuntime(RuntimeBackend),
    ApplyPreset(F1Preset),
    SetSourceBuild(bool),
    ToggleMfgUnlocker,
    ToggleDarnerPreload,
    ProbeRepos,
    PasteMirror(RuntimeBackend),
    ResetDefaultRepos,
    ProvisionAll,
    RunFastShaders,
    UnlockApp(bool),
}

pub fn render_wizard<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let step = state.wizard_step.clamp(1, 5);
    let step_labels = [
        (1, "System Check"),
        (2, "Folders"),
        (3, "Repositories & Profile"),
        (4, "Dependencies"),
        (5, "Shader Cache"),
    ];

    let header = div()
        .w_full()
        .px_6()
        .py_4()
        .bg(theme::bg_surface())
        .border_b_1()
        .border_color(theme::border_subtle())
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                .text_color(theme::accent_magenta())
                                .child(sv(sid::APP_NAME)),
                        )
                        .child(components::pill("INITIAL SETUP", theme::accent_cyan())),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(format!("Step {step} of 5")),
                ),
        )
        .child(
            div().flex().flex_wrap().gap_2().children(
                step_labels
                    .into_iter()
                    .map(|(n, label)| components::step_pill(n, label, step == n, step > n)),
            ),
        );

    let body_content = match step {
        1 => render_step_1_welcome(state, cx, on_action).into_any_element(),
        2 => render_step_2_folders(state, cx, on_action).into_any_element(),
        3 => render_step_3_repos(state, cx, on_action).into_any_element(),
        4 => render_step_4_provision(state, cx, on_action).into_any_element(),
        _ => render_step_5_shaders(state, cx, on_action).into_any_element(),
    };

    let step_next_cb = move |next_step: u8| {
        move |this: &mut T, _: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut Context<T>| {
            on_action(this, WizardAction::GoStep(next_step), cx);
            cx.notify();
        }
    };

    let back_btn = if step > 1 {
        Some(
            components::secondary_button("wiz-back", "← Back")
                .on_click(cx.listener(step_next_cb(step.saturating_sub(1)))),
        )
    } else {
        None
    };

    let next_cta = match step {
        1 => components::primary_button("wiz-next-1", "Continue →")
            .on_click(cx.listener(step_next_cb(2)))
            .into_any_element(),
        2 => components::primary_button("wiz-next-2", "Continue →")
            .on_click(cx.listener(step_next_cb(3)))
            .into_any_element(),
        3 => components::primary_button("wiz-next-3", "Continue →")
            .on_click(cx.listener(step_next_cb(4)))
            .into_any_element(),
        4 => components::primary_button("wiz-next-4", "Continue →")
            .on_click(cx.listener(step_next_cb(5)))
            .into_any_element(),
        _ => components::primary_button("wiz-unlock", "Finish Setup")
            .on_click(cx.listener(move |this, _, _, cx| {
                on_action(this, WizardAction::UnlockApp(false), cx);
                cx.notify();
            }))
            .into_any_element(),
    };

    let footer = div()
        .w_full()
        .px_6()
        .py_3()
        .bg(theme::bg_surface())
        .border_t_1()
        .border_color(theme::border_subtle())
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .children(back_btn)
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(if state.busy {
                            "Operation running..."
                        } else {
                            "Configuration saved automatically."
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .children(if step == 5 {
                    Some(
                        components::secondary_button("wiz-unlock-play", "Finish & Launch")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_action(this, WizardAction::UnlockApp(true), cx);
                                cx.notify();
                            })),
                    )
                } else {
                    None
                })
                .child(next_cta),
        );

    div()
        .size_full()
        .bg(theme::bg_canvas())
        .text_color(theme::text_primary())
        .flex()
        .flex_col()
        .child(header)
        .child(
            div()
                .id("wiz-scroll")
                .flex_1()
                .overflow_y_scroll()
                .p_6()
                .flex()
                .justify_center()
                .child(div().w_full().max_w(px(900.0)).child(body_content)),
        )
        .child(footer)
}

fn render_step_1_welcome<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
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
                        .gap_1p5()
                        .child(
                            div()
                                .text_xl()
                                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                .text_color(theme::text_primary())
                                .child("Welcome to FitLixo Studio"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme::text_muted())
                                .child("One-time guided setup for runtime repositories, SDK dependencies, and fast shader preparation."),
                        ),
                )
                .child(components::retro_sun_canvas(120.0, 88.0)),
        )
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
                                .child("System Check"),
                        )
                        .child(
                            components::secondary_button("wiz-rescan", "Re-scan")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, WizardAction::RefreshDoctor, cx);
                                    cx.notify();
                                })),
                        ),
                )
                .child(components::status_badge_row(
                    "Graphics & Compute Hardware",
                    &format!(
                        "{} ({} MiB VRAM, CC {}) — Recommended Frame Gen: {}",
                        state.rig.cuda_uma.gpu_name,
                        state.rig.cuda_uma.vram_mb,
                        state.rig.cuda_uma.compute_cap,
                        state.rig.recommended_frame_gen
                    ),
                    state.rig.cuda_uma.cuda_driver_present || state.rig.cuda_uma.vram_mb > 0,
                ))
                .child(components::status_badge_row(
                    "System Memory Allocation",
                    &format!(
                        "{} MiB Free RAM | {} MiB Commit Headroom | Worker Threads: {}",
                        state.rig.avail_phys_mb,
                        state.rig.avail_commit_mb,
                        state.rig.cuda_uma.recommended_workers
                    ),
                    true,
                ))
                .child(components::status_badge_row(
                    "Build & Repository Tools",
                    &format!(
                        "Git: {} | Rust Cargo: {} | MSVC: {} | No SDK installation needed",
                        if state.rig.git_ok { "Ready" } else { "Missing" },
                        if state.rig.cargo_ok { "Ready" } else { "Optional" },
                        if state.rig.msvc_ok { "Ready" } else { "Optional" }
                    ),
                    state.rig.git_ok,
                )),
        )
}

fn render_step_2_folders<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let pkg_valid = state.pkg_validation.as_ref().is_some_and(|v| v.is_valid);
    let pkg_detail = match &state.pkg_validation {
        Some(v) if v.is_valid => format!(
            "{} (Entry: {}, {} DLLs verified)",
            v.dir.display(),
            v.exe_name.as_deref().unwrap_or("?"),
            v.dll_count
        ),
        Some(v) => format!(
            "{} (Missing entrypoint executable or sibling libraries)",
            v.dir.display()
        ),
        None => "Not selected — click below to choose your game folder.".to_string(),
    };

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            components::card()
                .child(
                    div()
                        .text_base()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::text_primary())
                        .child("Application Folder"),
                )
                .child(components::status_badge_row(
                    "Game Root Directory",
                    &pkg_detail,
                    pkg_valid,
                ))
                .child(
                    div().flex().child(
                        components::primary_button("wiz-pick-pkg", "Select Folder in Explorer...")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_action(
                                    this,
                                    WizardAction::PickFolder(FolderTarget::PackageDir),
                                    cx,
                                );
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
                        .text_color(theme::accent_cyan())
                        .child("Workspace Directories"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(format!(
                            "Runtime Binary & SDKs: {}",
                            state.lockfile.darner.darner_dir.display()
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(format!(
                            "Linux Bridge Repository: {}",
                            state.lockfile.xmem.xmem_dir.display()
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(format!(
                            "Cache & Saves Directory: {}",
                            state.lockfile.data_dir.display()
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            components::secondary_button("wiz-dir-darner", "Change Runtime Dir...")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(
                                        this,
                                        WizardAction::PickFolder(FolderTarget::DarnerDir),
                                        cx,
                                    );
                                    cx.notify();
                                })),
                        )
                        .child(
                            components::secondary_button(
                                "wiz-dir-xmem",
                                "Change Linux Repo Dir...",
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    on_action(
                                        this,
                                        WizardAction::PickFolder(FolderTarget::XMemDir),
                                        cx,
                                    );
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            components::secondary_button("wiz-dir-data", "Change Cache Dir...")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(
                                        this,
                                        WizardAction::PickFolder(FolderTarget::DataDir),
                                        cx,
                                    );
                                    cx.notify();
                                })),
                        ),
                ),
        )
}

fn render_step_3_repos<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let probe_label = |res: &Option<Result<String, String>>| match res {
        Some(Ok(h)) => format!("Reachable ({h})"),
        Some(Err(e)) => format!("Unreachable ({e}) — paste mirror URL below"),
        None => "Pre-configured upstream source".to_string(),
    };
    let probe_ok = |res: &Option<Result<String, String>>| matches!(res, Some(Ok(_)) | None);

    let rt_opts = vec![
        ("Windows Native Layer".to_string(), RuntimeBackend::Darner),
        ("Linux / WSL Layer".to_string(), RuntimeBackend::XMem),
        ("Custom Source".to_string(), RuntimeBackend::SourceLayer),
    ];

    let cur_preset = F1Preset::from_str_loose(state.f1_settings.get("DARNER_MENU_PRESET"));
    let preset_opts = vec![
        (
            sv(sid::CFG_PRESET_LOWEST).to_string(),
            F1Preset::Tier1MaxFps,
        ),
        (sv(sid::CFG_PRESET_HIGH).to_string(), F1Preset::High),
        (sv(sid::CFG_PRESET_MAX).to_string(), F1Preset::Max),
    ];

    div()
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
                                .text_base()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::text_primary())
                                .child("Upstream Repositories & Mirrors"),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(
                                    components::secondary_button("wiz-probe-repos", "Check Availability")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            on_action(this, WizardAction::ProbeRepos, cx);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    components::secondary_button("wiz-reset-repos", "Reset Defaults")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            on_action(this, WizardAction::ResetDefaultRepos, cx);
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .child(components::status_badge_row(
                    &format!("Primary Repository: {}", state.lockfile.darner.repo_url),
                    &probe_label(&state.darner_repo_probe),
                    probe_ok(&state.darner_repo_probe),
                ))
                .child(
                    div().flex().child(
                        components::secondary_button("wiz-mirror-darner", "Use Clipboard Mirror URL")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_action(this, WizardAction::PasteMirror(RuntimeBackend::Darner), cx);
                                cx.notify();
                            })),
                    ),
                )
                .child(components::status_badge_row(
                    &format!("Memory Companion Repo: {}", state.lockfile.xmem.repo_url),
                    &probe_label(&state.xmem_repo_probe),
                    probe_ok(&state.xmem_repo_probe),
                ))
                .child(
                    div().flex().child(
                        components::secondary_button("wiz-mirror-xmem", "Use Clipboard Mirror URL")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_action(this, WizardAction::PasteMirror(RuntimeBackend::XMem), cx);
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
                        .text_color(theme::accent_cyan())
                        .child("Installation Track & Default Profile"),
                )
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(components::radio_card(
                            "wiz-track-rel",
                            "Prebuilt Release + Official SDKs",
                            "Downloads verified signed release binary and SDKs automatically.",
                            !state.wizard_build_from_source,
                            cx,
                            move |this, cx| on_action(this, WizardAction::SetSourceBuild(false), cx),
                        ))
                        .child(components::radio_card(
                            "wiz-track-src",
                            "Clone, Patch & Build from Source",
                            "Clones upstream Git repo, applies local patch stack, and compiles with Cargo.",
                            state.wizard_build_from_source,
                            cx,
                            move |this, cx| on_action(this, WizardAction::SetSourceBuild(true), cx),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .pt_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme::text_muted())
                                .child("Active Execution Layer"),
                        )
                        .child(components::segmented_selector(
                            "wiz-rt-sel",
                            &rt_opts,
                            &state.lockfile.active_runtime,
                            cx,
                            move |this, rt, cx| on_action(this, WizardAction::SelectRuntime(rt), cx),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme::text_muted())
                                .child("Graphics Quality Tier"),
                        )
                        .child(components::segmented_selector(
                            "wiz-preset-sel",
                            &preset_opts,
                            &cur_preset,
                            cx,
                            move |this, p, cx| on_action(this, WizardAction::ApplyPreset(p), cx),
                        )),
                ),
        )
}

fn render_step_4_provision<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let d = &state.deps_status;
    div()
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
                                .text_base()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::text_primary())
                                .child("Runtime & SDK Dependencies"),
                        )
                        .child(components::pill(
                            if d.core_ready_for_darner() {
                                "ALL READY"
                            } else {
                                "SETUP REQUIRED"
                            },
                            if d.core_ready_for_darner() {
                                theme::status_ok()
                            } else {
                                theme::status_warn()
                            },
                        )),
                )
                .child(components::status_badge_row(
                    "Runtime Executable",
                    &format!(
                        "Release: {} | Destination: {}",
                        state.lockfile.darner.release_tag,
                        state.lockfile.darner.darner_dir.display()
                    ),
                    d.darner_exe,
                ))
                .child(components::status_badge_row(
                    "Microsoft Direct3D 12 Agility SDK 1.614.1",
                    "D3D12Core.dll verified via SHA-256 and Microsoft digital signature",
                    d.agility_d3d12,
                ))
                .child(components::status_badge_row(
                    "NVIDIA Streamline SDK 2.14.16 (DLSS + Frame Gen + Reflex)",
                    &format!(
                        "{}/8 verified NVIDIA runtime libraries",
                        d.streamline_present_count
                    ),
                    d.streamline_dlss,
                ))
                .child(components::status_badge_row(
                    "AMD FidelityFX FSR 3 SDK 2.4.0",
                    "Loader and frame generation libraries verified via SHA-256",
                    d.amd_fsr3,
                ))
                .child(components::switch_control(
                    "wiz-mfg-sw",
                    "Install Multi-Frame Mod (Optional)",
                    "Enables frame generation support on RTX 20 and 30 series GPUs",
                    state.wizard_include_mfg,
                    cx,
                    move |this, cx| on_action(this, WizardAction::ToggleMfgUnlocker, cx),
                ))
                .child(
                    div().flex().pt_1().child(
                        components::primary_button(
                            "wiz-provision-all",
                            if state.busy {
                                "Installing Dependencies..."
                            } else {
                                "Install All Dependencies"
                            },
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_action(this, WizardAction::ProvisionAll, cx);
                            cx.notify();
                        })),
                    ),
                ),
        )
        .child(
            components::card()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::accent_cyan())
                        .child("Installer Output"),
                )
                .children(state.logs.iter().rev().take(5).rev().map(|line| {
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(line.clone())
                })),
        )
}

fn render_step_5_shaders<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let ratio = match &state.shader_progress {
        Some(p) if p.total > 0 => (p.done as f32) / (p.total as f32),
        _ if state.boot_certified => 1.0,
        _ => 0.0,
    };
    let phase_label = state
        .shader_progress
        .as_ref()
        .map(|p| p.phase.clone())
        .unwrap_or_else(|| {
            if state.boot_certified {
                "Shader cache and fast-boot manifest verified.".to_string()
            } else {
                "Ready to build indexed shader cache.".to_string()
            }
        });

    let metrics_line = match &state.shader_report {
        Some(Ok(r)) => format!(
            "Files Scanned: {} | Containers: {} | Indexed: {} | Size: {} KiB | Elapsed: {} ms",
            r.artifacts_scanned,
            r.dxbc_containers_found,
            r.total_vault_entries,
            r.vault_pack_bytes / 1024,
            r.elapsed_ms,
        ),
        Some(Err(e)) => format!("Error: {e}"),
        None => format!(
            "Worker Threads: {} | Lazy Pipeline Compilation Enabled",
            state.rig.cuda_uma.recommended_workers
        ),
    };

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            components::card()
                .child(
                    div()
                        .text_base()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::text_primary())
                        .child("Shader Cache & Boot Preparation"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child("Builds the persistent indexed binary cache and configures parallel shader workers to eliminate long startup stalls."),
                )
                .child(components::progress_bar(ratio))
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::accent_cyan())
                        .child(phase_label),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_primary())
                        .child(metrics_line),
                )
                .child(components::switch_control(
                    "wiz-preload-sw",
                    "Chain Runtime Pipeline Warmup",
                    "Streams existing runtime shader warmup silently without opening secondary windows",
                    state.wizard_run_darner_preload,
                    cx,
                    move |this, cx| on_action(this, WizardAction::ToggleDarnerPreload, cx),
                ))
                .child(
                    div().flex().pt_1().child(
                        components::primary_button(
                            "wiz-run-shaders",
                            if state.busy {
                                "Preparing Shaders..."
                            } else {
                                "Prepare Shader Cache"
                            },
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_action(this, WizardAction::RunFastShaders, cx);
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
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::accent_gold())
                                .child("Community Support (Optional)"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme::text_muted())
                                .child("All features unlock unconditionally when setup completes."),
                        ),
                )
                .child(components::livepix_qr_card(88.0)),
        )
}
