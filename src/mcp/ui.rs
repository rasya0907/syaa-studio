//! The MCP button in the top bar (left of Collaborate) and its Studio-style
//! settings dialog (matching Experience Settings' sidebar + form + footer layout).
//!
//! - **General**: master pill toggle, transport / Web session URL, Bearer token
//!   controls, and paired OAuth 2.1 clients with per-client revocation.
//! - **Permissions**: allowed tool-group pill toggles (live Team Create writes
//!   off by default) and confirmation policy.
//! - **Connect**: copyable Streamable HTTP JSON, endpoint URL,
//!   Authorization header, and (on desktop) stdio / CLI configs.
//! - **Activity**: live call log with status pills, expandable arguments &
//!   results, and inline Allow / Deny actions.

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use rustudio_engine::theme;

use super::clip_text;
#[cfg(not(target_arch = "wasm32"))]
use super::settings::DEFAULT_PORT;
use super::settings::{Confirm, Group, Preset};
use crate::app::Editor;

const SIDEBAR_WIDTH: f32 = 192.0;
const ENTRY_HEIGHT: f32 = 38.0;
const FOOTER_HEIGHT: f32 = 52.0;
const LABEL_COL_WIDTH: f32 = 166.0;
const STUDIO_BLUE: Color32 = Color32::from_rgb(0, 162, 255);
const STUDIO_BLUE_HOVER: Color32 = Color32::from_rgb(38, 178, 255);
const STUDIO_GREEN: Color32 = Color32::from_rgb(52, 199, 89);
// Syaa Hub premium panel language (v8 radii 10 small / 14 card / 20 dialog),
// v11: colours follow the ACTIVE theme tokens instead of a fixed dark navy
// palette, so the MCP panel is in sync under Claymorphism Light as well as
// Syaa Hub dark. Premium comes from the card/border/accent structure, and
// text always uses the theme's own text tokens (readable by construction).
fn brand_bg() -> Color32 { theme::bg() }
fn brand_card() -> Color32 { theme::panel() }
fn brand_card_alt() -> Color32 { theme::panel_alt() }
fn brand_royal() -> Color32 { theme::accent() }
fn brand_royal_light() -> Color32 { theme::accent().lerp_to_gamma(Color32::WHITE, 0.25) }
fn brand_cream() -> Color32 { theme::text() }
fn brand_dim() -> Color32 { theme::text_dim() }
fn brand_border() -> Color32 { theme::divider() }
fn brand_hover() -> Color32 { theme::hover_bg() }
/// Text/icon colour on a selected accent surface.
fn on_accent() -> Color32 { theme::text_on(theme::accent()) }

/// Bahasa Indonesia by default; English only when the person picked it.
fn id_lang() -> bool {
    rustudio_core::i18n::language_id() != "en"
}

/// Ellipsizes to a MEASURED width (v16.3): fixed-width rows (tabs,
/// chips, cards) painted long labels past their container edge.
fn ellipsize(ui: &egui::Ui, text: &str, font: FontId, max_w: f32) -> String {
    if max_w <= 8.0 {
        return String::new();
    }
    let painter = ui.painter();
    if painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE).size().x <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    let mut best = "…".to_string();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let cand: String = chars[..mid].iter().collect::<String>().trim_end().to_string() + "…";
        if painter.layout_no_wrap(cand.clone(), font.clone(), Color32::WHITE).size().x <= max_w {
            best = cand;
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    best
}

/// Inserts zero-width break opportunities into long unbroken runs
/// (URL / token / path / JSON) so wrapped labels can actually break
/// inside their box instead of overflowing it (v16.3). Display only:
/// copy actions always use the original string.
fn breakable(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8);
    let mut run = 0usize;
    for c in text.chars() {
        out.push(c);
        if c.is_whitespace() {
            run = 0;
        } else {
            run += 1;
            if run % 10 == 0 {
                out.push('\u{200b}');
            }
        }
    }
    out
}

// v10.2 anti-flicker: NO entrance/tab fade at all. The old timestamp fade
// reset every ~1 s (blink + ghost); v10 made it return 1.0, v10.2 deletes
// the mechanism so the panel is opaque from the first frame, always.

/// Temp-data key (`Vec<egui::Rect>`) storing non-scrollable MCP dialog chrome
/// rects (top tab bar / sidebar + bottom footer containing `Copy URL` / `Done`)
/// so mobile `TouchScroll` passes taps directly to buttons without buffering.
pub const MCP_NO_SCROLL_RECTS_KEY: &str = "mcp_no_scroll_rects";

#[inline]
fn mcp_touch_sized(narrow: bool) -> bool {
    narrow
        || rustudio_core::rustudio_settings::touch_device()
        || rustudio_core::rustudio_settings::mobile_ui()
}

/// Sidebar pages matching Experience Settings' category list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum Tab {
    Settings,
    Permissions,
    #[default]
    Connect,
    Activity,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Settings, Tab::Permissions, Tab::Connect, Tab::Activity];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Settings => rustudio_core::i18n::tr("mcp_general"),
            Tab::Permissions => rustudio_core::i18n::tr("mcp_permissions"),
            Tab::Connect => rustudio_core::i18n::tr("mcp_connect"),
            Tab::Activity => rustudio_core::i18n::tr("mcp_activity"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Tab::Settings => "settings",
            Tab::Permissions => "shield",
            Tab::Connect => "plug",
            Tab::Activity => "terminal",
        }
    }
}

fn copy_text(ctx: &egui::Context, text: String) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::{JsCast, JsValue};
        let copied = web_sys::window()
            .and_then(|w| js_sys::Reflect::get(&w, &JsValue::from_str("__rswCopyText")).ok())
            .and_then(|v| v.dyn_into::<js_sys::Function>().ok())
            .and_then(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&text)).ok())
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if copied {
            return;
        }
    }
    #[cfg(any(target_os = "ios", target_os = "android"))]
    crate::android_bridge::clipboard_set(&text);
    ctx.copy_text(text);
}

fn mark_copied(ctx: &egui::Context, key: &str) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(("mcp_copied_at", key)), now));
    ctx.request_repaint_after(std::time::Duration::from_millis(1600));
}

fn is_recently_copied(ctx: &egui::Context, key: &str) -> bool {
    let now = ctx.input(|i| i.time);
    ctx.data(|d| d.get_temp::<f64>(egui::Id::new(("mcp_copied_at", key))))
        .is_some_and(|t| now >= t && (now - t) < 1.5)
}

/// Where this rustudio binary is (for the desktop stdio command).
fn exe() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "rustudio".into())
    }
    #[cfg(target_arch = "wasm32")]
    {
        "rustudio".into()
    }
}

/// Strong generated Kode MCP for the panel's Acak/Random button:
/// XXXX-XXXX-XXXX-XXXX hex groups (64 bits), easy to copy, hard to guess.
fn random_mcp_code() -> String {
    let raw = super::settings::new_token();
    let raw = raw[..16].to_uppercase();
    raw.as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("-")
}

