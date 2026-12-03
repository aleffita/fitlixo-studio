mod components;
mod overlay;
mod state;
mod theme;
mod views;

use std::time::Duration;

use fitlixo_core::domain::qr::livepix_qr_svg;
use fitlixo_core::services::updater_service;
use gpui::{
    App, Application, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, WindowBounds, WindowOptions, div, prelude::*, px,
    size,
};

use crate::state::{AppState, NavSection};
use crate::views::config::ConfigAction;
use crate::views::dashboard::DashAction;
use crate::views::onboarding::OnboardingAction;
use crate::views::tools::ToolsAction;
use crate::views::updates::UpdatesAction;

struct FitLixoStudioApp {
    state: AppState,
}

impl FitLixoStudioApp {
    fn new_with_tab(initial_tab: NavSection, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let should_stop = this
                    .update(cx, |app, cx| {
                        if app.state.poll_events() {
                            cx.notify();
                        }
                    })
                    .is_err();
                if should_stop {
                    break;
                }
            }
        })
        .detach();

        let mut state = AppState::new();
        state.active_tab = initial_tab;
        Self { state }
    }

    fn handle_dash(&mut self, action: DashAction) {
        match action {
            DashAction::SelectRuntime(rt) => {
                self.state.lockfile.active_runtime = rt;
                self.state.save_lock();
                self.state
                    .push_log(format!("[*] Active runtime switched to: {rt:?}"));
            }
            DashAction::Launch(dry_run) => self.state.launch_runtime(dry_run),
            DashAction::CertifyBoot => self.state.certify_smart_boot_now(),
            DashAction::KillZombies => self.state.kill_zombies(),
            DashAction::GoTo(tab) => self.state.active_tab = tab,
        }
    }

    fn handle_onboarding(&mut self, action: OnboardingAction) {
        match action {
            OnboardingAction::PickFolder(target) => self.state.pick_folder_async(target),
            OnboardingAction::RefreshDoctor => self.state.run_rig_doctor_async(),
            OnboardingAction::DownloadDarner => self.state.download_darner_async(),
        }
    }

    fn handle_config(&mut self, action: ConfigAction) {
        match action {
            ConfigAction::SwitchSubTab(tab) => self.state.config_subtab = tab,
            ConfigAction::ApplyPreset(preset) => self.state.apply_f1_preset(preset),
            ConfigAction::CycleF1(key, options) => self.state.cycle_f1_setting(key, options),
            ConfigAction::ResetF1 => self.state.reset_f1_settings(),
            ConfigAction::SelectProfile(key) => {
                self.state.lockfile.active_profile = key.clone();
                self.state.save_lock();
                self.state.push_log(format!("[*] Active profile: {key}"));
            }
            ConfigAction::ToggleFullscreen => {
                let key = self.state.lockfile.active_profile.clone();
                if let Some(p) = self.state.lockfile.profiles.get_mut(&key) {
                    p.fullscreen = !p.fullscreen;
                }
                self.state.save_lock();
            }
            ConfigAction::ToggleSmartBootLock => {
                self.state.lockfile.shader_accel.smart_boot_lock =
                    !self.state.lockfile.shader_accel.smart_boot_lock;
                self.state.save_lock();
            }
        }
    }

    fn handle_updates(&mut self, action: UpdatesAction) {
        match action {
            UpdatesAction::FetchSourceLayer => self.state.fetch_source_status_async(),
            UpdatesAction::DownloadDarner => self.state.download_darner_async(),
            UpdatesAction::CheckStudioUpdate => self.state.check_studio_updates_async(),
        }
    }

    fn handle_tools(&mut self, action: ToolsAction) {
        match action {
            ToolsAction::BackupSaves => self.state.backup_saves_now(),
            ToolsAction::InspectLogs => self.state.inspect_latest_logs(),
        }
    }
}

