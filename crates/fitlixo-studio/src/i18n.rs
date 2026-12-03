use gpui::{
    AnyView, App, AppContext, Context, IntoElement, ParentElement, Render, Styled, Window, div,
};

use crate::theme;

/// The UI-facing runtime artifact source selector (the wizard Step 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArtifactSourceUi {
    /// Prefer the local bundled artifact if it exists, else the remote.
    #[default]
    Auto,
    /// ALWAYS the local `dist/darner-patched.flx` (the local testing).
    Local,
    /// ALWAYS the GitHub release (the CI/CD pipeline output).
    Remote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiLang {
    #[default]
    En,
    PtBr,
}

impl UiLang {
    pub fn from_code(code: &str) -> Self {
        match code.trim().to_ascii_lowercase().as_str() {
            "pt" | "pt-br" | "pt_br" => Self::PtBr,
            _ => Self::En,
        }
    }

    pub fn as_code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::PtBr => "pt-br",
        }
    }
}

struct TooltipView {
    text: String,
}

impl Render for TooltipView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(gpui::px(380.0))
            .p_2p5()
            .rounded_lg()
            .bg(theme::bg_elevated())
            .border_1()
            .border_color(theme::border_cyan())
            .text_xs()
            .text_color(theme::text_primary())
            .child(self.text.clone())
    }
}

pub fn make_tooltip(
    text: impl Into<String>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_window: &mut Window, cx: &mut App| {
        let msg = text.clone();
        cx.new(|_| TooltipView { text: msg }).into()
    }
}

pub fn nav_label(lang: UiLang, id: &str) -> &'static str {
    match (lang, id) {
        (UiLang::En, "dashboard") => "Dashboard",
        (UiLang::PtBr, "dashboard") => "Painel",
        (UiLang::En, "config") => "Configuration",
        (UiLang::PtBr, "config") => "Configurações",
        (UiLang::En, "updates") => "Updates & SDKs",
        (UiLang::PtBr, "updates") => "Atualizações e SDKs",
        (UiLang::En, "autotune") => "Auto Tune",
        (UiLang::PtBr, "autotune") => "Auto Ajuste",
        (UiLang::En, "tools") => "Tools & Storage",
        (UiLang::PtBr, "tools") => "Ferramentas e Pastas",
        (UiLang::En, "launch") => "LAUNCH",
        (UiLang::PtBr, "launch") => "INICIAR",
        (UiLang::En, "running") => "RUNNING...",
        (UiLang::PtBr, "running") => "EM EXECUÇÃO...",
        (UiLang::En, "in_construction") => "IN CONSTRUCTION",
        (UiLang::PtBr, "in_construction") => "EM CONSTRUÇÃO",
        _ => "",
    }
}