fn shell_quote(s: &str) -> String {
    if s.chars().all(|c| c.is_ascii_alphanumeric() || "/._-:".contains(c)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

pub struct Snippets {
    pub claude_http: String,
    pub claude_stdio: String,
    pub json_http: String,
    pub json_stdio: String,
    pub vscode_json: String,
    pub gemini_json: String,
}

/// The connect commands / configs for a URL + token (+ Kode MCP for the
/// stable per-account endpoint, v14.1: AI connects with all three).
pub fn snippets(url: &str, token: Option<&str>, code: Option<&str>) -> Snippets {
    let exe = exe();
    let mut header = token.map(|t| format!(" --header \"Authorization: Bearer {t}\"")).unwrap_or_default();
    if let Some(c) = code {
        header.push_str(&format!(" --header \"X-MCP-Code: {c}\""));
    }
    let headers = token.map(|t| {
        let mut h = serde_json::json!({ "Authorization": format!("Bearer {t}") });
        if let Some(c) = code {
            h["X-MCP-Code"] = serde_json::json!(c);
        }
        h
    });
    let mut http = serde_json::json!({ "type": "http", "url": url });
    if let Some(h) = headers {
        http["headers"] = h;
    }
    Snippets {
        claude_http: format!("claude mcp add --scope user --transport http syaa-studio {url}{header}"),
        claude_stdio: format!("claude mcp add --scope user syaa-studio -- {} mcp", shell_quote(&exe)),
        json_http: serde_json::to_string_pretty(&serde_json::json!({ "mcpServers": { "syaa-studio": http.clone() } })).unwrap_or_default(),
        json_stdio: serde_json::to_string_pretty(&serde_json::json!({ "mcpServers": { "syaa-studio": { "command": exe, "args": ["mcp"] } } })).unwrap_or_default(),
        // VS Code uses a top-level "servers" key instead of "mcpServers".
        vscode_json: serde_json::to_string_pretty(&serde_json::json!({ "servers": { "syaa-studio": http.clone() } })).unwrap_or_default(),
        // Gemini CLI uses httpUrl instead of url.
        gemini_json: {
            let mut g = serde_json::json!({ "httpUrl": url });
            if let Some(t) = token {
                let mut h = serde_json::json!({ "Authorization": format!("Bearer {t}") });
                if let Some(c) = code {
                    h["X-MCP-Code"] = serde_json::json!(c);
                }
                g["headers"] = h;
            }
            serde_json::to_string_pretty(&serde_json::json!({ "mcpServers": { "syaa-studio": g } })).unwrap_or_default()
        },
    }
}

#[cfg(target_arch = "wasm32")]
use super::web_transport::WebState as RelayState;
#[cfg(not(target_arch = "wasm32"))]
use super::native_relay::WebState as RelayState;

#[cfg_attr(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")), allow(dead_code))]
fn relay_state_badge(
    state: &RelayState,
    local_port: Option<u16>,
    client_names: &[String],
) -> (Color32, &'static str, String) {
    let local_suffix = local_port.map(|p| format!(" · 127.0.0.1:{p}")).unwrap_or_default();
    match state {
        RelayState::Connecting => (
            theme::warn(),
            "Connecting",
            format!("Connecting to relay…{local_suffix}"),
        ),
        RelayState::Reconnecting { attempt, reason } => (
            theme::warn(),
            "Reconnecting",
            format!("Relay reconnecting (#{attempt}): {reason}{local_suffix}"),
        ),
        RelayState::Error(e) => (theme::error(), "Relay Error", format!("Relay error: {e}")),
        RelayState::Connected => {
            if client_names.is_empty() {
                (STUDIO_GREEN, "Connected", format!("Connected to relay{local_suffix} · no clients yet"))
            } else {
                (STUDIO_BLUE, "Active", format!("{} client(s): {}", client_names.len(), client_names.join(", ")))
            }
        }
    }
}

#[cfg_attr(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")), allow(dead_code))]
fn relay_unready_warning(enabled: bool, state: Option<&RelayState>) -> Option<String> {
    if !enabled {
        return Some(if id_lang() {
            "Server MCP mati — nyalakan dulu di atas sebelum menyambungkan AI, kalau tidak AI akan melaporkan \"Session not found\".".into()
        } else {
            "MCP Server is off — turn it on above before connecting an MCP client, or it will report \"Session not found\".".into()
        });
    }
    match state {
        Some(RelayState::Connected) => None,
        Some(RelayState::Connecting) | None => Some(
            "Connecting to the MCP relay… Wait until the status shows Connected before authorizing a client."
                .into(),
        ),
        Some(RelayState::Reconnecting { attempt, reason }) => Some(format!(
            "Relay disconnected (retry #{attempt}: {reason}). Remote clients will report \"Session not found\" until it reconnects."
        )),
        Some(RelayState::Error(e)) => Some(format!(
            "Relay error: {e}. Remote clients cannot connect until the relay is connected."
        )),
    }
}

impl Editor {
    /// Short badge label + color for the sidebar pill, plus one-line status for tooltip/footer.
    fn mcp_status_badge(&self) -> (Color32, &'static str, String) {
        if let Some(e) = &self.mcp.error {
            return (theme::error(), "Error", format!("Couldn't start: {e}"));
        }
        #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
        {
            if !self.mcp.auth_requests.is_empty() {
                let n = self.mcp.auth_requests.len();
                return (theme::warn(), "Approval Needed", format!("{n} OAuth client(s) waiting for approval"));
            }
            if !self.mcp.confirm.is_empty() {
                let n = self.mcp.confirm.len();
                return (theme::warn(), "Waiting for OK", format!("{n} call(s) waiting for your OK"));
            }
            let local_port = self.mcp.port();
            let Some(web) = &self.mcp.web else {
                if let Some(p) = local_port {
                    return (STUDIO_GREEN, "Listening", format!("Listening on 127.0.0.1:{p}"));
                }
                return (brand_dim(), if id_lang() { "Mati" } else { "Off" }, if id_lang() { "Server MCP mati".into() } else { "Server is turned off".into() });
            };
            let state = web.state();
            let client_names: Vec<String> = self.mcp.clients().into_iter().map(|c| c.name).collect();
            relay_state_badge(&state, local_port, &client_names)
        }
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        {
            let Some(port) = self.mcp.port() else {
                return (brand_dim(), if id_lang() { "Mati" } else { "Off" }, if id_lang() { "Server MCP mati".into() } else { "Server is turned off".into() });
            };
            if !self.mcp.confirm.is_empty() {
                let n = self.mcp.confirm.len();
                return (theme::warn(), "Waiting for OK", format!("{n} call(s) waiting for your OK"));
            }
            let clients = self.mcp.clients();
            if clients.is_empty() {
                (STUDIO_GREEN, "Listening", format!("Listening on 127.0.0.1:{port} · no clients yet"))
            } else {
                let names: Vec<String> = clients.iter().map(|c| c.name.clone()).collect();
                (STUDIO_BLUE, "Active", format!("127.0.0.1:{port} · {} client(s): {}", clients.len(), names.join(", ")))
            }
        }
    }

    /// One line of state for the button's tooltip and external callers.
    pub fn mcp_status_text(&self) -> (Color32, String) {
        let (col, _, text) = self.mcp_status_badge();
        (col, text)
    }

    fn mcp_current_url(&self) -> String {
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        {
            let port = self.mcp.port().unwrap_or(self.mcp.settings.port);
            format!("http://127.0.0.1:{port}/mcp")
        }
        #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
        {
            self.mcp
                .url()
                .unwrap_or_else(|| super::web_transport::fallback_mcp_url(&self.mcp.settings.session_id))
        }
    }

    /// Measured width of [`Self::mcp_top_button`].
    pub fn mcp_top_button_width(&self, ui: &egui::Ui, compact: bool) -> f32 {
        let clients = self.mcp.clients().len();
        if compact {
            if clients > 0 {
                let g = ui.painter().layout_no_wrap(
                    clients.to_string(),
                    egui::FontId::proportional(11.0),
                    theme::text(),
                );
                return 26.0 + g.size().x + 4.0;
            }
            return 24.0;
        }
        let label = if clients > 0 { format!("MCP {clients}") } else { "MCP".into() };
        let galley = ui
            .painter()
            .layout_no_wrap(label, egui::FontId::proportional(13.0), theme::text());
        galley.size().x + 26.0
    }

    /// The top bar's MCP button (drawn right to left, so it lands left of Collaborate).
    pub fn mcp_top_button(&mut self, ui: &mut egui::Ui, compact: bool) {
        let (col, text) = self.mcp_status_text();
        let clients = self.mcp.clients().len();
        if compact {
            let count_galley = (clients > 0).then(|| {
                ui.painter().layout_no_wrap(
                    clients.to_string(),
                    egui::FontId::proportional(11.0),
                    theme::text(),
                )
            });
            let w = count_galley.as_ref().map_or(24.0, |g| 26.0 + g.size().x + 4.0);
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
            let bg = if self.mcp.panel_open {
                theme::active_tab()
            } else if resp.hovered() {
                theme::hover_bg()
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(r, 8.0, bg);
            ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0, theme::divider()), egui::StrokeKind::Inside);
            let icon_cx = if count_galley.is_some() { r.min.x + 12.0 } else { r.center().x };
            let icon_r = egui::Rect::from_center_size(Pos2::new(icon_cx, r.center().y), Vec2::splat(14.0));
            rustudio_engine::ti::paint(ui.painter(), icon_r, "plug-connected", theme::text());
            ui.painter().circle_filled(Pos2::new(icon_r.max.x + 1.0, r.min.y + 5.0), 3.0, col);
            if let Some(g) = count_galley {
                ui.painter().galley(
                    Pos2::new(r.min.x + 23.0, r.center().y - g.size().y / 2.0),
                    g,
                    theme::text(),
                );
            }
            self.ui_rects.insert("mcp.button", r);
            if resp.on_hover_text(format!("MCP Server: {text}")).clicked() {
                self.mcp.panel_open = !self.mcp.panel_open;
            }
            return;
        }
        let label = if clients > 0 { format!("MCP {clients}") } else { "MCP".into() };
        let font = egui::FontId::proportional(13.0);
        let galley = ui.painter().layout_no_wrap(label, font, theme::text());
        let size = Vec2::new(galley.size().x + 26.0, 24.0);
        let (r, resp) = ui.allocate_exact_size(size, Sense::click());
        let bg = if self.mcp.panel_open {
            theme::active_tab()
        } else if resp.hovered() {
            theme::hover_bg()
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(r, 8.0, bg);
        ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0, theme::divider()), egui::StrokeKind::Inside);
        let dot = Pos2::new(r.min.x + 10.0, r.center().y);
        ui.painter().circle_filled(dot, 4.0, col);
        ui.painter().galley(Pos2::new(r.min.x + 18.0, r.center().y - galley.size().y / 2.0), galley, theme::text());
        self.ui_rects.insert("mcp.button", r);
        if resp.on_hover_text(format!("MCP Server: {text}")).clicked() {
            self.mcp.panel_open = !self.mcp.panel_open;
        }
    }

    /// Ensures the MCP server/session settings are initialized before UI reads
    /// `session_id`, URL, or status (avoids an empty session URL on frame 1).
    pub fn mcp_ensure_init(&mut self) {
        self.mcp.init(crate::layout_store::enabled(&self.harness));
    }

    /// The Experience-Settings-style MCP dialog plus confirmation modals.
    pub fn mcp_windows(&mut self, ctx: &egui::Context) {
        self.mcp_ensure_init();
        if self.mcp.panel_open {
            let screen = ctx.content_rect();
            let [ins_l, ins_t, ins_r, ins_b] = crate::android_bridge::safe_insets_for(ctx);
            let safe = Rect::from_min_max(
                Pos2::new(screen.min.x + ins_l, screen.min.y + ins_t),
                Pos2::new(
                    (screen.max.x - ins_r).max(screen.min.x + ins_l + 260.0),
                    (screen.max.y - ins_b).max(screen.min.y + ins_t + 240.0),
                ),
            );
            let narrow = safe.width() < 640.0 || safe.height() < 500.0 || rustudio_core::rustudio_settings::mobile_ui();
            // v11.3: never hug the screen edges or cover the top menu bar —
            // reserve a menu-bar strip plus a real margin on every side.
            let safe = Rect::from_min_max(
                Pos2::new(safe.min.x + 14.0, safe.min.y + 52.0),
                Pos2::new((safe.max.x - 14.0).max(safe.min.x + 274.0), (safe.max.y - 14.0).max(safe.min.y + 254.0)),
            );
            let pad = Vec2::splat(8.0);
            let max_size = (safe.size() - pad).max(Vec2::new(260.0, 220.0));
            let def_size = if narrow {
                max_size
            } else {
                Vec2::new(820.0, 580.0).min(max_size)
            };
            let def_pos = safe.center() - def_size * 0.5;

            let mut open = true;
            let mut want_close = false;
            let mut no_scroll_rects: Vec<Rect> = Vec::new();
            let mut body_top_y: Option<f32> = None;
            let mut win = egui::Window::new("Syaa Studio MCP")
                .id(egui::Id::new("mcp_panel"))
                .order(egui::Order::Foreground)
                .open(&mut open)
                .constrain_to(safe)
                .max_size(max_size)
                .resizable(!narrow)
                .movable(!narrow)
                .collapsible(false)
                .title_bar(false)
                .frame(
                    egui::Frame::window(&ctx.global_style())
                        .fill(brand_bg())
                        .corner_radius(CornerRadius::same(20))
                        .inner_margin(egui::Margin::ZERO)
                        .stroke(Stroke::new(1.0, brand_border())),
                );
            win = if narrow {
                win.fixed_pos(def_pos).fixed_size(def_size)
            } else {
                win.default_pos(def_pos)
                    .default_size(def_size)
                    .min_size(Vec2::new(640.0, 420.0).min(max_size))
            };

            win.show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                let min_w = if narrow { full.width().max(240.0) } else { full.width().max(640.0) };
                let min_h = if narrow { full.height().max(180.0) } else { full.height().max(390.0) };
                let full = Rect::from_min_size(full.min, Vec2::new(min_w, min_h));
                body_top_y = Some(full.min.y);
                ui.allocate_rect(full, Sense::hover());

                let touch_sized = mcp_touch_sized(narrow);
                let footer_h = if touch_sized { FOOTER_HEIGHT } else { FOOTER_HEIGHT };
                let body_h = (full.height() - footer_h - 1.0).max(120.0);
                let hsep_rect = Rect::from_min_size(Pos2::new(full.min.x, full.min.y + body_h), Vec2::new(full.width(), 1.0));
                let footer_rect = Rect::from_min_max(Pos2::new(full.min.x, hsep_rect.max.y), full.max);
                no_scroll_rects.push(footer_rect);

                let p = ui.painter();
                p.rect_filled(footer_rect, CornerRadius { nw: 0, ne: 0, sw: 20, se: 20 }, brand_card());
                p.rect_filled(hsep_rect, 0.0, brand_border());

                if narrow {
                    // Compact top tab strip for narrow / mobile screens (portrait & landscape)
                    let tab_bar_h = 48.0;
                    let tab_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), tab_bar_h));
                    no_scroll_rects.push(tab_rect);
                    let tab_sep = Rect::from_min_size(Pos2::new(full.min.x, tab_rect.max.y), Vec2::new(full.width(), 1.0));
                    let content_outer = Rect::from_min_max(Pos2::new(full.min.x, tab_sep.max.y), Pos2::new(full.max.x, hsep_rect.min.y));

                    let p = ui.painter();
                    p.rect_filled(tab_rect, CornerRadius { nw: 20, ne: 20, sw: 0, se: 0 }, brand_card());
                    p.rect_filled(tab_sep, 0.0, brand_border());
                    p.rect_filled(content_outer, 0.0, brand_bg());

                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(tab_rect)
                            .layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(false)),
                        |ui| {
                            ui.set_clip_rect(tab_rect);
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            self.mcp_draw_top_tabs(ui, tab_rect.width());
                        },
                    );

                    let content_inner = Rect::from_min_max(
                        Pos2::new(content_outer.min.x + 16.0, content_outer.min.y + 12.0),
                        Pos2::new(content_outer.max.x - 16.0, content_outer.max.y - 12.0),
                    );
                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(content_inner)
                            .layout(egui::Layout::top_down(egui::Align::LEFT)),
                        |ui| {
                            ui.set_clip_rect(content_inner.intersect(content_outer));
                            egui::ScrollArea::vertical()
                                .id_salt(("mcp_scroll", self.mcp.tab))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width((content_inner.width() - 10.0).max(200.0));
                                    self.mcp_draw_page(ui, true);
                                });
                        },
                    );
                } else {
                    // Full Experience Settings split: left sidebar + right scrollable content
                    let sidebar_rect = Rect::from_min_size(full.min, Vec2::new(SIDEBAR_WIDTH, body_h));
                    no_scroll_rects.push(sidebar_rect);
                    let vsep_rect = Rect::from_min_size(Pos2::new(sidebar_rect.max.x, full.min.y), Vec2::new(1.0, body_h));
                    let content_outer = Rect::from_min_max(Pos2::new(vsep_rect.max.x, full.min.y), Pos2::new(full.max.x, full.min.y + body_h));

                    let p = ui.painter();
                    p.rect_filled(sidebar_rect, CornerRadius { nw: 20, ne: 0, sw: 0, se: 0 }, brand_card());
                    p.rect_filled(content_outer, CornerRadius { nw: 0, ne: 20, sw: 0, se: 0 }, brand_bg());
                    p.rect_filled(vsep_rect, 0.0, brand_border());

                    let sidebar_inner = Rect::from_min_max(
                        Pos2::new(sidebar_rect.min.x, sidebar_rect.min.y + 8.0),
                        Pos2::new(sidebar_rect.max.x, sidebar_rect.max.y - 8.0),
                    );
                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(sidebar_inner)
                            .layout(egui::Layout::top_down(egui::Align::LEFT)),
                        |ui| {
                            ui.set_clip_rect(sidebar_rect);
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            self.mcp_draw_sidebar(ui);
                        },
                    );

                    let content_inner = Rect::from_min_max(
                        Pos2::new(content_outer.min.x + 26.0, content_outer.min.y + 18.0),
                        Pos2::new(content_outer.max.x - 18.0, content_outer.max.y - 14.0),
                    );
                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(content_inner)
                            .layout(egui::Layout::top_down(egui::Align::LEFT)),
                        |ui| {
                            ui.set_clip_rect(content_inner.intersect(content_outer));
                            egui::ScrollArea::vertical()
                                .id_salt(("mcp_scroll", self.mcp.tab))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width((content_inner.width() - 16.0).max(240.0));
                                    self.mcp_draw_page(ui, false);
                                });
                        },
                    );
                }

                // Sticky footer
                let footer_inner = footer_rect.shrink2(Vec2::new(if narrow { 10.0 } else { 18.0 }, 6.0));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(footer_inner)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        ui.set_clip_rect(footer_rect);
                        self.mcp_draw_footer(ui, narrow, &mut want_close);
                    },
                );
            });

            self.mcp.panel_open = open && !want_close;
            if let Some(r) = ctx.memory(|m| m.area_rect(egui::Id::new("mcp_panel"))) {
                self.ui_rects.insert("mcp.panel", r);
                if let Some(top_y) = body_top_y {
                    if top_y > r.min.y {
                        no_scroll_rects.push(Rect::from_min_max(r.min, Pos2::new(r.max.x, top_y)));
                    }
                }
            }
            if self.mcp.panel_open {
                ctx.data_mut(|d| {
                    d.insert_temp(egui::Id::new(MCP_NO_SCROLL_RECTS_KEY), no_scroll_rects);
                });
            } else {
                ctx.data_mut(|d| {
                    d.remove::<Vec<Rect>>(egui::Id::new(MCP_NO_SCROLL_RECTS_KEY));
                });
            }
        } else {
            ctx.data_mut(|d| {
                d.remove::<Vec<Rect>>(egui::Id::new(MCP_NO_SCROLL_RECTS_KEY));
                d.remove::<f64>(egui::Id::new("mcp_panel_opened_at"));
            });
        }

        // Draw approval modals after mcp_panel so they always sit on top of it
        // and above mobile chrome.
        #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
        self.mcp_auth_ui(ctx);
        self.mcp_confirm_ui(ctx);
    }

    fn mcp_draw_sidebar(&mut self, ui: &mut egui::Ui) {
        let (col, badge, _) = self.mcp_status_badge();
        ui.add_space(4.0);
        egui::Frame::NONE
            .inner_margin(egui::Margin { left: 14, right: 12, top: 4, bottom: 10 })
            .show(ui, |ui| {
                #[cfg(target_arch = "wasm32")]
                let title = "Syaa Studio Web";
                #[cfg(not(target_arch = "wasm32"))]
                let title = "Syaa Studio MCP";
                ui.horizontal(|ui| {
                    crate::icons::logo(ui, 30.0);
                    ui.add(egui::Label::new(RichText::new(title).strong().size(13.5).color(brand_cream())).truncate());
                });
                ui.add_space(4.0);
                let pill_bg = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 32);
                egui::Frame::NONE
                    .fill(pill_bg)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let (dr, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                            ui.painter().circle_filled(dr.center(), 3.2, col);
                            ui.label(RichText::new(badge).size(10.5).color(col));
                        });
                    });
            });

        let (div_r, _) = ui.allocate_exact_size(Vec2::new(SIDEBAR_WIDTH, 1.0), Sense::hover());
        ui.painter().rect_filled(div_r, 0.0, brand_border());
        ui.add_space(6.0);

        for tab in Tab::ALL {
            let selected = self.mcp.tab == tab;
            let (r, resp) = ui.allocate_exact_size(Vec2::new(SIDEBAR_WIDTH, ENTRY_HEIGHT), Sense::click());
            let p = ui.painter();

            if selected {
                crate::mobile_ui::paint_brand_surface(
                    p,
                    r.shrink2(egui::vec2(6.0, 2.0)),
                    12,
                    resp.is_pointer_button_down_on(),
                );
            } else if resp.hovered() {
                p.rect_filled(r.shrink2(egui::vec2(6.0, 2.0)), 12.0, brand_hover());
            }

            let icon_col = if selected {
                on_accent()
            } else if resp.hovered() {
                brand_cream()
            } else {
                brand_dim()
            };
            let icon_r = Rect::from_center_size(Pos2::new(r.min.x + 22.0, r.center().y), Vec2::splat(16.0));
            rustudio_engine::ti::paint(p, icon_r, tab.icon(), icon_col);

            let text_col = if selected { on_accent() } else { brand_cream() };
            let tab_text = ellipsize(ui, tab.label(), FontId::proportional(13.0), r.width() - 38.0 - 34.0);
            p.text(
                Pos2::new(r.min.x + 38.0, r.center().y),
                egui::Align2::LEFT_CENTER,
                tab_text,
                FontId::proportional(13.0),
                text_col,
            );

            if tab == Tab::Activity && !self.mcp.activity.is_empty() {
                let count = self.mcp.activity.len().to_string();
                let badge_col = if !self.mcp.confirm.is_empty() { theme::warn() } else { brand_dim() };
                p.text(
                    Pos2::new(r.max.x - 14.0, r.center().y),
                    egui::Align2::RIGHT_CENTER,
                    count,
                    FontId::proportional(11.0),
                    badge_col,
                );
            } else if tab == Tab::Settings && self.mcp.error.is_some() {
                p.circle_filled(Pos2::new(r.max.x - 14.0, r.center().y), 4.0, theme::error());
            }

            if resp.clicked() {
                self.mcp.tab = tab;
            }
        }
    }

    fn mcp_draw_top_tabs(&mut self, ui: &mut egui::Ui, total_w: f32) {
        // Pill strip: inset rounded container, selected tab is a royal-blue
        // brand pill (UICorner 12), smooth 160 ms selection fade.
        let pad = 6.0;
        let tab_w = ((total_w - pad * 2.0) / Tab::ALL.len() as f32).floor().max(40.0);
        ui.add_space(pad);
        for tab in Tab::ALL {
            let selected = self.mcp.tab == tab;
            let (r, resp) = ui.allocate_exact_size(Vec2::new(tab_w, 48.0), Sense::click());
            let pill = r.shrink2(Vec2::new(3.0, 5.0));
            let p = ui.painter();
            // v10.2: paint selection directly, no animate_bool on an
            // auto-generated resp.id (conditional allocations shift auto
            // ids, restarting the animation + repaint loop = flicker).
            if selected {
                crate::mobile_ui::paint_brand_surface(p, pill, 12, resp.is_pointer_button_down_on());
            } else if resp.is_pointer_button_down_on() {
                p.rect_filled(pill, 12.0, brand_hover());
            }
            let col = if selected { on_accent() } else { brand_dim() };
            let label = if tab == Tab::Activity && !self.mcp.activity.is_empty() {
                format!("{} ({})", tab.label(), self.mcp.activity.len())
            } else {
                tab.label().to_string()
            };
            let font = if selected { FontId::proportional(12.5) } else { FontId::proportional(12.0) };
            let shown = ellipsize(ui, &label, font.clone(), pill.width() - 10.0);
            p.text(pill.center(), egui::Align2::CENTER_CENTER, shown, font, col);
            let resp = resp.on_hover_text(label);
            if resp.clicked() {
                self.mcp.tab = tab;
            }
        }
    }

    fn mcp_draw_footer(&mut self, ui: &mut egui::Ui, narrow: bool, want_close: &mut bool) {
        let (col, _, text) = self.mcp_status_badge();
        let touch_sized = mcp_touch_sized(narrow);
        // Lay out action buttons right-to-left first so long status text on
        // narrow mobile screens never pushes Copy URL / Done off-screen.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if primary_btn(ui, if id_lang() { "Selesai" } else { "Done" }, if narrow { 64.0 } else { 84.0 }, touch_sized).clicked() {
                *want_close = true;
            }
            ui.add_space(6.0);
            let copy_key = if self.mcp.tab == Tab::Connect { "footer_json" } else { "footer_url" };
            let copy_label = if is_recently_copied(ui.ctx(), copy_key) {
                if id_lang() { "Tersalin!" } else { "Copied!" }
            } else if self.mcp.tab == Tab::Connect {
                if id_lang() { "Salin JSON" } else { "Copy JSON" }
            } else if id_lang() {
                "Salin URL"
            } else {
                "Copy URL"
            };
            if secondary_btn(ui, copy_label, if narrow { 82.0 } else { 94.0 }, touch_sized).clicked() {
                let url = self.mcp_current_url();
                if self.mcp.tab == Tab::Connect {
                    let token = self.mcp.settings.require_token.then_some(self.mcp.settings.token.as_str());
                    let code = (!self.mcp.settings.account_code.is_empty())
                        .then_some(self.mcp.settings.account_code.as_str());
                    copy_text(ui.ctx(), snippets(&url, token, code).json_http);
                } else {
                    copy_text(ui.ctx(), url);
                }
                mark_copied(ui.ctx(), copy_key);
            }
            if self.mcp.error.is_some() {
                ui.add_space(6.0);
                if secondary_btn(ui, if id_lang() { "Coba lagi" } else { "Retry" }, 58.0, touch_sized).clicked() {
                    self.mcp.retry();
                }
            }
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let (dr, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                ui.painter().circle_filled(dr.center(), 4.0, col);
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(text).size(12.0).color(brand_dim())).truncate());
            });
        });
    }

    fn mcp_draw_page(&mut self, ui: &mut egui::Ui, narrow: bool) {
        let touch_sized = mcp_touch_sized(narrow);
        if touch_sized {
            ui.spacing_mut().interact_size.y = ui.spacing().interact_size.y.max(44.0);
        }
        ui.label(RichText::new(self.mcp.tab.label()).size(20.0).strong().color(brand_cream()));
        ui.add_space(10.0);
        section_divider(ui);
        ui.add_space(12.0);

        match self.mcp.tab {
            Tab::Settings => self.mcp_settings_ui(ui, narrow),
            Tab::Permissions => self.mcp_permissions_ui(ui, narrow),
            Tab::Connect => self.mcp_connect_ui(ui, touch_sized),
            Tab::Activity => self.mcp_activity_ui(ui, touch_sized),
        }
    }


    /// Premium status card: server on/off, relay host, connected clients,
    /// active permission preset — one glance, no hunting.
    fn mcp_status_card(&self, ui: &mut egui::Ui) {
        let (col, badge, text) = self.mcp_status_badge();
        let url = self.mcp_current_url();
        let host = url
            .split("://")
            .nth(1)
            .and_then(|rest| rest.split('/').next())
            .unwrap_or("127.0.0.1")
            .to_string();
        let clients = self.mcp.clients();
        let preset = self.mcp.settings.groups.matching_preset();
        let preset_label = match preset {
            Some(p) => {
                if id_lang() {
                    p.label_id()
                } else {
                    p.label()
                }
            }
            None => {
                if id_lang() {
                    "Kustom"
                } else {
                    "Custom"
                }
            }
        };
        egui::Frame::NONE
            .fill(brand_card())
            .stroke(Stroke::new(1.0, brand_border()))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(egui::Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    crate::icons::logo(ui, 34.0);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        // Reserve room for the status badge on the right
                        // so title/status truncate instead of sliding
                        // under / past it (v16.3).
                        ui.set_max_width((ui.available_width() - 150.0).max(90.0));
                        ui.add(egui::Label::new(RichText::new("Syaa Studio MCP").size(14.5).strong().color(brand_cream())).truncate());
                        ui.add(egui::Label::new(RichText::new(&text).size(11.5).color(brand_dim())).truncate())
                            .on_hover_text(&text);
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::Frame::NONE
                            .fill(Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 36))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 110)))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(egui::Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (dr, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                    ui.painter().circle_filled(dr.center(), 4.0, col);
                                    ui.label(RichText::new(badge).size(11.5).strong().color(col));
                                });
                            });
                    });
                });
                ui.add_space(10.0);
                let chips_w = ui.available_width();
                ui.horizontal_wrapped(|ui| {
                    for (k, v) in [
                        (if id_lang() { "Relay" } else { "Relay" }, host),
                        (
                            if id_lang() { "Klien" } else { "Clients" },
                            if clients.is_empty() {
                                if id_lang() { "belum ada".into() } else { "none yet".into() }
                            } else {
                                clients.iter().map(|c| c.name.clone()).collect::<Vec<_>>().join(", ")
                            },
                        ),
                        (if id_lang() { "Preset izin" } else { "Preset" }, preset_label.to_string()),
                    ] {
                        egui::Frame::NONE
                            .fill(brand_card_alt())
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(egui::Margin::symmetric(9, 4))
                            .show(ui, |ui| {
                                let full = format!("{k}: {v}");
                                let shown = ellipsize(ui, &full, FontId::proportional(11.5), (chips_w - 24.0).max(60.0));
                                ui.add(egui::Label::new(RichText::new(shown).size(11.5).color(brand_cream())).truncate())
                                    .on_hover_text(full);
                            });
                        ui.add_space(6.0);
                    }
                });
            });
        ui.add_space(12.0);
    }

    fn mcp_settings_ui(&mut self, ui: &mut egui::Ui, narrow: bool) {
        let mut changed = false;
        let touch_sized = mcp_touch_sized(narrow);

        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        let forced = std::env::var_os("RUSTUDIO_MCP").is_some_and(|v| !v.is_empty() && v != "0");
        #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
        let forced = false;

        self.mcp_status_card(ui);

        // v14.1: stable per-account MCP URL + user-chosen Kode MCP + token.
        // The code is the bridge: AI connects with URL + X-MCP-Code + bearer
        // token; reinstall + same account + same code reclaims the address.
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            self.mcp.account_poll();
            let signed_id = self.game.account.user_id().unwrap_or(0);
            let username = self.game.account.names().map(|(n, _)| n).unwrap_or_default();
            let claimed_here = signed_id != 0
                && self.mcp.settings.account_user_id == signed_id
                && !self.mcp.settings.account_slug.is_empty();
            // Probe once per signed-in account per run (existence only).
            if signed_id != 0 && !claimed_here && self.mcp.account_attempted_for != signed_id
                && self.mcp.account_rx.is_none() && !self.mcp.account_needs_proof
                && !self.mcp.account_needs_code_set
            {
                self.mcp.account_probe(signed_id, username.clone());
            }
            section_heading(ui, if id_lang() { "Alamat MCP Tetap per Akun" } else { "Stable MCP Address per Account" });
            ui.add_space(8.0);
            if signed_id == 0 {
                info_banner(ui, if id_lang() {
                    "Login akun Roblox dulu. Tiap akun punya alamat MCP tetap + Kode MCP (password buatanmu sendiri) yang tersimpan di server Syaa Hub, jadi hapus + instal ulang aplikasi tidak mengubah alamatnya."
                } else {
                    "Sign in to your Roblox account first. Every account gets a stable MCP address + a Kode MCP (your own password) stored on the Syaa Hub server, so deleting and reinstalling the app keeps the same address."
                });
            } else if claimed_here {
                let url = self.mcp_current_url();
                let code = self.mcp.settings.account_code.clone();
                let token = self.mcp.settings.token.clone();
                setting_row(ui, narrow, if id_lang() { "URL MCP" } else { "MCP URL" }, |ui| {
                    mono_pill_box(ui, &url);
                    ui.add_space(6.0);
                    let lbl = if is_recently_copied(ui.ctx(), "account_url") { "Copied!" } else if id_lang() { "Salin URL" } else { "Copy URL" };
                    if secondary_small_btn(ui, lbl, touch_sized).clicked() {
                        copy_text(ui.ctx(), url.clone());
                        mark_copied(ui.ctx(), "account_url");
                    }
                });
                ui.add_space(8.0);
                setting_row(ui, narrow, "Kode MCP", |ui| {
                    let show_key = egui::Id::new("mcp_show_code");
                    let shown = ui.ctx().data(|d| d.get_temp::<bool>(show_key)).unwrap_or(true);
                    if code.is_empty() {
                        // Older install / auto-reclaim: the relay only keeps
                        // a hash, so this device genuinely does not know the
                        // code. Say so, and let the person type it once:
                        // it is verified against the relay (no rotation)
                        // before being stored locally for show/copy.
                        ui.label(RichText::new(if id_lang() {
                            "Kode MCP belum tersimpan di perangkat ini (server hanya menyimpan hash-nya, jadi tidak bisa ditampilkan dari server). Ketik kode yang kamu buat dulu, nanti dicek ke relay lalu disimpan di perangkat ini biar bisa ditampilkan/disalin. Lupa kodenya? Pakai Ganti Kode MCP di bawah."
                        } else {
                            "Your Kode MCP is not stored on this device yet (the server only keeps its hash, so it cannot be shown from the server). Type the code you set before; it is checked with the relay, then stored on this device so it can be shown/copied. Forgot it? Use Change Kode MCP below."
                        }).size(11.5).color(brand_dim()));
                        ui.add_space(6.0);
                        let input_id = egui::Id::new("mcp_save_existing_code_input");
                        let mut typed = ui.ctx().data(|d| d.get_temp::<String>(input_id)).unwrap_or_default();
                        ui.horizontal_wrapped(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut typed)
                                .password(!shown)
                                .hint_text(if id_lang() { "Kode MCP kamu" } else { "Your Kode MCP" })
                                .desired_width(ui.available_width().min(240.0)));
                            if secondary_small_btn(ui, if shown { if id_lang() { "Sembunyikan" } else { "Hide" } } else if id_lang() { "Tampilkan" } else { "Show" }, touch_sized).clicked() {
                                ui.ctx().data_mut(|d| d.insert_temp(show_key, !shown));
                            }
                            let busy = self.mcp.account_rx.is_some();
                            if secondary_small_btn(ui, if id_lang() { "Cek & Simpan" } else { "Check & Save" }, touch_sized).clicked()
                                && !busy && typed.chars().count() >= 8 {
                                self.mcp.account_verify_and_save_code(typed.clone());
                                typed.clear();
                            }
                        });
                        if !typed.is_empty() && typed.chars().count() < 8 {
                            ui.label(RichText::new(if id_lang() { "Kode MCP minimal 8 karakter." } else { "Kode MCP needs at least 8 characters." }).size(11.5).color(brand_dim()));
                        }
                        ui.ctx().data_mut(|d| d.insert_temp(input_id, typed));
                        ui.add_space(6.0);
                        let confirm_key = egui::Id::new("mcp_new_visible_code_confirm");
                        let confirming = ui.ctx().data(|d| d.get_temp::<bool>(confirm_key)).unwrap_or(false);
                        if secondary_small_btn(ui, if confirming {
                            if id_lang() { "Yakin? Kode + token lama mati" } else { "Sure? Old code + token die" }
                        } else if id_lang() { "Buat Kode Baru yang Bisa Dilihat" } else { "Create a New Visible Code" }, touch_sized).clicked() {
                            if confirming {
                                ui.ctx().data_mut(|d| d.insert_temp(confirm_key, false));
                                self.mcp.account_change_code(None, random_mcp_code());
                            } else {
                                ui.ctx().data_mut(|d| d.insert_temp(confirm_key, true));
                            }
                        }
                        ui.label(RichText::new(if id_lang() {
                            "Lupa kode lama? Tombol ini bikin kode baru acak yang langsung tampil + bisa disalin di panel ini. Token ikut berganti, AI lama perlu connect ulang pakai kode + token baru."
                        } else {
                            "Forgot the old code? This makes a new random code shown and copyable right here. The token rotates too; old AIs reconnect with the new code + token."
                        }).size(11.5).color(brand_dim()));
                    } else {
                        let display = if shown { code.clone() } else { "••••••••".to_string() };
                        mono_pill_box(ui, &display);
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if secondary_small_btn(ui, if shown { if id_lang() { "Sembunyikan" } else { "Hide" } } else if id_lang() { "Tampilkan" } else { "Show" }, touch_sized).clicked() {
                                ui.ctx().data_mut(|d| d.insert_temp(show_key, !shown));
                            }
                            let lbl = if is_recently_copied(ui.ctx(), "account_code") { "Copied!" } else if id_lang() { "Salin Kode" } else { "Copy Code" };
                            if secondary_small_btn(ui, lbl, touch_sized).clicked() {
                                copy_text(ui.ctx(), code.clone());
                                mark_copied(ui.ctx(), "account_code");
                            }
                        });
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new(if id_lang() {
                        "AI menyambung pakai URL + Kode MCP ini (header X-MCP-Code) + Token. Kode bisa kamu custom sendiri; kalau bocor tinggal ganti di bawah, kode lama langsung mati."
                    } else {
                        "AI connects with this URL + Kode MCP (X-MCP-Code header) + Token. The code is yours to customize; if it leaks, change it below and the old code dies immediately."
                    }).size(11.5).color(brand_dim()));
                });
                ui.add_space(8.0);
                setting_row(ui, narrow, "Token", |ui| {
                    let show_key = egui::Id::new("mcp_show_account_token");
                    let shown = ui.ctx().data(|d| d.get_temp::<bool>(show_key)).unwrap_or(true);
                    let display = if shown {
                        token.clone()
                    } else {
                        format!("{}••••••••••••", &token[..token.len().min(6)])
                    };
                    mono_pill_box(ui, &display);
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if secondary_small_btn(ui, if shown { if id_lang() { "Sembunyikan" } else { "Hide" } } else if id_lang() { "Tampilkan" } else { "Show" }, touch_sized).clicked() {
                            ui.ctx().data_mut(|d| d.insert_temp(show_key, !shown));
                        }
                        let lbl = if is_recently_copied(ui.ctx(), "account_token") { "Copied!" } else if id_lang() { "Salin Token" } else { "Copy Token" };
                        if secondary_small_btn(ui, lbl, touch_sized).clicked() {
                            copy_text(ui.ctx(), token.clone());
                            mark_copied(ui.ctx(), "account_token");
                        }
                        let confirm_key = egui::Id::new("mcp_account_regen_confirm");
                        let confirming = ui.ctx().data(|d| d.get_temp::<bool>(confirm_key)).unwrap_or(false);
                        // Short confirm label (v16.3): the long sentence
                        // overflowed the button row on narrow screens;
                        // full warning lives in the tooltip.
                        let regen_lbl = if confirming {
                            if id_lang() { "Yakin? AI putus" } else { "Sure? AIs disconnect" }
                        } else {
                            "Regenerate Token"
                        };
                        if secondary_small_btn(ui, regen_lbl, touch_sized)
                            .on_hover_text(if id_lang() { "Token lama + AI terpasang akan putus" } else { "Old token + paired AIs will disconnect" })
                            .clicked() {
                            if confirming {
                                ui.ctx().data_mut(|d| d.insert_temp(confirm_key, false));
                                self.mcp.account_regenerate();
                            } else {
                                ui.ctx().data_mut(|d| d.insert_temp(confirm_key, true));
                            }
                        }
                    });
                });
                ui.add_space(8.0);
                setting_row(ui, narrow, if id_lang() { "Ganti Kode MCP" } else { "Change Kode MCP" }, |ui| {
                    ui.label(RichText::new(if id_lang() {
                        "Ketik bebas sendiri atau tekan Acak. Simpan = kode lama langsung tidak bisa dipakai AI, token ikut berganti, update AI kamu dengan kode + token baru."
                    } else {
                        "Type your own or tap Random. Saving kills the old code immediately and rotates the token; update your AI with the new code + token."
                    }).size(11.5).color(brand_dim()));
                    ui.add_space(6.0);
                    let old_id = egui::Id::new("mcp_old_code_input");
                    let new_id = egui::Id::new("mcp_new_code_input");
                    let show_id = egui::Id::new("mcp_change_code_show");
                    let show = ui.ctx().data(|d| d.get_temp::<bool>(show_id)).unwrap_or(false);
                    let mut old_code = ui.ctx().data(|d| d.get_temp::<String>(old_id)).unwrap_or_default();
                    let mut new_code = ui.ctx().data(|d| d.get_temp::<String>(new_id)).unwrap_or_default();
                    ui.add(egui::TextEdit::singleline(&mut old_code)
                        .password(!show)
                        .hint_text(if id_lang() { "Kode MCP lama (kosongkan kalau lupa, pakai token)" } else { "Old Kode MCP (leave empty if forgotten, uses token)" })
                        .desired_width(ui.available_width().min(280.0)));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut new_code)
                            .password(!show)
                            .hint_text(if id_lang() { "Kode MCP baru (min 8 karakter)" } else { "New Kode MCP (min 8 characters)" })
                            .desired_width(ui.available_width().min(240.0)));
                        if secondary_small_btn(ui, if id_lang() { "Acak" } else { "Random" }, touch_sized).clicked() {
                            new_code = random_mcp_code();
                        }
                        if secondary_small_btn(ui, if show { if id_lang() { "Sembunyikan" } else { "Hide" } } else if id_lang() { "Tampilkan" } else { "Show" }, touch_sized).clicked() {
                            ui.ctx().data_mut(|d| d.insert_temp(show_id, !show));
                        }
                    });
                    ui.add_space(6.0);
                    let valid = new_code.chars().count() >= 8;
                    if secondary_small_btn(ui, if id_lang() { "Simpan Kode Baru" } else { "Save New Code" }, touch_sized).clicked() && valid {
                        let old = if old_code.trim().is_empty() { None } else { Some(old_code.clone()) };
                        self.mcp.account_change_code(old, new_code.clone());
                        old_code.clear();
                        new_code.clear();
                    }
                    if !new_code.is_empty() && !valid {
                        ui.label(RichText::new(if id_lang() { "Kode MCP minimal 8 karakter." } else { "Kode MCP needs at least 8 characters." }).size(11.5).color(brand_dim()));
                    }
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(old_id, old_code);
                        d.insert_temp(new_id, new_code);
                    });
                });
            } else if self.mcp.account_needs_code_set {
                info_banner(ui, if id_lang() {
                    "Buat Kode MCP kamu sendiri (seperti password, min 8 karakter) atau tekan Acak. Kode ini jembatannya: AI menyambung pakai URL + Kode MCP + Token, setelah instal ulang alamat ini muncul otomatis begitu login. Simpan kodenya baik-baik, AI tetap membutuhkannya untuk menyambung."
                } else {
                    "Set your own Kode MCP (like a password, min 8 characters) or tap Random. This code is the bridge: AI connects with URL + Kode MCP + Token, after a reinstall this address reappears automatically on login. Keep the code safe; AI still needs it to connect."
                });
                ui.add_space(8.0);
                let code_id = egui::Id::new("mcp_set_code_input");
                let confirm_id = egui::Id::new("mcp_set_code_confirm");
                let show_id = egui::Id::new("mcp_set_code_show");
                let show = ui.ctx().data(|d| d.get_temp::<bool>(show_id)).unwrap_or(false);
                let mut code = ui.ctx().data(|d| d.get_temp::<String>(code_id)).unwrap_or_default();
                let mut confirm = ui.ctx().data(|d| d.get_temp::<String>(confirm_id)).unwrap_or_default();
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut code)
                        .password(!show)
                        .hint_text(if id_lang() { "Kode MCP (min 8 karakter)" } else { "Kode MCP (min 8 characters)" })
                        .desired_width(ui.available_width().min(240.0)));
                    if secondary_small_btn(ui, if id_lang() { "Acak" } else { "Random" }, touch_sized).clicked() {
                        code = random_mcp_code();
                        confirm = code.clone();
                    }
                    if secondary_small_btn(ui, if show { if id_lang() { "Sembunyikan" } else { "Hide" } } else if id_lang() { "Tampilkan" } else { "Show" }, touch_sized).clicked() {
                        ui.ctx().data_mut(|d| d.insert_temp(show_id, !show));
                    }
                });
                ui.add_space(6.0);
                ui.add(egui::TextEdit::singleline(&mut confirm)
                    .password(!show)
                    .hint_text(if id_lang() { "Ulangi Kode MCP" } else { "Repeat Kode MCP" })
                    .desired_width(ui.available_width().min(240.0)));
                ui.add_space(6.0);
                let valid = code.chars().count() >= 8 && code == confirm;
                if secondary_small_btn(ui, if id_lang() { "Simpan & Buat Alamat" } else { "Save & Create Address" }, touch_sized).clicked() && valid {
                    self.mcp.account_claim(signed_id, username.clone(), code.clone(), false);
                    code.clear();
                    confirm.clear();
                }
                if !code.is_empty() && !valid {
                    ui.label(RichText::new(if code.chars().count() < 8 {
                        if id_lang() { "Kode MCP minimal 8 karakter." } else { "Kode MCP needs at least 8 characters." }
                    } else if id_lang() { "Ulangi kode yang sama persis." } else { "Repeat the exact same code." }).size(11.5).color(brand_dim()));
                }
                ui.ctx().data_mut(|d| {
                    d.insert_temp(code_id, code);
                    d.insert_temp(confirm_id, confirm);
                });
            } else if self.mcp.account_needs_proof {
                warning_banner(ui, if id_lang() {
                    "Pengambilan otomatis gagal (lihat pesan error di bawah). Cadangan manual: masukkan Kode MCP yang kamu buat, lalu tekan Ambil Kembali."
                } else {
                    "Automatic fetch failed (see the error below). Manual fallback: enter the Kode MCP you set, then tap Reclaim."
                });
                ui.add_space(6.0);
                if secondary_small_btn(ui, if id_lang() { "Coba Otomatis Lagi" } else { "Retry Automatic" }, touch_sized).clicked() {
                    self.mcp.account_needs_proof = false;
                    self.mcp.account_status = None;
                    self.mcp.account_probe(signed_id, username.clone());
                }
                ui.add_space(8.0);
                let code_id = egui::Id::new("mcp_reclaim_code_input");
                let show_id = egui::Id::new("mcp_reclaim_code_show");
                let show = ui.ctx().data(|d| d.get_temp::<bool>(show_id)).unwrap_or(false);
                let mut code = ui.ctx().data(|d| d.get_temp::<String>(code_id)).unwrap_or_default();
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut code)
                        .password(!show)
                        .hint_text("Kode MCP")
                        .desired_width(ui.available_width().min(240.0)));
                    if secondary_small_btn(ui, if show { if id_lang() { "Sembunyikan" } else { "Hide" } } else if id_lang() { "Tampilkan" } else { "Show" }, touch_sized).clicked() {
                        ui.ctx().data_mut(|d| d.insert_temp(show_id, !show));
                    }
                    if secondary_small_btn(ui, if id_lang() { "Ambil Kembali" } else { "Reclaim" }, touch_sized).clicked()
                        && !code.is_empty()
                    {
                        self.mcp.account_claim(signed_id, username.clone(), code.clone(), true);
                        code.clear();
                    }
                });
                ui.ctx().data_mut(|d| d.insert_temp(code_id, code));
            } else if self.mcp.account_rx.is_some() {
                info_banner(ui, if id_lang() { "Mengambil alamat MCP tetap akunmu otomatis…" } else { "Fetching your account's stable MCP address automatically…" });
            } else {
                if secondary_small_btn(ui, if id_lang() { "Cek Alamat Tetap" } else { "Check Stable Address" }, touch_sized).clicked() {
                    self.mcp.account_attempted_for = 0;
                    self.mcp.account_probe(signed_id, username.clone());
                }
            }
            if let Some(status) = self.mcp.account_status.clone() {
                if status == "code_saved" {
                    ui.add_space(8.0);
                    info_banner(ui, if id_lang() {
                        "Kode MCP cocok dan sudah disimpan di perangkat ini. Sekarang bisa ditampilkan/disalin dari panel."
                    } else {
                        "Kode MCP verified and stored on this device. It can now be shown/copied from the panel."
                    });
                } else if let Some(err) = status.strip_prefix("error:") {
                    ui.add_space(8.0);
                    warning_banner(ui, &format!("{}: {err}", if id_lang() { "Alamat tetap gagal" } else { "Stable address failed" }));
                }
            }
            ui.add_space(12.0);
            section_divider(ui);
            ui.add_space(12.0);
        }

        section_heading(ui, "Server");
        ui.add_space(8.0);
        setting_row(ui, narrow, if id_lang() { "Server MCP" } else { "MCP Server" }, |ui| {
            changed |= toggle_row(ui, &mut self.mcp.settings.enabled, None, touch_sized);
            if forced {
                ui.add_space(3.0);
                ui.label(RichText::new("Forced on via RUSTUDIO_MCP").size(11.5).color(brand_dim()));
            }
        });

        ui.add_space(12.0);
        section_divider(ui);
        ui.add_space(12.0);

        section_heading(ui, if id_lang() { "Cursor AI Live" } else { "Live AI Cursor" });
        ui.add_space(8.0);
        setting_row(ui, narrow, if id_lang() { "Tampilkan Cursor AI" } else { "Show AI Cursor" }, |ui| {
            changed |= toggle_row(ui, &mut self.mcp.settings.show_ai_cursor, None, touch_sized);
            ui.label(RichText::new(if id_lang() {
                "Tiap AI punya cursor berwarna + label nama yang gerak live ke yang dia edit/klik."
            } else {
                "Each AI gets a coloured cursor with its name, gliding live to what it edits or clicks."
            }).size(11.5).color(brand_dim()));
        });
        ui.add_space(8.0);
        setting_row(ui, narrow, if id_lang() { "Ikuti AI" } else { "Follow AI" }, |ui| {
            changed |= toggle_row(ui, &mut self.mcp.settings.follow_ai, None, touch_sized);
            ui.label(RichText::new(if id_lang() {
                "Kamera & seleksi mengikuti edit AI. Sentuh layar = follow pause sebentar, kamu selalu menang."
            } else {
                "Camera and selection follow the AI's edits. Touching the screen pauses following; you always win."
            }).size(11.5).color(brand_dim()));
        });

        ui.add_space(8.0);
        setting_row(ui, narrow, if id_lang() { "VFX Tepi Layar" } else { "Edge VFX" }, |ui| {
            changed |= toggle_row(ui, &mut self.mcp.settings.edge_vfx, None, touch_sized);
            ui.label(RichText::new(if id_lang() {
                "Asap/aurora lembut warna AI mengelilingi tepi layar selama AI aktif."
            } else {
                "Soft AI-coloured aurora smoke around the screen edges while an AI is active."
            }).size(11.5).color(brand_dim()));
        });
        ui.add_space(8.0);
        setting_row(ui, narrow, if id_lang() { "Efek Mengetik Script" } else { "Script Typing Effect" }, |ui| {
            changed |= toggle_row(ui, &mut self.mcp.settings.typing_fx, None, touch_sized);
            ui.label(RichText::new(if id_lang() {
                "AI benar-benar mengetik di editor script. Sentuh layar untuk langsung selesai."
            } else {
                "The AI really types in the script editor. Touch to finish instantly."
            }).size(11.5).color(brand_dim()));
        });

        ui.add_space(8.0);
        setting_row(ui, narrow, if id_lang() { "SFX AI Ambil Kontrol" } else { "AI Takeover SFX" }, |ui| {
            changed |= toggle_row(ui, &mut self.mcp.settings.ai_sfx, None, touch_sized);
            ui.label(RichText::new(if id_lang() {
                "Bunyi shimmer halus \u{201c}sringgg\u{201d} saat AI baru muncul mengambil kontrol."
            } else {
                "Soft \u{201c}sringgg\u{201d} shimmer when an AI newly appears and takes control."
            }).size(11.5).color(brand_dim()));
        });

        ui.add_space(8.0);
        setting_row(ui, narrow, if id_lang() { "Efek Screenshot AI" } else { "AI Screenshot FX" }, |ui| {
            changed |= toggle_row(ui, &mut self.mcp.settings.screenshot_fx, None, touch_sized);
            ui.label(RichText::new(if id_lang() {
                "Bunyi cekrek, kilatan halus, thumbnail screenshot meluncur masuk ke popup AI."
            } else {
                "Shutter click, soft flash, screenshot thumbnail flies into the AI popup."
            }).size(11.5).color(brand_dim()));
        });
        ui.add_space(8.0);
        setting_row(ui, narrow, if id_lang() { "Usapan Ambil Alih" } else { "Takeover Wipe" }, |ui| {
            changed |= toggle_row(ui, &mut self.mcp.settings.takeover_wipe, None, touch_sized);
            ui.label(RichText::new(if id_lang() {
                "Sapuan cermin warna AI membesar di layar saat AI pertama mengambil kontrol."
            } else {
                "AI-coloured mirror sweep expanding across the screen when an AI first takes control."
            }).size(11.5).color(brand_dim()));
        });

        ui.add_space(12.0);
        section_divider(ui);
        ui.add_space(12.0);

        section_heading(ui, if id_lang() { "Transport" } else { "Transport" });
        ui.add_space(8.0);
        setting_row(ui, narrow, if id_lang() { "Protokol" } else { "Protocol" }, |ui| {
            #[cfg(target_arch = "wasm32")]
            ui.label(RichText::new("Streamable HTTP (WebSocket relay + OAuth 2.1)").size(12.5).color(brand_cream()));
            #[cfg(any(target_os = "ios", target_os = "android"))]
            ui.label(RichText::new("Streamable HTTP (Local 127.0.0.1 + Cloud Relay)").size(12.5).color(brand_cream()));
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            ui.label(RichText::new("Streamable HTTP (127.0.0.1)").size(12.5).color(brand_cream()));
        });
        ui.add_space(8.0);

        #[cfg(not(target_arch = "wasm32"))]
        {
            let port_label = if cfg!(any(target_os = "ios", target_os = "android")) { "Local Port" } else { "Port" };
            setting_row(ui, narrow, port_label, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut port = self.mcp.settings.port;
                    if ui.add(egui::DragValue::new(&mut port).range(1024..=65535)).changed() {
                        self.mcp.settings.port = port;
                        changed = true;
                        self.mcp.retry();
                    }
                    if port != DEFAULT_PORT && secondary_small_btn(ui, "Default", touch_sized).clicked() {
                        self.mcp.settings.port = DEFAULT_PORT;
                        changed = true;
                        self.mcp.retry();
                    }
                    if let Some(p) = self.mcp.port() {
                        if self.mcp.env_port.is_some() {
                            ui.label(RichText::new(format!("using {p} (RUSTUDIO_MCP)")).size(11.5).color(brand_dim()));
                        } else if p != self.mcp.settings.port {
                            ui.label(RichText::new(format!("using {p} (port taken)")).size(11.5).color(brand_dim()));
                        }
                    }
                });
            });
            #[cfg(any(target_os = "ios", target_os = "android"))]
            ui.add_space(8.0);
        }

        #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
        {
            let url = self.mcp_current_url();
            setting_row(ui, narrow, if id_lang() { "URL Endpoint" } else { "Endpoint URL" }, |ui| {
                mono_pill_box(ui, &url);
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    let url_copy_lbl = if is_recently_copied(ui.ctx(), "settings_url") { "Copied!" } else { "Copy URL" };
                    if secondary_small_btn(ui, url_copy_lbl, touch_sized).clicked() {
                        copy_text(ui.ctx(), url.clone());
                        mark_copied(ui.ctx(), "settings_url");
                    }
                    if self.mcp.settings.account_slug.is_empty() && secondary_small_btn(ui, "New URL", touch_sized)
                        .on_hover_text("Rotates your session URL; existing clients will need the new URL")
                        .clicked()
                    {
                        self.mcp.settings.session_id = super::settings::new_session_id();
                        changed = true;
                        self.mcp.retry();
                    }
                });
            });
            let relay_state = self.mcp.web.as_ref().map(|w| w.state());
            ui.add_space(8.0);
            match relay_unready_warning(self.mcp.settings.enabled, relay_state.as_ref()) {
                Some(msg) => warning_banner(ui, &msg),
                None => info_banner(ui, if id_lang() { "Relay terhubung. Klien AI bisa nyambung lewat URL di atas." } else { "Relay connected. AI clients can connect via the URL above." }),
            }
        }

        ui.add_space(12.0);
        section_divider(ui);
        ui.add_space(12.0);

        section_heading(ui, if id_lang() { "Autentikasi" } else { "Authentication" });
        ui.add_space(8.0);
        setting_row(ui, narrow, if id_lang() { "Wajib Token" } else { "Require Token" }, |ui| {
            changed |= toggle_row(ui, &mut self.mcp.settings.require_token, None, touch_sized);
        });
        ui.add_space(8.0);
        setting_row(ui, narrow, if id_lang() { "Token Bearer" } else { "Bearer Token" }, |ui| {
            let shown = ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new("mcp_show_token"))).unwrap_or(true);
            let t = self.mcp.settings.token.clone();
            let display = if shown {
                t.clone()
            } else {
                format!("{}••••••••••••", &t[..t.len().min(6)])
            };
            mono_pill_box(ui, &display);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if secondary_small_btn(ui, if shown { "Hide" } else { "Show" }, touch_sized).clicked() {
                    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("mcp_show_token"), !shown));
                }
                let tok_copy_lbl = if is_recently_copied(ui.ctx(), "settings_token") { "Copied!" } else { "Copy Token" };
                if secondary_small_btn(ui, tok_copy_lbl, touch_sized).clicked() {
                    copy_text(ui.ctx(), t);
                    mark_copied(ui.ctx(), "settings_token");
                }
                if secondary_small_btn(ui, "Rotate Token", touch_sized)
                    .on_hover_text("Generates a new secret token")
                    .clicked()
                {
                    // v14: account tokens rotate on the relay, never locally,
                    // or the registry hash would reject the app itself.
                    if self.mcp.settings.account_user_id != 0 && !self.mcp.settings.account_slug.is_empty() {
                        self.mcp.account_regenerate();
                    } else {
                        self.mcp.settings.token = super::settings::new_token();
                        changed = true;
                    }
                }
            });
        });

        if !self.mcp.settings.require_token {
            ui.add_space(8.0);
            let msg = if cfg!(target_arch = "wasm32") {
                "Token auth is off — anyone with the URL can control this tab."
            } else if cfg!(any(target_os = "ios", target_os = "android")) {
                "Token auth is off — anyone with the URL can control this session."
            } else {
                "Token auth is off — any local app can control Syaa Studio."
            };
            warning_banner(ui, msg);
        }

        #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
        {
            if let Some(w) = &self.mcp.web {
                let oauth = w.oauth_clients();
                if !oauth.is_empty() {
                    ui.add_space(12.0);
                    section_divider(ui);
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Paired OAuth Clients").size(14.5).strong().color(brand_cream()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if secondary_small_btn(ui, "Revoke All", touch_sized).clicked() {
                                w.revoke_all_oauth();
                            }
                        });
                    });
                    ui.add_space(6.0);
                    for c in oauth {
                        card_frame(ui, |ui| {
                            ui.horizontal(|ui| {
                                let name_w = (ui.available_width() - 92.0).max(80.0);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(name_w, 20.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_max_width(name_w);
                                        ui.add(egui::Label::new(RichText::new(&c.name).size(12.5).color(brand_cream())).truncate())
                                            .on_hover_text(&c.name);
                                    },
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if secondary_small_btn(ui, "Revoke", touch_sized).clicked() {
                                        w.revoke_client(&c.client_id);
                                    }
                                });
                            });
                        });
                        ui.add_space(4.0);
                    }
                }
            }
            if cfg!(any(target_os = "ios", target_os = "android")) || rustudio_core::rustudio_settings::mobile_ui() {
                ui.add_space(10.0);
                let hint = if cfg!(target_arch = "wasm32") {
                    "Keep Syaa Studio Web in the foreground while an agent calls tools (iOS pauses background tabs)."
                } else {
                    "Keep Syaa Studio in the foreground while an agent calls tools (mobile OSes pause background apps)."
                };
                info_banner(ui, hint);
            }
        }

        if changed {
            self.mcp.save_settings();
        }
    }

    fn mcp_permissions_ui(&mut self, ui: &mut egui::Ui, narrow: bool) {
        let mut changed = false;
        let touch_sized = mcp_touch_sized(narrow);
        // Bilingual panel: Bahasa Indonesia by default, English when the
        // person's language setting is English (Settings > Appearance).
        let id_lang = rustudio_core::i18n::language_id() != "en";

        section_heading(ui, if id_lang { "Preset Permission (Permission Presets)" } else { "Permission Presets" });
        ui.add_space(6.0);
        ui.label(
            RichText::new(if id_lang {
                "Preset mengatur grup tool + konfirmasi sekaligus. AI membaca batasan aktif ini lewat session_info."
            } else {
                "A preset sets the tool groups and confirmation policy together. The agent reads these active limits via session_info."
            })
            .size(12.0)
            .color(brand_dim()),
        );
        ui.add_space(8.0);
        let active_preset = self.mcp.settings.groups.matching_preset();
        // Premium preset cards: name + what the AI may do, selected = brand
        // surface + check. Two columns on wide, one on narrow phones.
        let preset_desc = |p: Preset| -> &'static str {
            match (p, id_lang) {
                (Preset::ViewOnly, true) => "AI cuma bisa lihat, tidak bisa mengubah apa pun.",
                (Preset::ViewOnly, false) => "The AI can only look, never change anything.",
                (Preset::SafeEdit, true) => "Lihat + edit + playtest. Tidak buka/simpan place, tidak Live.",
                (Preset::SafeEdit, false) => "Read + edit + playtest. No places, no Live.",
                (Preset::FullExceptLive, true) => "Semua kecuali tulis Live Team Create. Default aman.",
                (Preset::FullExceptLive, false) => "Everything except Live Team Create writes. Safe default.",
                (Preset::Full, true) => "Semua termasuk Live. Edit langsung ke semua kolaborator.",
                (Preset::Full, false) => "Everything including Live writes to all collaborators.",
            }
        };
        let cols = if narrow { 1 } else { 2 };
        let card_w = ((ui.available_width() - (cols as f32 - 1.0) * 8.0) / cols as f32).max(160.0);
        for row in Preset::ALL.chunks(cols) {
            ui.horizontal(|ui| {
                for (i, preset) in row.iter().copied().enumerate() {
                    if i > 0 {
                        ui.add_space(8.0);
                    }
                    let selected = active_preset == Some(preset);
                    // Height follows the wrapped description (v16.3):
                    // fixed 64 pt let 3-line descriptions paint past
                    // the card bottom on narrow widths.
                    let desc_probe = ui.painter().layout(
                        preset_desc(preset).to_string(),
                        FontId::proportional(11.0),
                        brand_dim(),
                        card_w - 28.0,
                    );
                    let card_h = (38.0 + desc_probe.size().y).max(64.0);
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                    let p = ui.painter();
                    if selected {
                        crate::mobile_ui::paint_brand_surface(p, r, 14, resp.is_pointer_button_down_on());
                    } else {
                        p.rect_filled(r, 14.0, if resp.is_pointer_button_down_on() { brand_card_alt() } else { brand_card() });
                        p.rect_stroke(r, 14.0, Stroke::new(1.0, brand_border()), egui::StrokeKind::Inside);
                    }
                    let label = if id_lang { preset.label_id() } else { preset.label() };
                    p.text(
                        Pos2::new(r.min.x + 14.0, r.min.y + 18.0),
                        egui::Align2::LEFT_CENTER,
                        ellipsize(ui, &if selected { format!("✓ {label}") } else { label.to_string() }, FontId::proportional(13.5), r.width() - 28.0),
                        FontId::proportional(13.5),
                        if selected { on_accent() } else { brand_cream() },
                    );
                    let desc = p.layout(
                        preset_desc(preset).to_string(),
                        FontId::proportional(11.0),
                        if selected { on_accent().gamma_multiply(0.85) } else { brand_dim() },
                        r.width() - 28.0,
                    );
                    p.galley(Pos2::new(r.min.x + 14.0, r.min.y + 30.0), desc, if selected { on_accent() } else { brand_cream() });
                    if resp.clicked() {
                        self.mcp.settings.groups = preset.groups();
                        self.mcp.settings.confirm = preset.confirm();
                        changed = true;
                    }
                }
            });
            ui.add_space(8.0);
        }
        if active_preset.is_none() {
            ui.label(
                RichText::new(if id_lang {
                    "Kustom — campuran grup manual, tidak sama persis dengan preset mana pun."
                } else {
                    "Custom — a manual group mix matching no preset exactly."
                })
                .size(12.0)
                .color(theme::warn()),
            );
            ui.add_space(6.0);
        }
        if active_preset == Some(Preset::Full) || self.mcp.settings.groups.live {
            ui.add_space(6.0);
            warning_banner(
                ui,
                if id_lang {
                    "Live aktif: edit AI langsung terlihat semua kolaborator Team Create. Matikan grup Live kalau tidak perlu."
                } else {
                    "Live is on: agent edits reach every Team Create collaborator. Turn the Live group off when you do not need it."
                },
            );
        }

        ui.add_space(14.0);
        section_divider(ui);
        ui.add_space(12.0);

        section_heading(ui, if id_lang { "Grup Tool yang Diizinkan (Allowed Tool Groups)" } else { "Allowed Tool Groups" });
        ui.add_space(10.0);
        for (i, g) in Group::ALL.iter().copied().enumerate() {
            if i > 0 {
                ui.add_space(8.0);
            }
            let on = self.mcp.settings.groups.get_mut(g);
            let label = if id_lang { g.label_id() } else { g.label() };
            let hint = if id_lang { g.hint_id() } else { g.hint() };
            setting_row(ui, narrow, label, |ui| {
                changed |= toggle_row(ui, on, Some(hint), touch_sized);
                ui.label(RichText::new(hint).size(11.5).color(brand_dim()));
                if g == Group::Live && *on {
                    ui.add_space(4.0);
                    warning_banner(
                        ui,
                        if id_lang {
                            "Edit langsung tereplikasi ke semua kolaborator Team Create."
                        } else {
                            "Edits replicate to all Team Create collaborators."
                        },
                    );
                }
            });
        }

        ui.add_space(14.0);
        section_divider(ui);
        ui.add_space(12.0);

        section_heading(ui, if id_lang { "Konfirmasi (Confirmation Prompt)" } else { "Confirmation Prompt" });
        ui.add_space(8.0);
        setting_row(ui, narrow, if id_lang { "Tanya Dulu (Ask Before)" } else { "Ask Before" }, |ui| {
            for c in [Confirm::Never, Confirm::Live, Confirm::Writes] {
                let selected = self.mcp.settings.confirm == c;
                changed |= ui
                    .radio_value(
                        &mut self.mcp.settings.confirm,
                        c,
                        RichText::new(if id_lang { c.label_id() } else { c.label() }).size(13.0).color(if selected { on_accent() } else { brand_cream() }),
                    )
                    .changed();
                ui.add_space(2.0);
            }
        });

        if self.mcp.allow_all {
            ui.add_space(8.0);
            card_frame(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("All calls allowed for this session.").size(12.0).color(theme::warn()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_small_btn(ui, "Ask Again", touch_sized).clicked() {
                            self.mcp.allow_all = false;
                        }
                    });
                });
            });
        }

        if changed {
            self.mcp.save_settings();
        }
    }

    fn mcp_connect_ui(&mut self, ui: &mut egui::Ui, touch_sized: bool) {
        // One clear flow at the top: status card + 3 steps, no hunting around.
        self.mcp_status_card(ui);
        ui.label(
            RichText::new(rustudio_core::i18n::tr("mcp_steps"))
                .size(12.5)
                .color(brand_dim()),
        );
        ui.add_space(12.0);
        let url = self.mcp_current_url();
        let token = self.mcp.settings.require_token.then_some(self.mcp.settings.token.as_str());
        let code = (!self.mcp.settings.account_code.is_empty())
            .then_some(self.mcp.settings.account_code.as_str());
        let sn = snippets(&url, token, code);

        #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
        {
            let relay_state = self.mcp.web.as_ref().map(|w| w.state());
            match relay_unready_warning(self.mcp.settings.enabled, relay_state.as_ref()) {
                Some(msg) => warning_banner(ui, &msg),
                None => info_banner(ui, if id_lang() { "Relay terhubung. Tempel URL/JSON di bawah ke klien AI kamu." } else { "Relay connected. Paste the URL/JSON below into your AI client." }),
            }
            ui.add_space(10.0);
        }

        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            let local_url = self.mcp.local_url();
            let local_sn = snippets(&local_url, token, None);
            snippet_card(ui, "Local Streamable HTTP Endpoint (Termux / On-Device / adb forward)", &local_url, 1, touch_sized);
            ui.add_space(10.0);
            snippet_card(ui, "Local Streamable HTTP JSON", &local_sn.json_http, 7, touch_sized);
            ui.add_space(10.0);
            snippet_card(ui, "Remote Relay Endpoint URL", &url, 1, touch_sized);
            ui.add_space(10.0);
            snippet_card(ui, "Remote Streamable HTTP JSON", &sn.json_http, 7, touch_sized);
            if let Some(t) = token {
                ui.add_space(10.0);
                let hdr = format!("Authorization: Bearer {t}");
                snippet_card(ui, "Authorization Header", &hdr, 1, touch_sized);
            }
        }

        #[cfg(target_arch = "wasm32")]
        {
            snippet_card(ui, "MCP Endpoint URL", &url, 1, touch_sized);
            ui.add_space(10.0);
            snippet_card(ui, "Streamable HTTP JSON", &sn.json_http, 7, touch_sized);
            if let Some(t) = token {
                ui.add_space(10.0);
                let hdr = format!("Authorization: Bearer {t}");
                snippet_card(ui, "Authorization Header", &hdr, 1, touch_sized);
            }
        }

        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        {
            snippet_card(ui, "Streamable HTTP JSON", &sn.json_http, 7, touch_sized);
            ui.add_space(10.0);
            snippet_card(ui, "Stdio Bridge JSON (any window)", &sn.json_stdio, 6, touch_sized);
            ui.add_space(10.0);
            snippet_card(ui, "CLI (stdio bridge)", &sn.claude_stdio, 1, touch_sized);
            ui.add_space(10.0);
            snippet_card(ui, "CLI (direct HTTP)", &sn.claude_http, 1, touch_sized);
        }

        // Presets for every AI client: Syaa Studio speaks standard MCP
        // (Streamable HTTP), so any MCP client can connect with the same URL.
        ui.add_space(10.0);
        snippet_card(ui, "VS Code (.vscode/mcp.json)", &sn.vscode_json, 7, touch_sized);
        ui.add_space(10.0);
        snippet_card(ui, "Cursor / Muse / klien MCP generik (mcpServers JSON)", &sn.json_http, 7, touch_sized);
        ui.add_space(10.0);
        snippet_card(ui, "Gemini CLI (~/.gemini/settings.json)", &sn.gemini_json, 7, touch_sized);
        ui.add_space(10.0);
        snippet_card(ui, "Qwen Code / Qwen-Agent (mcpServers JSON)", &sn.json_http, 7, touch_sized);
        ui.add_space(10.0);
        snippet_card(
            ui,
            "DeepSeek (lewat Cline / Cherry Studio)",
            "Aplikasi chat DeepSeek belum punya klien MCP bawaan, jadi tidak bisa nyambung langsung. Pakai Cline atau Cherry Studio dengan model DeepSeek (API key DeepSeek dimasukkan di klien itu, bukan di Syaa Studio), lalu tempel JSON generik di kartu Cursor/generik di atas sebagai server MCP-nya.",
            4,
            touch_sized,
        );
        ui.add_space(10.0);
        snippet_card(
            ui,
            "Muse (muse.ai)",
            "Tambah custom connector / MCP server remote di muse.ai, tempel URL endpoint di kartu paling atas, lalu di halaman authorize relay masukkan Token + Kode MCP dari panel ini (atau approve OAuth yang muncul di panel). Tidak perlu API key untuk MCP.",
            3,
            touch_sized,
        );
        ui.add_space(10.0);
        snippet_card(
            ui,
            "MCP vs API key — bedanya apa?",
            "MCP = AI di luar app (Muse, Gemini CLI, Qwen, Cline+DeepSeek, dll) nyambung KE Syaa Studio lewat relay mcp.syahub.biz.id + OAuth/token di panel ini, dengan izin sesuai tab Izin. API key = fitur AI assistant bawaan di dalam app (menu Assistant > Providers & API keys): key Anthropic/OpenAI/Gemini milikmu sendiri, tersimpan lokal di HP, ditampilkan masked, tidak pernah di-log. Dua hal berbeda; MCP tidak butuh API key, assistant internal tidak butuh MCP.",
            6,
            touch_sized,
        );
        ui.add_space(10.0);
        snippet_card(
            ui,
            "Panduan koneksi semua AI",
            "Syaa Studio memakai protokol MCP standar (Streamable HTTP + OAuth/bearer). Syaratnya: klien AI harus mendukung MCP remote HTTP (OAuth atau header bearer). Klien yang hanya mendukung MCP lokal stdio perlu bridge/proxy lokal dulu, tidak bisa langsung.\n\
             - Muse (muse.ai): tambah custom connector / MCP server remote, tempel URL endpoint, approve OAuth di panel ini.\n\
             - ChatGPT: Settings > Connectors (Developer Mode) > Add custom connector, tempel URL endpoint.\n\
             - Claude / Muse: Copy JSON di atas, atau CLI \"claude mcp add --transport http\" (desktop).\n\
             - Qwen (Qwen Code / Qwen-Agent): tambah server di konfigurasi MCP (mcpServers) dengan URL endpoint + header Authorization + X-MCP-Code (Kode MCP) kalau alamat tetap per akun aktif.\n\
             - Gemini (Gemini CLI): tambah mcpServers di settings.json dengan httpUrl = URL endpoint.\n\
             - DeepSeek: aplikasi chat DeepSeek belum punya klien MCP bawaan; pakai klien pihak ketiga yang support MCP (mis. Cline/Cherry Studio) dengan model DeepSeek, lalu tempel JSON generik.\n\
             - Cursor: Settings > MCP > Add server, tempel JSON mcpServers di atas.\n\
             - VS Code: simpan JSON \"servers\" di atas sebagai .vscode/mcp.json, lalu Start server.\n\
             - Windsurf: tambah serverUrl = URL endpoint di mcp_config.json.\n\
             - Klien MCP generik lain: JSON mcpServers standar, atau URL + header Authorization + X-MCP-Code.\n\
             Alamat tetap per akun butuh tiga hal: URL + Kode MCP (password buatanmu, bisa diganti/acak di panel) + Token. Jaga Kode MCP + token tetap rahasia; kalau bocor, ganti Kode MCP di panel (kode lama langsung mati, token ikut berganti) lalu update AI kamu.",
            14,
            touch_sized,
        );
    }

    fn mcp_activity_ui(&mut self, ui: &mut egui::Ui, touch_sized: bool) {
        if !self.mcp.presence.cursors.is_empty() {
            let chips_w = ui.available_width();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(if id_lang() { "AI hadir:" } else { "AI present:" }).size(12.0).color(brand_dim()));
                for c in &self.mcp.presence.cursors {
                    let [r, g, b] = c.color;
                    egui::Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(r, g, b, 36))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(r, g, b, 140)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(9, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (dr, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                ui.painter().circle_filled(dr.center(), 4.0, Color32::from_rgb(r, g, b));
                                let full = format!("{} · {}", c.display, c.label);
                                let shown = ellipsize(ui, &full, FontId::proportional(11.5), (chips_w - 64.0).max(60.0));
                                ui.add(egui::Label::new(RichText::new(shown).size(11.5).color(brand_cream())).truncate())
                                    .on_hover_text(full);
                            });
                        });
                    ui.add_space(6.0);
                }
            });
            ui.add_space(10.0);
        }
        if self.mcp.activity.is_empty() {
            card_frame(ui, |ui| {
                ui.add_space(12.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(if id_lang() { "Belum ada panggilan MCP" } else { "No MCP calls yet" }).size(13.0).color(brand_dim()));
                });
                ui.add_space(12.0);
            });
            return;
        }

        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} recent call(s)", self.mcp.activity.len())).size(12.0).color(brand_dim()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary_small_btn(ui, "Clear History", touch_sized).clicked() {
                    self.mcp.activity.retain(|a| a.ok.is_none());
                }
            });
        });
        ui.add_space(8.0);

        let mut answer = None;
        for a in self.mcp.activity.iter() {
            let waiting = self.mcp.confirm.iter().any(|(_, id, _)| *id == a.id);
            let (badge, col) = match a.ok {
                Some(true) => ("OK", STUDIO_GREEN),
                Some(false) => ("ERR", theme::error()),
                None if waiting => ("ASK", theme::warn()),
                None => ("RUN", STUDIO_BLUE),
            };
            let ms = a.ms.map(|m| format!("{m} ms")).unwrap_or_else(|| {
                let secs = a.started.elapsed().as_secs();
                format!("{:02}:{:02}", secs / 60, secs % 60)
            });

            card_frame(ui, |ui| {
                let client_short: String = a.client.chars().take(18).collect();
                let head = format!("{}  [{}]  {}  ·  {}  ·  {ms}", a.at, badge, a.tool, client_short);
                let row_col = if a.ok == Some(false) { theme::error() } else { col };
                egui::CollapsingHeader::new(RichText::new(head).color(row_col).monospace().size(12.0))
                    .id_salt(("mcp_act", a.id))
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Arguments").size(11.0).color(brand_dim()));
                        ui.add(egui::Label::new(RichText::new(breakable(&a.args)).monospace().size(11.5).color(brand_cream())).wrap());
                        if a.ok.is_some() {
                            ui.add_space(4.0);
                            ui.label(RichText::new("Result").size(11.0).color(brand_dim()));
                            let mut r = a.result.clone();
                            clip_text(&mut r, 1500);
                            ui.add(egui::Label::new(RichText::new(breakable(&r)).monospace().size(11.5).color(brand_cream())).wrap());
                        } else if waiting {
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if primary_btn(ui, "Allow", 72.0, touch_sized).clicked() {
                                    answer = Some((a.id, true));
                                }
                                if secondary_btn(ui, "Deny", 72.0, touch_sized).clicked() {
                                    answer = Some((a.id, false));
                                }
                            });
                        }
                    });
            });
            ui.add_space(6.0);
        }
        if let Some((id, allow)) = answer {
            self.mcp_answer(ui.ctx(), id, allow);
        }
    }

    #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
    fn mcp_auth_ui(&mut self, ctx: &egui::Context) {
        let Some(req) = self.mcp.auth_requests.front().cloned() else { return };
        let left = super::AUTH_TIMEOUT.as_secs_f32() - req.asked.elapsed().as_secs_f32();
        let mut decision = None;
        let max_w = (ctx.content_rect().width() - 24.0).clamp(260.0, 440.0);
        egui::Window::new("Authorize MCP Client")
            .id(egui::Id::new("mcp_oauth_confirm"))
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .default_width(max_w)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                egui::Frame::window(&ctx.global_style())
                    .fill(brand_bg())
                    .corner_radius(CornerRadius::same(20))
                    .inner_margin(egui::Margin::same(18))
                    .stroke(Stroke::new(1.0, brand_border())),
            )
            .show(ctx, |ui| {
                ui.add(egui::Label::new(RichText::new(format!("{} wants to connect via MCP (OAuth 2.1)", req.client_name)).size(14.5).strong().color(brand_cream())).wrap());
                if !req.client_id.is_empty() {
                    ui.add_space(2.0);
                    ui.add(egui::Label::new(RichText::new(breakable(&format!("Client ID: {}", req.client_id))).size(11.5).color(brand_dim())).wrap());
                }
                ui.add_space(8.0);
                ui.label(
                    RichText::new("This client will only be able to run the tool groups enabled under Permissions, and can be revoked at any time.")
                        .size(12.0)
                        .color(brand_dim()),
                );
                ui.add_space(6.0);
                ui.label(RichText::new(format!("Expires in {:>3.0} s", left.max(0.0))).size(11.0).color(brand_dim()));
                ui.add_space(12.0);
                let touch_sized = mcp_touch_sized(ctx.content_rect().width() < 640.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary_btn(ui, "Approve", 88.0, touch_sized).clicked() {
                        decision = Some(true);
                    }
                    ui.add_space(8.0);
                    if secondary_btn(ui, "Deny", 76.0, touch_sized).clicked() {
                        decision = Some(false);
                    }
                });
            });
        if let Some(approved) = decision {
            if self.mcp.auth_requests.front().is_some_and(|f| f.auth_id == req.auth_id) {
                if let Some(done) = self.mcp.auth_requests.pop_front() {
                    if let Some(w) = &self.mcp.web {
                        w.send_auth_decision(&done.auth_id, approved);
                    }
                }
            }
        }
    }

    /// Izin tool MCP: satu kartu kaca melayang di bawah tengah, antrean
    /// digabung jadi daftar ringkas. Source/JSON penuh TIDAK ditampilkan
    /// (dulu menutupi layar di Live Team Create); detail hanya bila user
    /// membuka "Lihat detail", terlipat dengan scroll berbatas tinggi.
    fn mcp_confirm_ui(&mut self, ctx: &egui::Context) {
        if self.mcp.confirm.is_empty() {
            return;
        }
        let id = id_lang();
        let live = self.live_team_create_ids().is_some();
        let rows: Vec<ConfirmRow> = self
            .mcp
            .confirm
            .iter()
            .map(|(job, act, at)| {
                let (action, target, summary) = confirm_human(&job.tool, &job.args, id);
                ConfirmRow {
                    act: *act,
                    client: job.client.clone(),
                    action,
                    target,
                    summary,
                    left: (120.0 - at.elapsed().as_secs_f32()).max(0.0),
                }
            })
            .collect();
        let n = rows.len();
        let first = &rows[0];
        let (brand, mono, rgb, _) = super::presence::brand_for(&first.client);
        let avatar = super::presence::avatar_texture(ctx, &brand);
        // Detail terlipat: simpan act yang dibuka di temp data.
        let detail_id = egui::Id::new("mcp_confirm_detail");
        let mut detail_act: Option<u64> = ctx.data_mut(|d| d.get_temp(detail_id)).flatten();
        if detail_act.is_some_and(|a| !rows.iter().any(|r| r.act == a)) {
            detail_act = None;
        }
        let detail_text = detail_act.and_then(|a| {
            self.mcp
                .confirm
                .iter()
                .find(|(_, act, _)| *act == a)
                .map(|(job, _, _)| {
                    let mut s = serde_json::to_string_pretty(&job.args).unwrap_or_default();
                    clip_text(&mut s, 4000);
                    s
                })
        });
        // Animasi masuk halus: geser naik + fade, reset tiap antrean baru.
        let now = ctx.input(|i| i.time);
        let anim_id = egui::Id::new("mcp_confirm_anim");
        let started: f64 = ctx.data_mut(|d| {
            let cur: Option<(u64, f64)> = d.get_temp(anim_id);
            match cur {
                Some((a, t)) if a == first.act => t,
                _ => {
                    d.insert_temp(anim_id, (first.act, now));
                    now
                }
            }
        });
        let t = (((now - started) / 0.28) as f32).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - t).powi(3);
        if t < 1.0 {
            ctx.request_repaint();
        }
        let screen = ctx.content_rect();
        let max_w = (screen.width() - 24.0).clamp(300.0, 460.0);
        let touch_sized = mcp_touch_sized(screen.width() < 640.0);
        let mut answer: Option<(u64, bool)> = None;
        let mut allow_all_now = false;
        let mut allow_session = false;
        let glass = Color32::from_rgba_unmultiplied(
            brand_bg().r(),
            brand_bg().g(),
            brand_bg().b(),
            238,
        );
        egui::Window::new("mcp_confirm_card")
            .id(egui::Id::new("mcp_confirm"))
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .constrain_to(screen.shrink(8.0))
            .default_width(max_w)
            .max_width(max_w)
            .anchor(
                egui::Align2::CENTER_BOTTOM,
                Vec2::new(0.0, -16.0 + (1.0 - ease) * 18.0),
            )
            .frame(
                egui::Frame::window(&ctx.global_style())
                    .fill(glass)
                    .corner_radius(CornerRadius::same(22))
                    .inner_margin(egui::Margin::same(14))
                    .stroke(Stroke::new(1.0, brand_border()))
                    .shadow(egui::Shadow {
                        offset: [0, 10],
                        blur: 32,
                        spread: 0,
                        color: Color32::from_black_alpha(90),
                    }),
            )
            .show(ctx, |ui| {
                ui.set_opacity(ease);
                ui.set_width(max_w - 28.0);
                // Kepala: avatar AI + nama + status antrean.
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                    let painter = ui.painter();
                    painter.circle_filled(
                        rect.center(),
                        20.0,
                        Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                    );
                    if let Some(tex) = &avatar {
                        painter.image(
                            tex.id(),
                            rect,
                            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        painter.text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            mono,
                            FontId::proportional(13.0),
                            Color32::WHITE,
                        );
                    }
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        let name = ellipsize(
                            ui,
                            &brand,
                            FontId::proportional(14.5),
                            (ui.available_width() - 70.0).max(60.0),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(name).size(14.5).strong().color(brand_cream()),
                            )
                            .truncate(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(if n > 1 {
                                    if id {
                                        format!("minta izin · {n} permintaan antre")
                                    } else {
                                        format!("asks permission · {n} requests waiting")
                                    }
                                } else if id {
                                    "minta izin".to_string()
                                } else {
                                    "asks permission".to_string()
                                })
                                .size(11.5)
                                .color(brand_dim()),
                            )
                            .truncate(),
                        );
                    });
                    if live {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::Frame::NONE
                                .fill(Color32::from_rgba_unmultiplied(240, 180, 60, 30))
                                .stroke(Stroke::new(
                                    1.0,
                                    Color32::from_rgba_unmultiplied(240, 180, 60, 110),
                                ))
                                .corner_radius(CornerRadius::same(16))
                                .inner_margin(egui::Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("LIVE")
                                            .size(10.5)
                                            .strong()
                                            .color(theme::warn()),
                                    );
                                });
                        });
                    }
                });
                if live {
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(if id {
                                "Live Team Create: perubahan ini sampai ke semua kolaborator."
                            } else {
                                "Live Team Create: this change reaches every collaborator."
                            })
                            .size(11.5)
                            .color(theme::warn()),
                        )
                        .wrap(),
                    );
                }
                ui.add_space(8.0);
                // Daftar ringkas, maks ~4 baris terlihat lalu scroll.
                egui::ScrollArea::vertical()
                    .max_height(232.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (i, row) in rows.iter().enumerate() {
                            if i > 0 {
                                ui.add_space(6.0);
                            }
                            card_frame(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let btn_w = if touch_sized { 148.0 } else { 132.0 };
                                    let text_w = (ui.available_width() - btn_w).max(80.0);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(text_w, 36.0),
                                        egui::Layout::top_down(egui::Align::LEFT),
                                        |ui| {
                                            ui.set_max_width(text_w);
                                            let act = ellipsize(
                                                ui,
                                                &row.action,
                                                FontId::proportional(13.0),
                                                text_w,
                                            );
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(act)
                                                        .size(13.0)
                                                        .strong()
                                                        .color(brand_cream()),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(&row.action);
                                            let sub = if row.summary.is_empty() {
                                                row.target.clone()
                                            } else if row.target.is_empty() {
                                                row.summary.clone()
                                            } else {
                                                format!("{} · {}", row.target, row.summary)
                                            };
                                            if !sub.is_empty() {
                                                let sub_e = ellipsize(
                                                    ui,
                                                    &sub,
                                                    FontId::proportional(11.0),
                                                    text_w,
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(sub_e)
                                                            .size(11.0)
                                                            .color(brand_dim()),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(&sub);
                                            }
                                        },
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if secondary_small_btn(
                                                ui,
                                                if id { "Tolak" } else { "Deny" },
                                                touch_sized,
                                            )
                                            .clicked()
                                            {
                                                answer = Some((row.act, false));
                                            }
                                            ui.add_space(6.0);
                                            if primary_btn(
                                                ui,
                                                if id { "Izinkan" } else { "Allow" },
                                                0.0,
                                                touch_sized,
                                            )
                                            .clicked()
                                            {
                                                answer = Some((row.act, true));
                                            }
                                        },
                                    );
                                });
                                // Detail terlipat per item.
                                let open = detail_act == Some(row.act);
                                let lbl = if open {
                                    if id { "Sembunyikan detail" } else { "Hide detail" }
                                } else if id {
                                    "Lihat detail"
                                } else {
                                    "Show detail"
                                };
                                if ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(lbl)
                                                .size(11.0)
                                                .color(brand_royal_light()),
                                        )
                                        .sense(Sense::click()),
                                    )
                                    .clicked()
                                {
                                    detail_act = if open { None } else { Some(row.act) };
                                }
                                if open {
                                    if let Some(text) = &detail_text {
                                        ui.add_space(4.0);
                                        egui::Frame::NONE
                                            .fill(brand_bg())
                                            .stroke(Stroke::new(1.0, brand_border()))
                                            .corner_radius(CornerRadius::same(10))
                                            .inner_margin(egui::Margin::symmetric(8, 6))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                egui::ScrollArea::vertical()
                                                    .max_height(140.0)
                                                    .id_salt(("mcp_confirm_detail_scroll", row.act))
                                                    .show(ui, |ui| {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(breakable(text))
                                                                    .monospace()
                                                                    .size(11.0)
                                                                    .color(brand_cream()),
                                                            )
                                                            .wrap(),
                                                        );
                                                    });
                                            });
                                    }
                                }
                            });
                        }
                    });
                ui.add_space(8.0);
                // Auto-decline yang tertua, jelas + bar tipis.
                let left = first.left;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if id {
                            format!("Otomatis ditolak dalam {left:.0} dtk")
                        } else {
                            format!("Auto-declines in {left:.0} s")
                        })
                        .size(11.0)
                        .color(if left < 20.0 { theme::warn() } else { brand_dim() }),
                    );
                });
                ui.add_space(3.0);
                ui.add(
                    egui::ProgressBar::new((left / 120.0).clamp(0.0, 1.0))
                        .desired_height(3.0)
                        .corner_radius(2)
                        .fill(if left < 20.0 { theme::warn() } else { brand_royal() }),
                );
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if n > 1
                        && primary_btn(
                            ui,
                            &if id {
                                format!("Izinkan semua ({n})")
                            } else {
                                format!("Allow all ({n})")
                            },
                            0.0,
                            touch_sized,
                        )
                        .clicked()
                    {
                        allow_all_now = true;
                    }
                    if secondary_btn(
                        ui,
                        if id { "Izinkan sesi ini" } else { "Allow All Session" },
                        0.0,
                        touch_sized,
                    )
                    .clicked()
                    {
                        allow_session = true;
                    }
                });
            });
        ctx.data_mut(|d| d.insert_temp(detail_id, detail_act));
        if allow_session {
            self.mcp.allow_all = true;
        }
        if allow_all_now || allow_session {
            let ids: Vec<u64> = self.mcp.confirm.iter().map(|(_, id, _)| *id).collect();
            for act in ids {
                self.mcp_answer(ctx, act, true);
            }
        } else if let Some((act, allow)) = answer {
            self.mcp_answer(ctx, act, allow);
        }
    }
}