impl Render for FitLixoStudioApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.state.active_tab;

        let sidebar = div()
            .w(px(225.0))
            .h_full()
            .bg(theme::bg_surface())
            .border_r_1()
            .border_color(theme::border_subtle())
            .p_4()
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .pb_3()
                            .mb_2()
                            .border_b_1()
                            .border_color(theme::border_subtle())
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                    .text_color(theme::accent_magenta())
                                    .child("FITLIXO STUDIO"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::accent_cyan())
                                    .child(format!("fitlixo v{}", env!("CARGO_PKG_VERSION"))),
                            ),
                    )
                    .child(components::nav_tab(
                        "nav-dash",
                        "Dashboard",
                        active == NavSection::Dashboard,
                        |this, _, _, cx| {
                            this.state.active_tab = NavSection::Dashboard;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(components::nav_tab(
                        "nav-onb",
                        "Onboarding & Paths",
                        active == NavSection::Onboarding,
                        |this, _, _, cx| {
                            this.state.active_tab = NavSection::Onboarding;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(components::nav_tab(
                        "nav-cfg",
                        "F1 Config Studio",
                        active == NavSection::Config,
                        |this, _, _, cx| {
                            this.state.active_tab = NavSection::Config;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(components::nav_tab(
                        "nav-upd",
                        "Updates & PKI",
                        active == NavSection::Updates,
                        |this, _, _, cx| {
                            this.state.active_tab = NavSection::Updates;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(components::nav_tab(
                        "nav-tools",
                        "Tools & CUDA UVA",
                        active == NavSection::Tools,
                        |this, _, _, cx| {
                            this.state.active_tab = NavSection::Tools;
                            cx.notify();
                        },
                        cx,
                    )),
            )
            .child(components::livepix_qr_card(96.0));

        let content_area = div()
            .id("main-scroll")
            .flex_1()
            .p_5()
            .overflow_y_scroll()
            .child(match active {
                NavSection::Dashboard => {
                    views::dashboard::render_dashboard(&self.state, cx, Self::handle_dash)
                        .into_any_element()
                }
                NavSection::Onboarding => {
                    views::onboarding::render_onboarding(&self.state, cx, Self::handle_onboarding)
                        .into_any_element()
                }
                NavSection::Config => {
                    views::config::render_config(&self.state, cx, Self::handle_config)
                        .into_any_element()
                }
                NavSection::Updates => {
                    views::updates::render_updates(&self.state, cx, Self::handle_updates)
                        .into_any_element()
                }
                NavSection::Tools => {
                    views::tools::render_tools(&self.state, cx, Self::handle_tools)
                        .into_any_element()
                }
            });

        let console_drawer = if self.state.console_open {
            div()
                .h(px(140.0))
                .bg(theme::bg_surface())
                .border_t_1()
                .border_color(theme::border_neon())
                .p_3()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::accent_cyan())
                                .child("LIVE CONSOLE"),
                        )
                        .child(
                            div()
                                .id("btn-hide-console")
                                .text_xs()
                                .text_color(theme::text_muted())
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.console_open = false;
                                    cx.notify();
                                }))
                                .child("Hide"),
                        ),
                )
                .child(
                    div()
                        .id("console-lines")
                        .flex_1()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .children(self.state.logs.iter().rev().take(20).rev().map(|line| {
                            div()
                                .text_xs()
                                .text_color(theme::text_muted())
                                .child(line.clone())
                        })),
                )
                .into_any_element()
        } else {
            div()
                .h(px(28.0))
                .bg(theme::bg_surface())
                .border_t_1()
                .border_color(theme::border_subtle())
                .px_3()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .id("btn-show-console")
                        .text_xs()
                        .text_color(theme::accent_cyan())
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.console_open = true;
                            cx.notify();
                        }))
                        .child("Show Live Console"),
                )
                .into_any_element()
        };

        div()
            .size_full()
            .bg(theme::bg_canvas())
            .text_color(theme::text_primary())
            .flex()
            .flex_row()
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(content_area)
                    .child(console_drawer),
            )
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("fitlixo-studio {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "fitlixo-studio {} - Synthwave GPUI Launcher",
            env!("CARGO_PKG_VERSION")
        );
        println!(
            "Usage: fitlixo-studio.exe [--version | --help | --check-update | --overlay | --tab <dashboard|onboarding|config|updates|tools> | --emit-qr-svg <path>]"
        );
        return;
    }
    if args.iter().any(|a| a == "--check-update") {
        match updater_service::check_for_studio_update(env!("CARGO_PKG_VERSION")) {
            Ok(res) => println!(
                "current={} latest={} update_available={}",
                res.current_version, res.latest_version, res.update_available
            ),
            Err(e) => eprintln!("Update check failed: {e}"),
        }
        return;
    }
    if let Some(pos) = args.iter().position(|a| a == "--emit-qr-svg")
        && let Some(out_path) = args.get(pos + 1)
    {
        let svg = livepix_qr_svg();
        if let Some(parent) = std::path::Path::new(out_path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(out_path, svg).expect("Failed to write QR SVG");
        println!("Wrote LivePix QR SVG to {out_path}");
        return;
    }
    if args.iter().any(|a| a == "--overlay") {
        Application::new().run(|cx: &mut App| {
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            overlay::open_overlay_window(cx);
        });
        return;
    }

    let initial_tab = if let Some(pos) = args.iter().position(|a| a == "--tab") {
        match args.get(pos + 1).map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("onboarding") => NavSection::Onboarding,
            Some("config") => NavSection::Config,
            Some("updates") => NavSection::Updates,
            Some("tools") => NavSection::Tools,
            _ => NavSection::Dashboard,
        }
    } else {
        NavSection::Dashboard
    };

    Application::new().run(move |cx: &mut App| {
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1140.0), px(760.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("FitLixo Studio — Xbox Runtime Launcher".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| FitLixoStudioApp::new_with_tab(initial_tab, cx)),
        )
        .expect("Failed to open FitLixo Studio window");
    });
}