pub fn setting_tooltip(lang: UiLang, key: &str) -> &'static str {
    match (lang, key) {
        (UiLang::En, "DARNER_MENU_CONSOLE") => {
            "Hardware execution target profile: selects Compact (720p base scene, lower VRAM) or High (1440p/4K pipeline)."
        }
        (UiLang::PtBr, "DARNER_MENU_CONSOLE") => {
            "Perfil de execução de hardware: alterna entre o modo Compacto (cena base 720p, menos VRAM) e Alto (pipeline 1440p/4K)."
        }
        (UiLang::En, "DARNER_MENU_RES") => {
            "Final swapchain / window target resolution (`720p`, `1080p`, `1080p→1440p`, `1440p`, `4K`)."
        }
        (UiLang::PtBr, "DARNER_MENU_RES") => {
            "Resolução final de saída (`720p`, `1080p`, `1080p→1440p`, `1440p`, `4K`). Controla a nitidez e custo de pixel."
        }
        (UiLang::En, "DARNER_MENU_S_RES") => {
            "Internal render scene height in Compact mode before upscaling (`720p` sharpest, `540p`/`360p` maximum FPS)."
        }
        (UiLang::PtBr, "DARNER_MENU_S_RES") => {
            "Altura interna da cena no modo Compacto antes do upscaling (`720p` mais nítido, `540p`/`360p` para máximo FPS)."
        }
        (UiLang::En, "DARNER_MENU_FPS") => {
            "Caps frame submission pacing to stabilize frametimes and thermals, or leaves rendering uncapped."
        }
        (UiLang::PtBr, "DARNER_MENU_FPS") => {
            "Limita a taxa máxima de quadros para estabilizar o frametime e temperatura, ou deixa ilimitado."
        }
        (UiLang::En, "DARNER_MENU_DLSS") => {
            "Controls super-resolution render scale factor: DLAA (native) up through Ultra Performance."
        }
        (UiLang::PtBr, "DARNER_MENU_DLSS") => {
            "Controla o fator de escala de super-resolução: desde DLAA (nativo) até Ultra Desempenho."
        }
        (UiLang::En, "DARNER_DLSS_PRESET") => {
            "Selects the neural upscaler transformer/CNN preset weight profile (`K`/`J` transformer presets reduce ghosting)."
        }
        (UiLang::PtBr, "DARNER_DLSS_PRESET") => {
            "Seleciona o modelo/preset neural de upscaling (`K` e `J` reduzem ghosting em movimento)."
        }
        (UiLang::En, "DARNER_HW_RT") => {
            "Enables hardware DXR 1.1 ray tracing passes where supported by your GPU driver."
        }
        (UiLang::PtBr, "DARNER_HW_RT") => {
            "Ativa traçado de raios por hardware DXR 1.1 quando suportado pela GPU."
        }
        (UiLang::En, "DARNER_BVH_BUILDER") => {
            "Builds ray-tracing acceleration structures asynchronously on GPU compute queues."
        }
        (UiLang::PtBr, "DARNER_BVH_BUILDER") => {
            "Constrói estruturas de aceleração de ray tracing assincronamente na fila de computação da GPU."
        }
        (UiLang::En, "DARNER_ADAPTER") => {
            "Selects which graphics adapter index handles D3D12 presentation when multiple GPUs exist."
        }
        (UiLang::PtBr, "DARNER_ADAPTER") => {
            "Escolhe qual placa de vídeo (adaptador D3D12) executa o renderizador em sistemas multi-GPU."
        }
        (UiLang::En, "DARNER_CARD_STEPS") => {
            "GPU command step granularity: `2` splits barriers for balanced pipelining (default); `1` uses finer draw-step granularity for stability; `0` coalesces into coarse batches for max throughput."
        }
        (UiLang::PtBr, "DARNER_CARD_STEPS") => {
            "Granularidade de passos na GPU: `2` divide barreiras com equilíbrio (padrão); `1` usa passos finos por chamada para maior estabilidade; `0` agrupa em lotes largos para menor overhead."
        }
        (UiLang::En, "DARNER_RELAY") => {
            "Compute synchronization relay mode: `2` full host-device barrier sync (default); `1` relaxed transition fencing; `0` minimal relay synchronization."
        }
        (UiLang::PtBr, "DARNER_RELAY") => {
            "Modo de sincronização de filas de computação: `2` sincronização completa (padrão); `1` relaxada; `0` mínima."
        }
        (UiLang::En, "DARNER_INDIRECT_BATCH") => {
            "ExecuteIndirect grouping window: `2` aggressive multi-draw batching; `1` conservative batching; `0` unbatched direct dispatch."
        }
        (UiLang::PtBr, "DARNER_INDIRECT_BATCH") => {
            "Agrupamento ExecuteIndirect: `2` agrupa múltiplos dispatches (mais rápido); `1` conservador; `0` envio direto sem lote."
        }
        (UiLang::En, "DARNER_EARLY_DEPTH") => {
            "Enables early-Z depth pre-pass culling to avoid wasting fragment work on occluded pixels."
        }
        (UiLang::PtBr, "DARNER_EARLY_DEPTH") => {
            "Ativa descarte antecipado por profundidade (Early-Z) evitando sombrear pixels ocultos."
        }
        (UiLang::En, "DARNER_PLACED_FILLS") => {
            "Tracks placed resource memory clears strictly for host validation; turning off avoids redundant fills."
        }
        (UiLang::PtBr, "DARNER_PLACED_FILLS") => {
            "Monitora inicializações de recursos em heaps dedicados; manter desativado reduz custo extra de limpeza."
        }
        (UiLang::En, "DARNER_NARROW_BARRIERS") => {
            "Reduces state transition barrier scopes per subresource when safe on the host driver."
        }
        (UiLang::PtBr, "DARNER_NARROW_BARRIERS") => {
            "Estreita o escopo de barreiras de transição por sub-recurso quando seguro no driver."
        }
        (UiLang::En, "DARNER_CARD_BUFFERS_MIN_KB") => {
            "Minimum GPU buffer size threshold (in KB) eligible for host-side pooling and resident promotion."
        }
        (UiLang::PtBr, "DARNER_CARD_BUFFERS_MIN_KB") => {
            "Tamanho mínimo (em KB) de buffers promovidos para alocação residente na VRAM da GPU."
        }
        (UiLang::En, "DARNER_PORT_CONSTANTS") => {
            "Forwards root constants via streamlined fast-path buffers rather than inline descriptor updates."
        }
        (UiLang::PtBr, "DARNER_PORT_CONSTANTS") => {
            "Encaminha root constants por buffers otimizados em vez de atualizações inline repetitivas."
        }
        (UiLang::En, "DARNER_THIN") => {
            "Uses thin command-list wrapping to reduce CPU recording overhead per draw call."
        }
        (UiLang::PtBr, "DARNER_THIN") => {
            "Usa wrapper enxuto de command-list para diminuir o overhead de CPU por chamada de desenho."
        }
        (UiLang::En, "DARNER_JOIN_PARTS") => {
            "Coalesces adjacent copy/upload operations (threshold 8 vs 1) to cut PCIe submission roundtrips."
        }
        (UiLang::PtBr, "DARNER_JOIN_PARTS") => {
            "Une cópias adjacentes de upload (limite 8 vs 1) reduzindo envios ao barramento PCIe."
        }
        (UiLang::En, "DARNER_ASYNC_SUBMIT") => {
            "Moves queue submission onto a dedicated worker thread to decouple game thread stalls."
        }
        (UiLang::PtBr, "DARNER_ASYNC_SUBMIT") => {
            "Move o envio de filas para thread dedicada evitando travamentos na thread principal do jogo."
        }
        (UiLang::En, "DARNER_VRAM_BUDGET_MB") => {
            "Manual override for available VRAM allocation headroom before streaming textures get throttled."
        }
        (UiLang::PtBr, "DARNER_VRAM_BUDGET_MB") => {
            "Teto manual de memória de vídeo antes do gerenciador reduzir a qualidade/carregamento de texturas."
        }
        _ => "",
    }
}