/// Satu baris antrean izin yang sudah diringkas buat kartu konfirmasi.
struct ConfirmRow {
    act: u64,
    #[allow(dead_code)]
    client: String,
    action: String,
    target: String,
    summary: String,
    left: f32,
}

/// Tool + args -> (aksi manusiawi, path target, ringkasan ukuran).
/// Tidak pernah mengembalikan source/JSON penuh.
fn confirm_human(tool: &str, args: &serde_json::Value, id: bool) -> (String, String, String) {
    let s = |k: &str| args.get(k).and_then(|v| v.as_str()).unwrap_or("");
    let target = {
        let p = [s("path"), s("target"), s("rig")]
            .into_iter()
            .find(|v| !v.is_empty())
            .unwrap_or("");
        if tool == "create_instance" && !s("parent").is_empty() && !s("name").is_empty() {
            format!("{}.{}", s("parent"), s("name"))
        } else if !p.is_empty() {
            p.to_string()
        } else if !s("parent").is_empty() {
            s("parent").to_string()
        } else if let Some(paths) = args.get("paths").and_then(|v| v.as_array()) {
            paths
                .first()
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        } else {
            String::new()
        }
    };
    let short = {
        let tail: Vec<&str> = target.rsplit('.').take(2).collect();
        let mut parts: Vec<&str> = tail.into_iter().rev().collect();
        if parts.first() == Some(&"game") {
            parts.remove(0);
        }
        parts.join(".")
    };
    let lines = |text: &str| {
        let n = text.lines().count();
        if id {
            format!("{n} baris · {} KB", (text.len() + 1023) / 1024)
        } else {
            format!("{n} lines · {} KB", (text.len() + 1023) / 1024)
        }
    };
    let (verb_id, verb_en, summary) = match tool {
        "set_source" => ("Menulis script", "Write script", lines(s("source"))),
        "create_instance" => (
            "Membuat instance",
            "Create instance",
            s("class").to_string(),
        ),
        "delete_instances" => {
            let n = args
                .get("paths")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or(1);
            (
                "Menghapus instance",
                "Delete instances",
                if id { format!("{n} instance") } else { format!("{n} instances") },
            )
        }
        "clone_instance" => ("Menduplikat instance", "Clone instance", String::new()),
        "move_instance" => ("Memindahkan instance", "Move instance", String::new()),
        "set_properties" => {
            let n = args
                .get("properties")
                .and_then(|v| v.as_object())
                .map(|o| o.len())
                .unwrap_or(0);
            (
                "Mengubah properti",
                "Change properties",
                if n > 0 {
                    if id { format!("{n} properti") } else { format!("{n} properties") }
                } else {
                    String::new()
                },
            )
        }
        "run_luau" => ("Menjalankan Luau", "Run Luau", lines(s("code"))),
        "insert_model" | "import_asset" => ("Memasukkan model/aset", "Insert model/asset", String::new()),
        "animate_character" => ("Membuat animasi karakter", "Animate character", String::new()),
        "mesh3d_from_image" => ("Membuat Mesh3D dari gambar", "Mesh3D from image", String::new()),
        "image_to_3d" => ("Membuat 3D dari gambar/prompt", "Image to 3D", String::new()),
        "start_play" | "play" => ("Memulai playtest", "Start playtest", String::new()),
        "stop_play" => ("Menghentikan playtest", "Stop playtest", String::new()),
        "send_input" => ("Mengendalikan karakter", "Control character", String::new()),
        "save_place" => ("Menyimpan place", "Save place", String::new()),
        "publish_place" | "publish" => ("Mempublish place", "Publish place", String::new()),
        "open_place" | "open_roblox_place" => ("Membuka place", "Open place", String::new()),
        "join_team_create" => ("Gabung Team Create", "Join Team Create", String::new()),
        "apply_project" | "file_sync_apply" => ("Menerapkan proyek/file", "Apply project/files", String::new()),
        "undo" => ("Undo", "Undo", String::new()),
        "redo" => ("Redo", "Redo", String::new()),
        _ => ("Menjalankan tool", "Run tool", tool.to_string()),
    };
    let verb = if id { verb_id } else { verb_en };
    let action = if short.is_empty() {
        verb.to_string()
    } else {
        format!("{verb} {short}")
    };
    (action, target, summary)
}


// ------------------------------------------------------------------ Studio Layout Primitives (matching game_settings_ui)

fn section_heading(ui: &mut egui::Ui, title: &str) {
    ui.add(egui::Label::new(RichText::new(title).size(14.5).strong().color(brand_cream())).wrap());
}

fn section_divider(ui: &mut egui::Ui) {
    let w = ui.available_width().max(1.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, brand_border());
}

fn setting_row(ui: &mut egui::Ui, narrow: bool, label: &str, body: impl FnOnce(&mut egui::Ui)) {
    if narrow {
        ui.label(RichText::new(label).size(13.0).strong().color(brand_cream()));
        ui.add_space(4.0);
        body(ui);
        return;
    }
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(LABEL_COL_WIDTH, 22.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_min_width(LABEL_COL_WIDTH);
                ui.set_max_width(LABEL_COL_WIDTH);
                ui.add_space(2.0);
                ui.add(egui::Label::new(RichText::new(label).size(13.0).color(brand_cream())).wrap());
            },
        );
        ui.add_space(10.0);
        ui.vertical(|ui| {
            body(ui);
        });
    });
}

fn toggle_row(ui: &mut egui::Ui, value: &mut bool, tooltip: Option<&str>, touch_sized: bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let mut r = studio_toggle(ui, value, touch_sized);
        changed = r.changed();
        ui.add_space(6.0);
        let mut lbl = ui.add(
            egui::Label::new(
                RichText::new(if *value { if id_lang() { "Nyala" } else { "On" } } else if id_lang() { "Mati" } else { "Off" })
                    .size(12.5)
                    .strong()
                    .color(if *value { STUDIO_BLUE } else { brand_dim() }),
            )
            .sense(Sense::click()),
        );
        if lbl.clicked() {
            *value = !*value;
            changed = true;
        }
        if let Some(tip) = tooltip {
            r = r.on_hover_text(tip);
            lbl = lbl.on_hover_text(tip);
            let _ = (r, lbl);
        }
    });
    changed
}