pub fn option_tooltip(lang: UiLang, key: &str, value: &str) -> Option<&'static str> {
    match (lang, key, value) {
        (UiLang::En, "DARNER_CARD_STEPS", "2") => Some(
            "Step Granularity 2 (Default): splits GPU barrier phases cleanly for balanced frame pacing.",
        ),
        (UiLang::PtBr, "DARNER_CARD_STEPS", "2") => Some(
            "Granularidade 2 (Padrão): divide as fases de barreira na GPU equilibrando frametime e compatibilidade.",
        ),
        (UiLang::En, "DARNER_CARD_STEPS", "1") => Some(
            "Step Granularity 1 (Fine): dispatches tighter per-step sync boundaries for diagnosing artifacts.",
        ),
        (UiLang::PtBr, "DARNER_CARD_STEPS", "1") => Some(
            "Granularidade 1 (Fina): sincroniza em passos mais curtos; útil para depurar artefatos ou micro-stutters.",
        ),
        (UiLang::En, "DARNER_CARD_STEPS", "0") => Some(
            "Step Granularity 0 (Coarse): minimizes barrier overhead by batching contiguous GPU work.",
        ),
        (UiLang::PtBr, "DARNER_CARD_STEPS", "0") => Some(
            "Granularidade 0 (Larga): reduz sobrecarga de CPU agrupando chamadas contínuas em lotes maiores.",
        ),
        (UiLang::En, "DARNER_RELAY", "2") => Some(
            "Relay 2 (Full Sync): enforces strict barrier handoffs between compute and graphics queues.",
        ),
        (UiLang::PtBr, "DARNER_RELAY", "2") => {
            Some("Relay 2 (Completo): garante handoff estrito entre filas compute e graphics.")
        }
        (UiLang::En, "DARNER_RELAY", "1") => {
            Some("Relay 1 (Balanced): overlaps non-conflicting transitions across async queues.")
        }
        (UiLang::PtBr, "DARNER_RELAY", "1") => {
            Some("Relay 1 (Equilibrado): permite sobreposição segura entre filas assíncronas.")
        }
        (UiLang::En, "DARNER_RELAY", "0") => Some(
            "Relay 0 (Minimal): strips redundant relay fences for minimum submission overhead.",
        ),
        (UiLang::PtBr, "DARNER_RELAY", "0") => Some(
            "Relay 0 (Mínimo): remove cercas redundantes reduzindo ao máximo a latência de envio.",
        ),
        (UiLang::En, "DARNER_INDIRECT_BATCH", "2") => Some(
            "Batch 2 (Aggressive): merges repeated ExecuteIndirect calls for lower CPU bottleneck.",
        ),
        (UiLang::PtBr, "DARNER_INDIRECT_BATCH", "2") => {
            Some("Lote 2 (Agressivo): agrupa múltiplos ExecuteIndirect reduzindo gargalo de CPU.")
        }
        (UiLang::En, "DARNER_INDIRECT_BATCH", "1") => {
            Some("Batch 1 (Conservative): partial grouping preserving tight draw isolation.")
        }
        (UiLang::PtBr, "DARNER_INDIRECT_BATCH", "1") => {
            Some("Lote 1 (Conservador): agrupamento parcial mantendo isolamento entre chamadas.")
        }
        (UiLang::En, "DARNER_INDIRECT_BATCH", "0") => {
            Some("Batch 0 (Off): executes each indirect argument buffer standalone.")
        }
        (UiLang::PtBr, "DARNER_INDIRECT_BATCH", "0") => {
            Some("Lote 0 (Desligado): envia cada ExecuteIndirect individualmente sem agrupar.")
        }
        (UiLang::En, "DARNER_MENU_RES", "720") => Some(
            "720p: lowest GPU fillrate demand, activates Compact 1280x720 profile automatically.",
        ),
        (UiLang::PtBr, "DARNER_MENU_RES", "720") => {
            Some("720p: menor custo de GPU, ativa automaticamente o perfil Compacto 1280x720.")
        }
        (UiLang::En, "DARNER_MENU_RES", "1080") => {
            Some("1080p: renders 1920x1080 scene with crisp 1080p targeting.")
        }
        (UiLang::PtBr, "DARNER_MENU_RES", "1080") => {
            Some("1080p: renderiza cena em 1920x1080 com saída Full HD otimizada.")
        }
        _ => None,
    }
}