/// Studio-style pill toggle switch (exact match of Experience Settings' `studio_toggle`).
fn studio_toggle(ui: &mut egui::Ui, on: &mut bool, touch_sized: bool) -> egui::Response {
    let desired = if touch_sized { Vec2::new(56.0, 40.0) } else { Vec2::new(44.0, 24.0) };
    let (hit_rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let pill_size = if touch_sized { Vec2::new(52.0, 30.0) } else { desired };
    let rect = Rect::from_center_size(hit_rect.center(), pill_size);
    let p = ui.painter();
    let radius = rect.height() * 0.5;
    let hovered = resp.hovered() && !touch_sized;
    let bg = if *on {
        if hovered { brand_royal_light() } else { brand_royal() }
    } else if hovered {
        theme::divider()
    } else {
        theme::panel_alt()
    };
    p.rect_filled(rect, radius, bg);
    // v10.2: knob snaps to final state (no animate_bool on auto resp.id).
    let knob_x = if *on { rect.max.x - radius } else { rect.min.x + radius };
    p.circle_filled(Pos2::new(knob_x, rect.center().y), radius - 3.0, Color32::WHITE);
    resp
}

fn card_frame(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::NONE
        .fill(brand_card())
        .stroke(Stroke::new(1.0, brand_border()))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        });
}

fn mono_pill_box(ui: &mut egui::Ui, text: &str) {
    egui::Frame::NONE
        .fill(brand_card())
        .stroke(Stroke::new(1.0, brand_border()))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width().max(60.0));
            ui.add(egui::Label::new(RichText::new(breakable(&mask_bearer(text))).monospace().size(12.0).color(brand_cream())).wrap());
        });
}

/// v10: bearer tokens are masked in the DISPLAYED snippet (a screenshot or
/// screen recording must never leak the token); Copy still copies the real
/// text. Auth itself is unchanged.
fn mask_bearer(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("Bearer ") {
        out.push_str(&rest[..i + 7]);
        let tail = &rest[i + 7..];
        let end = tail.find(|c: char| c == '"' || c == '\'' || c.is_whitespace()).unwrap_or(tail.len());
        let tok = &tail[..end];
        if tok.len() > 6 {
            out.push_str(&tok[..6]);
            out.push_str("••••••••••••");
        } else {
            out.push_str(tok);
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

fn snippet_card(ui: &mut egui::Ui, title: &str, text: &str, rows: usize, touch_sized: bool) {
    let display = mask_bearer(text);
    card_frame(ui, |ui| {
        ui.horizontal(|ui| {
            // Reserve the Copy button's width (v16.3): long card titles
            // pushed Copy past the card edge / painted over it.
            let title_w = (ui.available_width() - 84.0).max(80.0);
            ui.allocate_ui_with_layout(
                Vec2::new(title_w, 20.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_max_width(title_w);
                    ui.add(egui::Label::new(RichText::new(title).size(13.0).strong().color(brand_cream())).truncate())
                        .on_hover_text(title);
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let lbl = if is_recently_copied(ui.ctx(), title) { "Copied!" } else { "Copy" };
                if secondary_small_btn(ui, lbl, touch_sized).clicked() {
                    copy_text(ui.ctx(), text.to_string());
                    mark_copied(ui.ctx(), title);
                }
            });
        });
        ui.add_space(6.0);
        if rustudio_core::rustudio_settings::touch_device() {
            egui::Frame::NONE
                .fill(brand_bg())
                .stroke(Stroke::new(1.0, brand_border()))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // Wrap inside the card (v16.3) instead of a sideways
                    // scroll that read as text spilling out of the UI;
                    // breakable() lets long URL/token lines wrap too.
                    // Copy still copies the untouched original.
                    ui.add(
                        egui::Label::new(
                            RichText::new(breakable(&display)).monospace().size(11.5).color(brand_cream()),
                        )
                        .wrap(),
                    );
                });
        } else {
            let mut t = display.clone();
            ui.add(
                egui::TextEdit::multiline(&mut t)
                    .font(egui::TextStyle::Monospace)
                    .desired_rows(rows)
                    .desired_width(ui.available_width()),
            );
        }
    });
}

fn warning_banner(ui: &mut egui::Ui, text: &str) {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(240, 180, 60, 26))
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(240, 180, 60, 90)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(breakable(text)).size(11.5).color(theme::warn())).wrap());
        });
}

#[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
fn info_banner(ui: &mut egui::Ui, text: &str) {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(0, 162, 255, 22))
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 162, 255, 70)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(breakable(text)).size(11.5).color(brand_cream())).wrap());
        });
}

fn primary_btn(ui: &mut egui::Ui, label: &str, min_w: f32, touch_sized: bool) -> egui::Response {
    let min_h = if touch_sized { 44.0 } else { 30.0 };
    ui.add(
        egui::Button::new(RichText::new(label).strong().size(13.0).color(on_accent()))
            .fill(brand_royal())
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(min_w, min_h)),
    )
}

fn secondary_btn(ui: &mut egui::Ui, label: &str, min_w: f32, touch_sized: bool) -> egui::Response {
    let min_h = if touch_sized { 44.0 } else { 30.0 };
    ui.add(
        egui::Button::new(RichText::new(label).size(13.0).color(brand_cream()))
            .fill(brand_card_alt())
            .stroke(Stroke::new(1.0, brand_border()))
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(min_w, min_h)),
    )
}

fn secondary_small_btn(ui: &mut egui::Ui, label: &str, touch_sized: bool) -> egui::Response {
    let min_h = if touch_sized { 44.0 } else { 24.0 };
    ui.add(
        egui::Button::new(RichText::new(label).size(12.0).color(brand_cream()))
            .fill(brand_card_alt())
            .stroke(Stroke::new(1.0, brand_border()))
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(0.0, min_h)),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn snippets_carry_the_url_and_token() {
        let s = super::snippets("http://127.0.0.1:44755/mcp", Some("abc"), Some("kode-saya"));
        assert!(s.claude_http.contains("--transport http syaa-studio http://127.0.0.1:44755/mcp --header \"Authorization: Bearer abc\""), "{}", s.claude_http);
        assert!(s.claude_stdio.ends_with(" mcp") && s.claude_stdio.contains("-- "));
        let j: serde_json::Value = serde_json::from_str(&s.json_http).unwrap();
        assert_eq!(j["mcpServers"]["syaa-studio"]["headers"]["Authorization"], "Bearer abc");
        assert_eq!(j["mcpServers"]["syaa-studio"]["headers"]["X-MCP-Code"], "kode-saya");
        assert!(s.claude_http.contains("--header \"X-MCP-Code: kode-saya\""), "{}", s.claude_http);
        let n = super::snippets("http://x/mcp", None, None);
        assert!(!n.claude_http.contains("--header"));
        assert_eq!(super::shell_quote("/a b/c"), "'/a b/c'");
    }

    #[test]
    fn mcp_panel_fits_and_clicks_copy_url_on_iphone_portrait_and_landscape() {
        for (w, h) in [(390.0_f32, 844.0_f32), (852.0_f32, 393.0_f32)] {
            let ctx = egui::Context::default();
            let mut app = crate::app::RustudioApp::new_in(&ctx, None, None, None, crate::app::Harness::test_empty(), false);
            let ed = &mut app.ed;
            ed.mcp.panel_open = true;
            ed.mcp.error = Some("A very long connection error message that must never push footer buttons off-screen".into());

            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(w, h));
            let mut raw = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            // Render two frames so egui settles layout.
            for _ in 0..2 {
                let mut o = ctx.run_ui(raw.clone(), |ui| {
                    ed.mcp_windows(ui.ctx());
                });
                o.textures_delta.clear();
            }
            let panel = ed.ui_rects.get("mcp.panel").copied().expect("mcp.panel rect");
            assert!(
                panel.min.x >= -0.5 && panel.min.y >= -0.5 && panel.max.x <= w + 0.5 && panel.max.y <= h + 0.5,
                "panel {panel:?} overflowed {w}x{h}"
            );

            // Click the "Copy URL" button in the right-aligned footer (left of "Done").
            let copy_pos = egui::Pos2::new(panel.max.x - 115.0, panel.max.y - 24.0);
            raw.events = vec![
                egui::Event::PointerMoved(copy_pos),
                egui::Event::PointerButton {
                    pos: copy_pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ];
            let mut o = ctx.run_ui(raw.clone(), |ui| {
                ed.mcp_windows(ui.ctx());
            });
            o.textures_delta.clear();
            raw.events = vec![
                egui::Event::PointerMoved(copy_pos),
                egui::Event::PointerButton {
                    pos: copy_pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
            ];
            let mut out = ctx.run_ui(raw, |ui| {
                ed.mcp_windows(ui.ctx());
            });
            out.textures_delta.clear();
            let copied = out.platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(_)));
            assert!(copied, "Copy URL tap at {copy_pos:?} in {panel:?} ({w}x{h}) did not trigger CopyText");
            assert!(super::is_recently_copied(&ctx, "footer_url"), "footer_url not marked copied on {w}x{h}");

            // Non-scrollable chrome rects must be published covering Copy URL / Done & top tabs.
            let no_scroll = ctx
                .data(|d| d.get_temp::<Vec<egui::Rect>>(egui::Id::new(super::MCP_NO_SCROLL_RECTS_KEY)))
                .expect("MCP_NO_SCROLL_RECTS_KEY must be published while panel is open");
            assert!(
                no_scroll.iter().any(|r| r.contains(copy_pos)),
                "footer Copy URL pos {copy_pos:?} must be covered by MCP_NO_SCROLL_RECTS_KEY ({no_scroll:?})"
            );

            // Closing the panel clears MCP_NO_SCROLL_RECTS_KEY.
            ed.mcp.panel_open = false;
            let mut close_out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    ed.mcp_windows(ui.ctx());
                },
            );
            close_out.textures_delta.clear();
            let cleared = ctx.data(|d| d.get_temp::<Vec<egui::Rect>>(egui::Id::new(super::MCP_NO_SCROLL_RECTS_KEY)));
            assert!(cleared.is_none(), "MCP_NO_SCROLL_RECTS_KEY must be cleared when MCP panel closes");
        }
    }

    #[test]
    fn relay_badge_warns_and_shows_reason_even_when_local_port_is_listening() {
        let (col, label, text) = super::relay_state_badge(&super::RelayState::Connecting, Some(44755), &[]);
        assert_eq!(col, super::theme::warn());
        assert_eq!(label, "Connecting");
        assert!(text.starts_with("Connecting to relay…"), "{text}");
        assert!(text.contains("127.0.0.1:44755"), "{text}");

        let (col, label, text) = super::relay_state_badge(
            &super::RelayState::Reconnecting {
                attempt: 3,
                reason: "TLS handshake failed".into(),
            },
            Some(44755),
            &[],
        );
        assert_eq!(col, super::theme::warn());
        assert_eq!(label, "Reconnecting");
        assert!(text.starts_with("Relay reconnecting (#3): TLS handshake failed"), "{text}");
        assert!(text.contains("127.0.0.1:44755"), "{text}");

        let (col, label, text) = super::relay_state_badge(&super::RelayState::Connected, Some(44755), &[]);
        assert_eq!(col, super::STUDIO_GREEN);
        assert_eq!(label, "Connected");
        assert!(text.contains("Connected to relay"), "{text}");
    }

    #[test]
    fn relay_unready_warning_explains_off_and_reconnecting_states() {
        let off = super::relay_unready_warning(false, None).expect("warning when off");
        assert!(off.contains("Session not found"), "{off}");

        let connecting = super::relay_unready_warning(true, Some(&super::RelayState::Connecting))
            .expect("warning while connecting");
        assert!(connecting.contains("Connecting to the MCP relay"), "{connecting}");

        let reconnecting = super::relay_unready_warning(
            true,
            Some(&super::RelayState::Reconnecting {
                attempt: 2,
                reason: "network unreachable".into(),
            }),
        )
        .expect("warning while reconnecting");
        assert!(reconnecting.contains("retry #2: network unreachable"), "{reconnecting}");

        let err = super::relay_unready_warning(true, Some(&super::RelayState::Error("capacity".into())))
            .expect("warning on error");
        assert!(err.contains("Relay error: capacity"), "{err}");

        assert!(super::relay_unready_warning(true, Some(&super::RelayState::Connected)).is_none());
    }
}
