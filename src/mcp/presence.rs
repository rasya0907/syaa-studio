//! AI live presence (v13): every connected MCP client gets its own
//! macOS-style cursor with a name label, so the person watching the screen
//! sees who is doing what, live. Purely visual: tool calls stay gated by
//! the permission presets in settings.rs; the cursor never grants access.
//!
//! The registry is fed from `Editor::mcp_run` (mod.rs) for every allowed
//! call, and painted once per frame from `finish_frame` (app.rs) on a
//! non-interactive foreground layer, so it never blocks the person's input.

use std::collections::VecDeque;

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Stroke, Vec2};
use rustudio_core::time::{Duration, Instant};

use rbx_dom_weak::types::{Ref, Variant};

use super::server::Job;

/// One AI client's on-screen cursor.
pub struct AiCursor {
    /// Full client name from initialize's clientInfo (registry key).
    pub name: String,
    /// Short label shown beside the arrow.
    pub display: String,
    pub color: [u8; 3],
    pos: Option<Pos2>,
    target: Pos2,
    /// What it is doing, e.g. "set_source · ServerScriptService.Main".
    pub label: String,
    pub tool: String,
    pub last: Instant,
    /// Last click: when, and the exact point clicked (ripple centre =
    /// arrow tip = the coordinate the action really used).
    click_at: Option<(Instant, Pos2)>,
    /// Scheduled clicks (send_input steps with `at` offsets), in order.
    pending_clicks: VecDeque<(Instant, Pos2, bool)>,
    trail: VecDeque<Pos2>,
}

/// All AI cursors plus the follow-the-AI camera state.
#[derive(Default)]
pub struct Presence {
    pub cursors: Vec<AiCursor>,
    /// Client whose call is running right now (for session_info /
    /// ai_cursor_move, which don't receive the client name directly).
    pub current_client: String,
    /// World point the camera should ease toward while following.
    follow_world: Option<glam::Vec3>,
    follow_until: Option<Instant>,
    /// The person touched the screen: following pauses, the person wins.
    follow_paused_until: Option<Instant>,
    /// Dynamic Island morph state (lerped, never snapped).
    island_alpha: f32,
    /// Island controls row shown (tap the island to expand, v13.1).
    island_controls: bool,
    /// Pop-in spring progress 0..1 for the avatar popup (v13.2).
    island_pop: f32,
    /// Siri morph width + spring velocity (v13.3): orb <-> pill.
    island_w: f32,
    island_w_vel: f32,
    island_pop_vel: f32,
    /// Takeover drop-in (v17.1): 0 = orb above the top frame edge,
    /// big; springs to 1 at the final centre-top spot, shrinking
    /// past final size then growing back (lentur settle).
    island_drop: f32,
    island_drop_vel: f32,
    /// Status text crossfade state (v13.3).
    island_text: String,
    island_prev_text: String,
    island_text_t: f32,
    /// Brands seen recently + when, for the takeover SFX (v13.2).
    sfx_seen: Vec<(String, Instant)>,
    sfx_last: Option<Instant>,
    /// Edge aurora fade state (v13.1).
    edge_alpha: f32,
    /// Real typing session for the latest AI script write (v15.2).
    typing: Option<Typing>,
    /// Screenshot FX (v17): flash + thumbnail flight into the island.
    shot_fx: Option<ShotFx>,
    shot_seq: u64,
    /// Takeover wipe (v17): expanding AI-coloured mirror sweep.
    wipe: Option<Wipe>,
    /// Last painted island rect (wipe origin).
    island_rect: Option<Rect>,
    /// Screenshot slot opened at the pill's right end (v17.1): the
    /// thumbnail lands HERE, not over the avatar/text centre.
    island_slot: Option<Rect>,
    /// Jelly squash spring kicked when the thumbnail lands (v17).
    jelly: f32,
    jelly_vel: f32,
}

/// One AI screenshot being shown to the person (v17).
struct ShotFx {
    started: Instant,
    color: [u8; 3],
    /// Thumbnail pixels waiting for a texture (made in paint, where
    /// the egui context lives).
    pending: Option<egui::ColorImage>,
    tex: Option<egui::TextureHandle>,
    seq: u64,
    sfx_played: bool,
    jelly_done: bool,
}

/// Expanding mirror sweep when an AI takes control (v17).
struct Wipe {
    started: Instant,
    color: [u8; 3],
    color2: [u8; 3],
}

/// Real typing session for an AI `set_source` (v15.2): the final
/// source is written into the actual document + editor buffer a few
/// characters at a time, so the person watches it being typed in the
/// studio editor itself — no overlay. `expected` is the last partial
/// text we wrote; if the buffer no longer matches it, the person
/// edited and their text wins (the session just stops).
pub struct Typing {
    client: String,
    r: Ref,
    path: String,
    final_source: String,
    expected: String,
    shown_chars: usize,
    start_chars: usize,
    total_chars: usize,
    started: Instant,
    duration: f32,
    undo_mark: usize,
    /// Last partial-source write: typing writes are throttled (see
    /// mcp_typing_tick) so a large script is not re-cloned into the
    /// document every frame.
    last_write: Option<Instant>,
}

/// Stable colour per AI: the Syaa team keeps its colours (Muse royal
/// blue, Sume pink, Lina green), everyone else hashes into a palette.
pub fn color_for(name: &str) -> [u8; 3] {
    let n = name.to_lowercase();
    if n.contains("sume") {
        return [236, 72, 153];
    }
    if n.contains("lina") {
        return [34, 197, 94];
    }
    if n.contains("muse") {
        return [36, 71, 224];
    }
    if n.contains("claude") || n.contains("anthropic") {
        return [217, 119, 87];
    }
    if n.contains("gpt") || n.contains("chatgpt") || n.contains("openai") {
        return [16, 163, 127];
    }
    if n.contains("gemini") {
        return [66, 133, 244];
    }
    if n.contains("qwen") {
        return [124, 58, 237];
    }
    if n.contains("deepseek") {
        return [77, 107, 254];
    }
    const PALETTE: [[u8; 3]; 6] = [
        [249, 115, 22],
        [168, 85, 247],
        [20, 184, 166],
        [234, 179, 8],
        [239, 68, 68],
        [59, 130, 246],
    ];
    let mut h: u32 = 2166136261;
    for b in n.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    PALETTE[(h % PALETTE.len() as u32) as usize]
}

/// "Muse 1.0" -> "Muse"; keeps the label pill short.
fn display_name(name: &str) -> String {
    let first = name.split_whitespace().next().unwrap_or("AI");
    let mut s: String = first.chars().take(18).collect();
    if s.is_empty() {
        s = "AI".into();
    }
    s
}

/// Ellipsizes `text` to a MEASURED width (v16.3): char-count truncation
/// let wide glyphs / long instance names paint past the pill edge, and
/// the hard clip cut words mid-letter with no ellipsis.
fn ellipsize(painter: &egui::Painter, text: &str, font: FontId, max_w: f32) -> String {
    if max_w <= 8.0 {
        return String::new();
    }
    let full = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
    if full.size().x <= max_w {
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

impl Presence {
    fn cursor_mut(&mut self, client: &str, spawn: Pos2) -> &mut AiCursor {
        if let Some(i) = self.cursors.iter().position(|c| c.name == client) {
            return &mut self.cursors[i];
        }
        self.cursors.push(AiCursor {
            name: client.to_string(),
            display: display_name(client),
            color: color_for(client),
            pos: None,
            target: spawn,
            label: String::new(),
            tool: String::new(),
            last: Instant::now(),
            click_at: None,
            pending_clicks: VecDeque::new(),
            trail: VecDeque::new(),
        });
        self.cursors.last_mut().unwrap()
    }

    /// Moves (or spawns) a client's cursor toward `target`.
    pub fn note(&mut self, client: &str, tool: &str, label: String, target: Pos2, click: bool) {
        let c = self.cursor_mut(client, target);
        c.target = target;
        c.tool = tool.to_string();
        c.label = label;
        c.last = Instant::now();
        if click {
            c.click_at = Some((Instant::now(), target));
        }
    }

    /// Queues scheduled clicks at their exact points/times (send_input):
    /// the cursor targets each in turn and ripples only when it lands.
    pub fn note_clicks(&mut self, client: &str, tool: &str, label: String, clicks: Vec<(f32, Pos2)>) {
        self.note_touches(client, tool, label, clicks.into_iter().map(|(at, pos)| (at, pos, true)).collect());
    }

    /// Scheduled touches (send_input touch steps): the cursor sticks to
    /// the exact finger point (analog knob while dragging); ripple only
    /// where `ripple` is set (tap / jump / touch start).
    pub fn note_touches(&mut self, client: &str, tool: &str, label: String, clicks: Vec<(f32, Pos2, bool)>) {
        let Some(&(_, first, _)) = clicks.first() else { return };
        let c = self.cursor_mut(client, first);
        c.tool = tool.to_string();
        c.label = label;
        c.last = Instant::now();
        c.target = first;
        let now = Instant::now();
        c.pending_clicks = clicks
            .into_iter()
            .map(|(at, pos, ripple)| (now + Duration::from_secs_f32(at.max(0.0)), pos, ripple))
            .collect();
    }

    pub fn follow_to(&mut self, world: glam::Vec3) {
        self.follow_world = Some(world);
        self.follow_until = Some(Instant::now() + Duration::from_secs(6));
    }

    /// An AI screenshot just landed (v17): queue the flash + the
    /// thumbnail flight into the island. Purely visual; the tool
    /// result itself is untouched. A newer shot replaces the old
    /// flight cleanly (state reset, no stacking).
    pub fn note_screenshot(&mut self, client: &str, w: u32, h: u32, rgba: Vec<u8>) {
        if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
            return;
        }
        self.shot_seq += 1;
        self.shot_fx = Some(ShotFx {
            started: Instant::now(),
            color: color_for(client),
            pending: Some(egui::ColorImage::from_rgba_unmultiplied(
                [w as usize, h as usize],
                &rgba,
            )),
            tex: None,
            seq: self.shot_seq,
            sfx_played: false,
            jelly_done: false,
        });
    }
}

fn short_path(p: &str) -> String {
    let tail: Vec<&str> = p.rsplit('.').take(2).collect();
    let mut parts: Vec<&str> = tail.into_iter().rev().collect();
    if parts.first() == Some(&"game") {
        parts.remove(0);
    }
    parts.join(".")
}

impl crate::app::Editor {
    /// Feeds the presence registry for one allowed MCP call: where the
    /// client's cursor should glide, what its label says, and (when
    /// following) which instance to select / aim the camera at.
    pub(crate) fn mcp_presence_note(&mut self, ctx: &egui::Context, job: &Job) {
        if !self.mcp.settings.show_ai_cursor && !self.mcp.settings.follow_ai {
            return;
        }
        let screen = ctx.content_rect();
        let vp = if self.game.viewport_rect.is_positive() {
            self.game.viewport_rect
        } else {
            screen
        };
        let tool = job.tool.as_str();
        let a = &job.args;
        let arg = |k: &str| a.get(k).and_then(|v| v.as_str());
        let mut target = vp.center();
        let mut click = false;
        let mut label = tool.to_string();

        // Instance-targeting tools: project the instance into the viewport.
        let path = arg("path").or_else(|| arg("target")).or_else(|| arg("rig"));
        let create_path = if tool == "create_instance" {
            match (arg("parent"), arg("name")) {
                (Some(p), Some(n)) => Some(format!("{p}.{n}")),
                _ => None,
            }
        } else {
            None
        };
        let eff_path: Option<&str> = create_path.as_deref().or(path).or_else(|| arg("parent"));
        let mut resolved = None;
        if let Some(p) = eff_path {
            label = format!("{tool} · {}", short_path(p));
            if let Ok(r) = self.mcp_resolve(p) {
                resolved = Some(r);
                let class = self
                    .game
                    .doc
                    .dom
                    .get_by_ref(r)
                    .map(|i| i.class.clone())
                    .unwrap_or_default();
                if class.contains("Script") {
                    // Script work happens in the editor pane, left of centre.
                    target = Pos2::new(
                        screen.min.x + screen.width() * 0.34,
                        screen.min.y + screen.height() * 0.42,
                    );
                    if self.mcp.settings.follow_ai && matches!(tool, "set_source" | "create_instance") {
                        self.open_script.push(r);
                    }
                } else if let Some((lo, hi)) =
                    // Capped: the target may be Workspace in a huge place,
                    // and this runs twice per tool call on the UI thread.
                    crate::toolbox::insert::aabb_capped(&self.game.doc.dom, &[r], 6000)
                {
                    let centre = (lo + hi) * 0.5;
                    if let Some(p2) = self.game.cam.project(vp, centre) {
                        target = p2.clamp(screen.min, screen.max);
                    }
                    if self.mcp.settings.follow_ai {
                        self.mcp.presence.follow_to(centre);
                    }
                }
            }
        }

        match tool {
            "send_input" => {
                label = "send_input".into();
                // Exact click points, mirroring HarnessInput::inject:
                // p = vp.min + (x, y) * view_scale, or the held pointer
                // when the game locks the mouse to the centre.
                let view_scale = self.game.device.as_ref().map_or(1.0, |v| v.k);
                let held = self
                    .game
                    .lock_center_held()
                    .then(|| ctx.input(|i| i.pointer.latest_pos()).unwrap_or_else(|| vp.center()));
                let mut clicks: Vec<(f32, Pos2)> = Vec::new();
                let mut touches: Vec<(f32, Pos2, bool)> = Vec::new();
                if let Some(steps) = a.get("steps").and_then(|s| s.as_array()) {
                    for st in steps {
                        // Touch steps: cursor at the exact finger point,
                        // mirroring mcp_send_input's positions.
                        let xyv = |v: &serde_json::Value| -> Option<[f32; 2]> {
                            let a = v.as_array()?;
                            let v: Vec<f32> = a.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect();
                            match v[..] { [x, y] => Some([x, y]), _ => None }
                        };
                        let at0 = st.get("at").and_then(|t| t.as_f64()).unwrap_or(0.0).max(0.0) as f32;
                        let hold0 = st.get("hold").and_then(|t| t.as_f64()).unwrap_or(0.0).clamp(0.0, 30.0) as f32;
                        let [vw, vh] = self.game.script_view_size();
                        let [sl, stp, _, _] = self.game.active_native_safe_insets(self.game.viewport_rect);
                        let to_pos = |p: [f32; 2]| vp.min + Vec2::new(p[0], p[1]) * view_scale;
                        if let Some(av) = st.get("analog") {
                            if let Some([dx, dy]) = xyv(av) {
                                let mag = (dx * dx + dy * dy).sqrt();
                                let (dx, dy) = if mag > 1.0 { (dx / mag, dy / mag) } else { (dx, dy) };
                                let stick = self.mcp_touch_control_center(&["DynamicThumbstickFrame", "ThumbstickFrame", "TouchThumbstick"]).unwrap_or([84.0 + sl, vh - 84.0 + stp]);
                                let knob = [stick[0] + dx * 44.0, stick[1] - dy * 44.0];
                                let hold = if hold0 > 0.0 { hold0 } else { 0.5 };
                                touches.push((at0, to_pos(stick), true));
                                touches.push((at0 + 0.12, to_pos(knob), false));
                                touches.push((at0 + hold, to_pos(knob), false));
                                label = "analog".into();
                            }
                        } else if st.get("jump").and_then(|v| v.as_bool()).unwrap_or(false) {
                            let jump = self.mcp_touch_control_center(&["JumpButton"]).unwrap_or([vw - 60.0 + sl, vh - 76.0 + stp]);
                            touches.push((at0, to_pos(jump), true));
                            label = "lompat".into();
                        } else if let Some(tv) = st.get("touch").or_else(|| st.get("hold_touch")) {
                            if let Some(p) = xyv(tv) {
                                touches.push((at0, to_pos(p), true));
                                label = "sentuh".into();
                            }
                        } else if let Some(d) = st.get("drag").and_then(|v| v.as_array()) {
                            if d.len() == 2 {
                                if let (Some(from), Some(to)) = (xyv(&d[0]), xyv(&d[1])) {
                                    let hold = if hold0 > 0.0 { hold0 } else { 0.4 };
                                    touches.push((at0, to_pos(from), true));
                                    touches.push((at0 + hold.min(0.4), to_pos(to), false));
                                    label = "geser".into();
                                }
                            }
                        }
                        if let Some(xy) = st.get("click").and_then(|c| c.as_array()) {
                            let v: Vec<f32> = xy
                                .iter()
                                .filter_map(|x| x.as_f64().map(|f| f as f32))
                                .collect();
                            if let [x, y] = v[..] {
                                let at = st
                                    .get("at")
                                    .and_then(|t| t.as_f64())
                                    .unwrap_or(0.0)
                                    .max(0.0) as f32;
                                let pos = held.unwrap_or(vp.min + Vec2::new(x, y) * view_scale);
                                clicks.push((at, pos));
                                label = "klik".into();
                            }
                        } else if let Some(k) = st.get("key").and_then(|k| k.as_str()) {
                            label = format!("tombol {k}");
                        } else if st.get("type").is_some() {
                            label = "mengetik".into();
                        }
                    }
                }
                if !touches.is_empty() || !clicks.is_empty() {
                    touches.extend(clicks.into_iter().map(|(at, pos)| (at, pos, true)));
                    touches.sort_by(|a, b| a.0.total_cmp(&b.0));
                    self.mcp
                        .presence
                        .note_touches(&job.client, tool, label, touches);
                    ctx.request_repaint();
                    return;
                }
            }
            "ui_action" => {
                // Dispatched directly, no pointer click: point at the
                // action's real button rect when registered, else the
                // ribbon strip; no invented click ripple either way.
                let action = arg("action").unwrap_or("");
                target = [action.to_string(), format!("home.{action}"), format!("model.{action}"), format!("test.{action}")]
                    .iter()
                    .find_map(|k| self.ui_rects.get(k.as_str()).copied())
                    .map(|r| r.center())
                    .or_else(|| self.hud.ribbon_rect.map(|r| r.center()))
                    .unwrap_or(Pos2::new(screen.center().x, screen.min.y + 64.0));
                label = format!("ui_action · {}", arg("action").unwrap_or(""));
            }
            "set_camera" | "frame_shot" | "shot_path" => {
                target = vp.center();
                label = format!("{tool} · kamera");
            }
            "screenshot" | "record_view" | "inspect_pixel" => {
                target = vp.center() + Vec2::new(0.0, -40.0);
                label = tool.to_string();
            }
            "play" | "stop" => {
                target = self
                    .ui_rects
                    .get(if tool == "play" { "test.play" } else { "test.pause" })
                    .copied()
                    .map(|r| r.center())
                    .or_else(|| self.hud.ribbon_rect.map(|r| r.center()))
                    .unwrap_or(Pos2::new(screen.center().x - 120.0, screen.min.y + 64.0));
                label = tool.to_string();
            }
            "run_luau" => {
                target = vp.center() + Vec2::new(-60.0, 50.0);
                label = "run_luau".into();
            }
            "ai_cursor_move" => {
                if let Some(msg) = arg("label") {
                    label = msg.chars().take(48).collect();
                }
                if let Some(xy) = a.get("screen").and_then(|c| c.as_array()) {
                    let v: Vec<f32> = xy
                        .iter()
                        .filter_map(|x| x.as_f64().map(|f| f as f32))
                        .collect();
                    if let [x, y] = v[..] {
                        target = Pos2::new(
                            screen.min.x + x.clamp(0.0, 1.0) * screen.width(),
                            screen.min.y + y.clamp(0.0, 1.0) * screen.height(),
                        );
                    }
                }
                click = a.get("click").and_then(|c| c.as_bool()).unwrap_or(false);
            }
            _ => {}
        }

        // Following selects the instance the AI is changing (writes only,
        // plus an explicit cursor move), so Explorer/Properties track it.
        let write_tool = matches!(
            tool,
            "set_properties"
                | "set_source"
                | "create_instance"
                | "clone_instance"
                | "move_instance"
                | "ai_cursor_move"
        );
        if self.mcp.settings.follow_ai && write_tool {
            if let Some(r) = resolved {
                self.select(vec![r]);
            }
        }

        self.mcp
            .presence
            .note(&job.client, tool, label, target, click);
        ctx.request_repaint();
    }

    /// Paints every AI cursor and eases the follow camera. Called once per
    /// frame; the layer is non-interactive so the person always wins input.
    pub fn mcp_presence_paint(&mut self, ctx: &egui::Context) {
        // The person touching/pressing pauses following for a few seconds.
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.mcp.presence.follow_paused_until =
                Some(Instant::now() + Duration::from_secs(4));
        }
        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);

        // Follow camera: ease focus + look direction toward the AI's target.
        let following = self.mcp.settings.follow_ai
            && self
                .mcp
                .presence
                .follow_paused_until
                .is_none_or(|t| Instant::now() > t)
            && self
                .mcp
                .presence
                .follow_until
                .is_some_and(|t| Instant::now() < t);
        if following {
            if let Some(world) = self.mcp.presence.follow_world {
                let k = 1.0 - (-dt * 3.5).exp();
                let cam = &mut self.game.cam;
                cam.focus += (world - cam.focus) * k;
                let look = (cam.focus - cam.pos).normalize_or(glam::Vec3::NEG_Z);
                let want_yaw = (-look.x).atan2(-look.z);
                let want_pitch = look.y.clamp(-1.0, 1.0).asin();
                let mut dy = want_yaw - cam.yaw;
                while dy > std::f32::consts::PI {
                    dy -= std::f32::consts::TAU;
                }
                while dy < -std::f32::consts::PI {
                    dy += std::f32::consts::TAU;
                }
                cam.yaw += dy * k;
                cam.pitch += (want_pitch - cam.pitch) * k;
                ctx.request_repaint();
            }
        }

        self.mcp_typing_tick(ctx);
        if !self.mcp.settings.show_ai_cursor {
            return;
        }
        // Mode Ringan: edge smoke/glow + takeover wipe hide entirely
        // (their fns also gate, so a mid-session toggle stops cleanly).
        let lite = rustudio_core::rustudio_settings::lite_mode_active();
        if !lite {
            self.mcp_presence_edge_vfx(ctx, dt);
            self.mcp_presence_wipe(ctx);
        }
        // Jelly: when the thumbnail flight lands (~0.95 s in), kick
        // the island squash spring once (v17).
        {
            let p = &mut self.mcp.presence;
            if let Some(fx) = &mut p.shot_fx {
                if !fx.jelly_done && fx.started.elapsed().as_secs_f32() >= 0.95 {
                    fx.jelly_done = true;
                    p.jelly_vel += 3.2;
                }
            }
            // Underdamped squash spring, sub-stepped like the island.
            let steps = ((dt / (1.0 / 240.0)).ceil() as u32).clamp(1, 24);
            let hstep = dt / steps as f32;
            for _ in 0..steps {
                let accel = 140.0 * (0.0 - p.jelly) - 2.0 * 0.32 * 11.8 * p.jelly_vel;
                p.jelly_vel += accel * hstep;
                p.jelly += p.jelly_vel * hstep;
            }
            p.jelly = p.jelly.clamp(-0.16, 0.16);
        }
        self.mcp_presence_island(ctx, dt);
        self.mcp_presence_shot_fx(ctx);
        if self.mcp.presence.cursors.is_empty() {
            return;
        }
        let screen = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("syaa_ai_cursor_overlay"),
        ));
        let mut any_visible = false;
        for c in &mut self.mcp.presence.cursors {
            let age = c.last.elapsed().as_secs_f32();
            if age > 20.0 {
                continue;
            }
            any_visible = true;
            // Idle fade: full for 6 s, then ease down to a ghost.
            let alpha = if age < 6.0 {
                1.0
            } else {
                (1.0 - (age - 6.0) / 14.0).clamp(0.18, 1.0)
            };
            // Scheduled clicks land at their exact point and time.
            while c
                .pending_clicks
                .front()
                .is_some_and(|(at, _, _)| Instant::now() >= *at)
            {
                let (_, pos, ripple) = c.pending_clicks.pop_front().unwrap();
                c.target = pos;
                if ripple {
                    c.click_at = Some((Instant::now(), pos));
                }
                c.last = Instant::now();
            }
            if let Some(&(_, next, _)) = c.pending_clicks.front() {
                c.target = next;
            }
            let clicking = c
                .click_at
                .is_some_and(|(at, _)| at.elapsed().as_secs_f32() < 0.55)
                || !c.pending_clicks.is_empty();
            let pos = match c.pos {
                None => {
                    // Spawn offset so the glide is visible, except for a
                    // click: the tip must be on the point it clicks.
                    let start = if clicking {
                        c.target
                    } else {
                        (c.target + Vec2::new(-90.0, 70.0))
                            .clamp(screen.min + Vec2::splat(8.0), screen.max - Vec2::splat(8.0))
                    };
                    c.pos = Some(start);
                    start
                }
                Some(p) => {
                    // Glide; much faster toward a click so the tip is
                    // there when it lands, snapping the last point.
                    let rate = if clicking { 22.0 } else { 9.0 };
                    let k = 1.0 - (-dt * rate).exp();
                    let mut next = p + (c.target - p) * k;
                    if next.distance(c.target) < 1.2 {
                        next = c.target;
                    }
                    c.pos = Some(next);
                    next
                }
            };
            if lite {
                // Mode Ringan: no cursor trail at all.
                c.trail.clear();
            } else if c.trail.back().is_none_or(|t| t.distance(pos) > 3.0) {
                c.trail.push_back(pos);
                while c.trail.len() > 16 {
                    c.trail.pop_front();
                }
            }
            let [r, g, b] = c.color;
            let col = |a: f32| {
                Color32::from_rgba_unmultiplied(r, g, b, (255.0 * alpha * a) as u8)
            };
            // Trail.
            let n = c.trail.len();
            for (i, t) in c.trail.iter().enumerate() {
                let f = (i + 1) as f32 / n.max(1) as f32;
                painter.circle_filled(*t, 1.5 * f, col(0.18 * f));
            }
            // Click ripple.
            if let Some((at, click_pos)) = c.click_at {
                let t = at.elapsed().as_secs_f32();
                if t < 0.55 {
                    let rad = 3.0 + t * 24.0;
                    painter.circle_stroke(
                        click_pos,
                        rad,
                        Stroke::new(1.5, col((1.0 - t / 0.55) * 0.8)),
                    );
                }
            }
            // macOS-style arrow: white outline pass, coloured fill pass.
            let arrow = |s: f32| -> Vec<Pos2> {
                [
                    Vec2::new(0.0, 0.0),
                    Vec2::new(0.0, 19.0),
                    Vec2::new(5.2, 14.6),
                    Vec2::new(8.4, 21.5),
                    Vec2::new(11.4, 20.1),
                    Vec2::new(8.2, 13.4),
                    Vec2::new(14.5, 13.4),
                ]
                .iter()
                .map(|v| pos + *v * s * 0.72)
                .collect()
            };
            // Slim macOS arrow (~15pt tall, v15.4 smaller again):
            // soft shadow, thin white outline, coloured fill. Tip is
            // exactly `pos`; the label never shifts it.
            let shadow: Vec<Pos2> = arrow(0.88).iter().map(|q| *q + Vec2::new(0.8, 1.2)).collect();
            painter.add(egui::Shape::convex_polygon(
                shadow,
                Color32::from_rgba_unmultiplied(0, 0, 0, (70.0 * alpha) as u8),
                Stroke::NONE,
            ));
            painter.add(egui::Shape::convex_polygon(
                arrow(0.97),
                Color32::from_rgba_unmultiplied(255, 255, 255, (240.0 * alpha) as u8),
                Stroke::NONE,
            ));
            painter.add(egui::Shape::convex_polygon(
                arrow(0.84),
                col(1.0),
                Stroke::NONE,
            ));
            // Name + action pill beside the arrow. Measured ellipsis
            // (v16.3): the old 30-char cut had no ellipsis and a wide
            // name + label could make the pill wider than the screen.
            let pad = Vec2::new(5.0, 2.0);
            let (brand, _mono, _bc, _bc2) = brand_for(&c.name);
            let mini = avatar_texture(ctx, &brand);
            let mini_w = if mini.is_some() { 14.0 } else { 0.0 };
            let raw_text = if c.label.is_empty() {
                c.display.clone()
            } else {
                format!("{} · {}", c.display, c.label)
            };
            let max_text_w = (screen.width() - 24.0 - pad.x * 2.0 - mini_w).clamp(60.0, 250.0);
            let text = ellipsize(&painter, &raw_text, FontId::proportional(9.5), max_text_w);
            let galley = painter.layout_no_wrap(
                text,
                FontId::proportional(9.5),
                Color32::WHITE,
            );
            let mut pill_min = pos + Vec2::new(10.0, 9.0);
            let pill_size = Vec2::new(galley.size().x + pad.x * 2.0 + mini_w, (galley.size().y + pad.y * 2.0).max(16.0));
            pill_min.x = pill_min
                .x
                .min(screen.max.x - pill_size.x - 6.0)
                .max(screen.min.x + 4.0);
            pill_min.y = pill_min
                .y
                .min(screen.max.y - pill_size.y - 6.0)
                .max(screen.min.y + 4.0);
            let pill = Rect::from_min_size(pill_min, pill_size);
            painter.rect_filled(pill, CornerRadius::same(8), col(0.92));
            if let Some(tex) = &mini {
                let c0 = pill.min + Vec2::new(8.5, pill.height() * 0.5);
                painter.circle_filled(c0, 6.0, Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
                painter.image(tex.id(), Rect::from_center_size(c0, Vec2::splat(12.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            }
            painter.galley(
                pill.min + pad + Vec2::new(mini_w, (pill.height() - galley.size().y) * 0.5 - pad.y),
                galley,
                Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8),
            );
        }
        if any_visible {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn team_colours_are_stable() {
        assert_eq!(color_for("Muse 1.0"), [36, 71, 224]);
        assert_eq!(color_for("Sume"), [236, 72, 153]);
        assert_eq!(color_for("Lina"), [34, 197, 94]);
        assert_eq!(color_for("Gemini"), color_for("Gemini"));
        assert_eq!(display_name("Muse 1.0"), "Muse");
    }
}

/// Brand identity drawn in code (monogram + brand colours, no official
/// logo assets): (brand name, monogram, colour, aurora second colour).
pub fn brand_for(name: &str) -> (String, &'static str, [u8; 3], [u8; 3]) {
    let n = name.to_lowercase();
    let hit = |keys: &[&str]| keys.iter().any(|k| n.contains(k));
    if hit(&["sume"]) {
        ("Sume".into(), "S", [236, 72, 153], [168, 85, 247])
    } else if hit(&["lina"]) {
        ("Lina".into(), "L", [34, 197, 94], [20, 184, 166])
    } else if hit(&["muse"]) {
        ("Muse".into(), "M", [36, 71, 224], [96, 165, 250])
    } else if hit(&["claude", "anthropic"]) {
        ("Claude".into(), "C", [217, 119, 87], [251, 191, 36])
    } else if hit(&["chatgpt", "gpt", "openai"]) {
        ("GPT".into(), "G", [16, 163, 127], [45, 212, 191])
    } else if hit(&["gemini", "google"]) {
        ("Gemini".into(), "G", [66, 133, 244], [168, 85, 247])
    } else if hit(&["qwen"]) {
        ("Qwen".into(), "Q", [124, 58, 237], [236, 72, 153])
    } else if hit(&["deepseek"]) {
        ("DeepSeek".into(), "D", [77, 107, 254], [56, 189, 248])
    } else if hit(&["cursor"]) {
        ("Cursor".into(), "C", [55, 65, 81], [156, 163, 175])
    } else if hit(&["copilot"]) {
        ("Copilot".into(), "C", [59, 130, 246], [168, 85, 247])
    } else {
        let c = color_for(name);
        (display_name(name), "AI", c, [148, 163, 184])
    }
}

/// Bundled profile image per AI brand (v13.2, images supplied by syaa,
/// circular-cropped 256px PNGs in assets/ai/, snapshot-pushed as .b64
/// and materialized by tools/android/build-apk.sh). Sume/Lina and
/// unknown AIs keep the code-drawn monogram until images arrive.
pub fn avatar_asset(brand: &str) -> Option<&'static [u8]> {
    Some(match brand {
        "Qwen" => include_bytes!("../../assets/ai/qwen.png"),
        "DeepSeek" => include_bytes!("../../assets/ai/deepseek.png"),
        "GPT" => include_bytes!("../../assets/ai/chatgpt.png"),
        "Gemini" => include_bytes!("../../assets/ai/gemini.png"),
        "Muse" => include_bytes!("../../assets/ai/muse.png"),
        "Claude" => include_bytes!("../../assets/ai/claude.png"),
        _ => return None,
    })
}

/// Decoded avatar texture, cached in egui temp data per brand.
pub(crate) fn avatar_texture(ctx: &egui::Context, brand: &str) -> Option<egui::TextureHandle> {
    let bytes = avatar_asset(brand)?;
    let id = egui::Id::new(("syaa_ai_avatar", brand));
    if let Some(tex) = ctx.data_mut(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(tex);
    }
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let color = egui::ColorImage::from_rgba_unmultiplied([w, h], img.as_raw());
    let tex = ctx.load_texture(format!("syaa-ai-avatar-{brand}"), color, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

/// "Sringgg": soft Siri-like shimmer when an AI takes control (v13.2).
/// Procedural (sine sweep + staggered harmonics, 0.8 s, gentle volume)
/// through the existing rodio path, same pattern as christmas.rs.
/// Respects the system output/mute; failures are silent.
#[cfg(not(target_arch = "wasm32"))]
fn play_sring_sfx() {
    let _ = std::thread::Builder::new()
        .name("syaa-ai-sring".into())
        .spawn(|| {
            use std::num::NonZero;
            const RATE: u32 = 44100;
            let dur = 0.8f32;
            let n = (RATE as f32 * dur) as usize;
            let mut data = Vec::with_capacity(n * 2);
            // Sparkle notes (Hz, start s, gain): rising shimmer.
            let notes = [
                (880.0f32, 0.00f32, 0.50f32),
                (1318.5, 0.07, 0.42),
                (1760.0, 0.14, 0.36),
                (2637.0, 0.22, 0.24),
                (3520.0, 0.30, 0.14),
            ];
            let mut phase = 0.0f32;
            for i in 0..n {
                let t = i as f32 / RATE as f32;
                // Main sweep 660 -> 1320 Hz under the sparkle.
                let freq = 660.0 * (2.0f32).powf((t / dur).min(1.0));
                phase += std::f32::consts::TAU * freq / RATE as f32;
                let mut v = phase.sin() * 0.20;
                for (f, start, gain) in notes {
                    if t >= start {
                        let lt = t - start;
                        v += (std::f32::consts::TAU * f * lt).sin()
                            * gain
                            * (-lt * 7.0).exp();
                    }
                }
                let env = (t / 0.03).min(1.0) * (1.0 - t / dur).powf(1.6);
                let s = (v * env * 0.32).clamp(-1.0, 1.0);
                data.push(s);
                data.push(s);
            }
            let buf = rodio::buffer::SamplesBuffer::new(
                NonZero::new(2).unwrap(),
                NonZero::new(RATE).unwrap(),
                data,
            );
            let Ok(mut sink) = rodio::DeviceSinkBuilder::open_default_sink() else {
                return;
            };
            sink.log_on_drop(false);
            let player = rodio::Player::connect_new(sink.mixer());
            player.set_volume(0.55);
            player.append(buf);
            player.sleep_until_end();
        });
}

#[cfg(target_arch = "wasm32")]
fn play_sring_sfx() {}

/// Live status line for the island, ID/EN.
fn status_for(tool: &str, label: &str, id_lang: bool) -> String {
    let target = label.split(" · ").nth(1).unwrap_or("");
    let with = |id: &str, en: &str| {
        let base = if id_lang { id } else { en };
        if target.is_empty() {
            base.to_string()
        } else {
            format!("{base} {target}")
        }
    };
    match tool {
        "set_source" => with("Menulis script", "Writing script"),
        "create_instance" => with("Membuat", "Creating"),
        "set_properties" => with("Mengedit", "Editing"),
        "delete_instances" => with("Menghapus", "Deleting"),
        "clone_instance" => with("Menduplikat", "Duplicating"),
        "move_instance" => with("Memindah", "Moving"),
        "get_tree" | "get_properties" | "get_source" | "grep_scripts" | "list_scripts" => {
            with("Membaca", "Reading")
        }
        "run_luau" => with("Menjalankan Luau", "Running Luau"),
        "play" => with("Playtest", "Playtesting"),
        "stop" => with("Menghentikan Play", "Stopping Play"),
        "set_camera" | "frame_shot" | "shot_path" => {
            with("Menggerakkan kamera", "Moving camera")
        }
        "screenshot" | "record_view" => with("Mengambil screenshot", "Taking screenshot"),
        "send_input" => with("Mengendalikan input", "Driving input"),
        "ui_action" => with("Menjalankan aksi UI", "Running UI action"),
        "ai_cursor_move" => {
            if label.is_empty() || label == "ai_cursor_move" {
                with("Menunjuk", "Pointing")
            } else {
                label.to_string()
            }
        }
        "open_place" | "open_roblox_place" | "join_team_create" => {
            with("Membuka place", "Opening place")
        }
        "save_place" => with("Menyimpan place", "Saving place"),
        "session_info" => with("Melihat sesi", "Checking session"),
        other => other.to_string(),
    }
}

impl crate::app::Editor {
    /// AI takeover popup, Siri-style (v13.3): a small round orb
    /// (the AI's profile) springs in with a breathing aurora ring,
    /// then MORPHS wider into a glass pill — avatar stays round at
    /// the left inside the pill, name + live status fade/slide in
    /// once it is wide enough. Status changes crossfade while the
    /// width springs to the new size; idle shrinks back to the orb;
    /// gone shrinks + fades. One shape, interpolated every frame,
    /// lightly underdamped springs (v16.4, syaa: "pop up kaya
    /// lentur") so it overshoots a touch and settles elastically,
    /// never snapping or jittering.
    fn mcp_presence_island(&mut self, ctx: &egui::Context, dt: f32) {
        // Mode Ringan: popup sederhana -- fade polos, tanpa drop-in,
        // overshoot lentur, jelly, aurora, atau shadow berlapis.
        let lite = rustudio_core::rustudio_settings::lite_mode_active();
        let id_lang = rustudio_core::i18n::language_id() != "en";
        let screen = ctx.content_rect();
        let mut rows: Vec<(String, &'static str, [u8; 3], [u8; 3], String, f32)> = self
            .mcp
            .presence
            .cursors
            .iter()
            .filter(|c| c.last.elapsed().as_secs_f32() <= 20.0)
            .map(|c| {
                let (brand, mono, col, col2) = brand_for(&c.name);
                (
                    brand,
                    mono,
                    col,
                    col2,
                    status_for(&c.tool, &c.label, id_lang),
                    c.last.elapsed().as_secs_f32(),
                )
            })
            .collect();
        rows.sort_by(|a, b| a.5.partial_cmp(&b.5).unwrap_or(std::cmp::Ordering::Equal));
        let total = rows.len();

        // Takeover SFX: a brand that was absent >20 s and is now active
        // plays one soft shimmer as the orb appears; 10 s cooldown.
        {
            let p = &mut self.mcp.presence;
            let mut ring = false;
            let mut wipe_cols: Option<([u8; 3], [u8; 3])> = None;
            for r in &rows {
                let seen = p.sfx_seen.iter().find(|(b, _)| *b == r.0).map(|(_, t)| *t);
                if r.5 < 6.0 && seen.is_none_or(|t| t.elapsed().as_secs_f32() > 20.0) {
                    ring = true;
                    wipe_cols = Some((r.2, r.3));
                }
            }
            if let Some((c1, c2)) = wipe_cols {
                if self.mcp.settings.takeover_wipe
                    && !rustudio_core::rustudio_settings::lite_mode_active()
                {
                    p.wipe = Some(Wipe { started: Instant::now(), color: c1, color2: c2 });
                }
            }
            for r in &rows {
                if let Some(e) = p.sfx_seen.iter_mut().find(|(b, _)| *b == r.0) {
                    e.1 = Instant::now();
                } else {
                    p.sfx_seen.push((r.0.clone(), Instant::now()));
                }
            }
            p.sfx_seen.retain(|(_, t)| t.elapsed().as_secs_f32() < 60.0);
            if ring
                && self.mcp.settings.ai_sfx
                && p.sfx_last.is_none_or(|t| t.elapsed().as_secs_f32() > 10.0)
            {
                p.sfx_last = Some(Instant::now());
                play_sring_sfx();
            }
        }

        rows.truncate(4);
        // Active = pill with status; present-but-idle = orb only.
        let expanded = rows.iter().any(|r| r.5 < 6.0);
        let target_alpha = if total == 0 { 0.0 } else { 1.0 };
        // Lightly underdamped spring (zeta < 1): a small elastic
        // overshoot, then settle -- lentur, not cartoonish.
        // Sub-stepped at <=1/240 s so a dropped frame can never
        // make the morph jitter or blow up (explicit Euler at raw
        // dt did both); the overshoot is the spring's own, bounded
        // by zeta, identical at any frame rate.
        let spring = |x: &mut f32, v: &mut f32, target: f32, omega: f32, zeta: f32| {
            let zeta = if lite { 1.0 } else { zeta };
            let steps = ((dt / (1.0 / 240.0)).ceil() as u32).clamp(1, 24);
            let hstep = dt / steps as f32;
            for _ in 0..steps {
                let accel = omega * omega * (target - *x) - 2.0 * zeta * omega * *v;
                *v += accel * hstep;
                *x += *v * hstep;
            }
        };
        // Screenshot slot (v17.1): as the thumbnail flies in, the
        // pill widens to open a landing slot at its RIGHT end; the
        // thumbnail shrinks into that slot, then the slot closes.
        let slot_open = if self.mcp.settings.screenshot_fx && !lite {
            self.mcp
                .presence
                .shot_fx
                .as_ref()
                .map(|fx| {
                    let t = fx.started.elapsed().as_secs_f32();
                    let sm = |x: f32| { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
                    sm((t - 0.50) / 0.45) * (1.0 - sm((t - 1.15) / 0.35))
                })
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let slot_w = 58.0 * slot_open;
        let p = &mut self.mcp.presence;
        p.island_alpha += (target_alpha - p.island_alpha) * (1.0 - (-dt * 4.5).exp());
        // Pop: zeta 0.46 overshoots ~19% of the 0->1 travel, which
        // the 0.70..1.0 scale map turns into a ~1.06 peak scale at
        // ~330 ms, then one faint counter-swing and settle <1 s.
        // Fresh takeover: restart the drop-in from above the frame.
        if target_alpha > 0.0 && p.island_alpha < 0.02 && p.island_pop < 0.05 {
            p.island_drop = 0.0;
            p.island_drop_vel = 0.0;
            p.island_w = 0.0;
            p.island_w_vel = 0.0;
        }
        spring(&mut p.island_pop, &mut p.island_pop_vel, target_alpha, 10.5, 0.46);
        // Drop-in (v17.1): underdamped, so the orb falls past its
        // spot a touch and settles back up; scale maps 1.45 -> 1.0
        // with the overshoot dipping ~0.93 before final size.
        if lite {
            p.island_drop = 1.0;
            p.island_drop_vel = 0.0;
            p.island_pop = target_alpha;
            p.island_pop_vel = 0.0;
        } else if target_alpha > 0.0 {
            spring(&mut p.island_drop, &mut p.island_drop_vel, 1.0, 7.0, 0.52);
        }
        if p.island_alpha < 0.02 && target_alpha == 0.0 {
            p.island_pop = 0.0;
            p.island_pop_vel = 0.0;
            p.island_drop = 0.0;
            p.island_drop_vel = 0.0;
            p.island_w = 0.0;
            p.island_w_vel = 0.0;
            p.island_text.clear();
            p.island_prev_text.clear();
            return;
        }
        let alpha = p.island_alpha.clamp(0.0, 1.0);
        // Elastic scale-in straight from the pop spring: pop is
        // deliberately NOT clamped/smoothstepped, or the overshoot
        // (the lentur part) would be flattened away. The clamp is
        // only a safety rail for pathological dt.
        let drop = p.island_drop;
        let entering = target_alpha > 0.0 && (drop < 0.995 || p.island_drop_vel.abs() > 0.02);
        let scale = if lite {
            1.0
        } else if entering {
            (1.45 - 0.45 * drop).clamp(0.88, 1.50)
        } else {
            (0.70 + 0.30 * p.island_pop).clamp(0.55, 1.08)
        };
        ctx.request_repaint();

        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("syaa_ai_island"),
        ));
        let time = ctx.input(|i| i.time) as f32;
        let lead = rows.first().map(|r| r.2).unwrap_or([36, 71, 224]);
        let lead2 = rows.first().map(|r| r.3).unwrap_or([96, 165, 250]);
        let rgba = |c: [u8; 3], a: f32| {
            Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (255.0 * alpha * a) as u8)
        };
        // Floating overlay, truly centred horizontally (v16.1).
        // v17.1 (syaa, from his video): a touch smaller again and
        // higher -- full height 50 pt, avatar ~O43, 6 pt below the
        // ribbon/tab strip, still never covering Home/Model.
        const FULL_H: f32 = 50.0;
        let h = FULL_H * scale;
        let strip_bottom = ["tab.Home", "tab.Model", "tab.Avatar", "tab.UI", "tab.Script", "tab.Plugins"]
            .iter()
            .filter_map(|k| self.ui_rects.get(*k).copied())
            .filter(|r| r.width() > 1.0 && r.height() > 1.0 && r.min.y.is_finite())
            .map(|r| r.max.y)
            .fold(f32::MIN, f32::max);
        let ribbon_bottom = self.hud.ribbon_rect.map(|r| r.max.y).unwrap_or(f32::MIN);
        let top = strip_bottom
            .max(ribbon_bottom)
            .max(screen.min.y + 50.0)
            + 6.0;
        let cy_final = top + FULL_H * 0.5;
        // Drop-in travel: start fully above the top frame edge.
        let travel = cy_final - (screen.min.y - FULL_H * 0.95);
        let cy = cy_final - (1.0 - drop) * travel;
        let mut cx = screen.center().x;

        // Status text + crossfade bookkeeping.
        let (brand, status) = rows
            .first()
            .map(|r| (r.0.clone(), r.4.clone()))
            .unwrap_or_default();
        // Reserve room for the other AI orbs beside the pill so the
        // whole centred group stays on screen (v16.3).
        let others_reserve = rows.len().saturating_sub(1) as f32 * 42.0;
        let max_w = (screen.width() - 32.0 - others_reserve).clamp(150.0, 440.0);
        // Measured ellipsis (v16.3): the old 38-char cut still painted
        // past the pill on narrow screens / wide glyphs and was hard-
        // clipped mid-word. The "+n" suffix always survives.
        let suffix = if expanded && total > 1 {
            format!("  +{}", total - 1)
        } else {
            String::new()
        };
        let base = if expanded {
            format!("{brand} · {status}")
        } else {
            brand.clone()
        };
        let font = FontId::proportional(13.0);
        let suffix_w = painter
            .layout_no_wrap(suffix.clone(), font.clone(), Color32::WHITE)
            .size()
            .x;
        let mut text = format!(
            "{}{suffix}",
            ellipsize(&painter, &base, font.clone(), (max_w - FULL_H - 38.0 - suffix_w).max(40.0))
        );
        if text.trim().is_empty() {
            text = "AI".into();
        }
        let galley = painter.layout_no_wrap(text.clone(), font, Color32::WHITE);
        // Orb width = height; pill fits avatar + text + padding + slot.
        let target_w = if expanded {
            ((galley.size().x + FULL_H + 38.0).clamp(FULL_H + 110.0, max_w) + slot_w)
                .min((screen.width() - 24.0 - others_reserve).max(FULL_H + 110.0))
        } else {
            FULL_H + slot_w
        };
        let p = &mut self.mcp.presence;
        if p.island_text != text {
            // Rapid status changes mid-transition: the outgoing text
            // is already mostly faded, so start the new transition
            // part-way instead of popping it back to full opacity.
            let resume = if p.island_text_t < 1.0 { 0.35 } else { 0.0 };
            p.island_prev_text = std::mem::replace(&mut p.island_text, text.clone());
            p.island_text_t = resume;
        }
        p.island_text_t = (p.island_text_t + dt / 0.52).min(1.0);
        if p.island_w < 1.0 {
            p.island_w = FULL_H * 0.70;
        }
        // Width: zeta 0.66 overshoots ~6% of the travel -- orb->pill
        // stretches ~15 pt past the target and eases back, a status
        // change bounces only ~3 pt, idle shrink squashes a touch
        // under orb width before settling. Upper clamp leaves room
        // for that overshoot past max_w; lower clamp keeps the
        // squash from collapsing the avatar.
        spring(&mut p.island_w, &mut p.island_w_vel, target_w, 9.0, 0.66);
        let w = (p.island_w * scale).clamp(h * 0.72, max_w + 18.0);
        // Centre the whole group: extra AI orbs sit right of the
        // pill, so shift the pill left by half their width. cx
        // follows the spring width, so this stays smooth mid-morph.
        let others = rows.len().saturating_sub(1) as f32;
        if others > 0.0 {
            cx -= others * 42.0 * scale * 0.5;
        }
        let raw_t = p.island_text_t.clamp(0.0, 1.0);
        // Sequential crossfade (v17): old text fades/slides out
        // first, new text only fades in as the old is nearly gone,
        // so two full-opacity texts never stack (the old bug).
        let smooth = |x: f32| { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
        let prev_a = 1.0 - smooth(raw_t / 0.42);
        let new_a = smooth((raw_t - 0.34) / 0.66);
        let prev_text = p.island_prev_text.clone();
        // Text only once the pill is wide enough (Siri reveal),
        // smoothstepped so it fades in, never pops.
        let raw_reveal = ((w - h - 38.0) / 95.0).clamp(0.0, 1.0);
        let reveal = raw_reveal * raw_reveal * (3.0 - 2.0 * raw_reveal);
        // Jelly squash (v17): thumbnail landing stretches the pill
        // wide + short, then it wobbles back elastically.
        let jelly = if lite { 0.0 } else { self.mcp.presence.jelly };
        let pill = Rect::from_center_size(
            Pos2::new(cx, cy),
            Vec2::new(w * (1.0 + jelly), h * (1.0 - jelly * 0.72)),
        );
        self.mcp.presence.island_rect = Some(pill);
        let radius = CornerRadius::same((h * 0.5) as u8);

        // Glass body: shadow, theme glass, aurora wash, soft stroke.
        // Layered soft shadow: several faint rounded rects, no hard edge.
        let shadow_scale = scale;
        for (dy, a) in if lite { [(0.0, 0.0); 3] } else { [(10.0, 20.0), (7.0, 28.0), (4.0, 36.0)] } {
            let dy = dy * shadow_scale;
            painter.rect_filled(pill.translate(Vec2::new(0.0, dy)), radius, Color32::from_rgba_unmultiplied(0, 0, 0, (a * alpha) as u8));
        }
        let bg = rustudio_engine::theme::bg();
        // Near-solid body (was 232): the profile must read opaque.
        painter.rect_filled(pill, radius, Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), (248.0 * alpha) as u8));
        // Aurora wash as inset rounded strokes, NOT circles clipped by a
        // rectangle (the rect clip left sharp/spiky corners at the rim).
        let clip = painter.with_clip_rect(pill.shrink(3.0));
        for (i, c) in if lite { Vec::new() } else { vec![lead, lead2] }.into_iter().enumerate() {
            let fx = 0.5 + 0.40 * (time * 0.30 + i as f32 * 2.4).sin();
            let gx = pill.min.x + pill.width() * fx;
            for (inset, a) in [(14.0, 0.05), (9.0, 0.07), (4.0, 0.09)] {
                if inset >= h * 0.5 - 2.0 { continue; }
                let band = Rect::from_min_max(
                    Pos2::new((gx - h * 0.9).max(pill.min.x + inset), pill.min.y + inset),
                    Pos2::new((gx + h * 0.9).min(pill.max.x - inset), pill.max.y - inset),
                );
                if band.width() > 4.0 {
                    clip.rect_filled(band, CornerRadius::same(((h * 0.5 - inset).max(2.0)) as u8), rgba(c, a));
                }
            }
        }
        // Aurora glow travelling slowly around the rim.
        let per = 2.0 * (w + h);
        for (i, c) in if lite { Vec::new() } else { vec![lead, lead2] }.into_iter().enumerate() {
            let f = (time * 0.045 + i as f32 * 0.5) % 1.0;
            let mut d = f * per;
            let pos = if d < w {
                Pos2::new(pill.min.x + d, pill.min.y)
            } else if { d -= w; d < h } {
                Pos2::new(pill.max.x, pill.min.y + d)
            } else if { d -= h; d < w } {
                Pos2::new(pill.max.x - d, pill.max.y)
            } else {
                d -= w;
                Pos2::new(pill.min.x, pill.max.y - d)
            };
            // Small soft rim glow, pulled 3pt inside so it never spikes
            // past the rounded corners.
            let pos = Pos2::new(
                pos.x.clamp(pill.min.x + 3.0, pill.max.x - 3.0),
                pos.y.clamp(pill.min.y + 3.0, pill.max.y - 3.0),
            );
            painter.circle_filled(pos, (11.0 * scale).min(h * 0.34), rgba(c, 0.14));
            painter.circle_filled(pos, (5.5 * scale).min(h * 0.17), rgba(c, 0.22));
        }
        let pulse = if lite { 0.55 } else { 0.55 + 0.45 * (time * 2.2).sin() };
        painter.rect_stroke(pill, radius, Stroke::new(1.6, rgba(lead, 0.35 + 0.30 * pulse)), egui::StrokeKind::Inside);
        // Screenshot landing slot at the right end (v17.1).
        if slot_open > 0.02 {
            let slot = Rect::from_min_max(
                Pos2::new(pill.max.x - slot_w * scale + 6.0 * scale, pill.min.y + 7.0 * scale),
                Pos2::new(pill.max.x - 6.0 * scale, pill.max.y - 7.0 * scale),
            );
            self.mcp.presence.island_slot = Some(slot);
            painter.rect_filled(slot, CornerRadius::same(11), rgba(lead, 0.10 * slot_open));
            painter.rect_stroke(slot, CornerRadius::same(11), Stroke::new(1.2, rgba(lead, 0.38 * slot_open)), egui::StrokeKind::Inside);
        } else {
            self.mcp.presence.island_slot = None;
        }

        // Lead avatar: round, left inside the pill (centred as orb).
        // During the idle-shrink squash w < h briefly; size/centre
        // the avatar from the narrower dimension so it squashes
        // with the pill instead of poking out of it. At rest w >= h
        // and this is the usual ~O43.
        let orb_d = w.min(h);
        let av_r = (orb_d * 0.5 - 4.0).max(8.0);
        let av_c = Pos2::new(pill.min.x + orb_d * 0.5, cy);
        if let Some((brand0, mono, col, col2, _st, age)) = rows.first() {
            painter.circle_stroke(av_c, av_r + 2.5 + pulse * 1.8, Stroke::new(2.4, rgba(*col, 0.50 * pulse)));
            // Solid backing so the logo never looks washed out.
            painter.circle_filled(av_c, av_r + 1.2, Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            painter.circle_filled(av_c, av_r, Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), (255.0 * alpha) as u8));
            if let Some(tex) = avatar_texture(ctx, brand0) {
                painter.image(tex.id(), Rect::from_center_size(av_c, Vec2::splat(av_r * 2.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            } else {
                painter.circle_filled(av_c, av_r, rgba(*col, 1.0));
                painter.circle_filled(av_c + Vec2::new(av_r * 0.4, -av_r * 0.4), av_r * 0.55, rgba(*col2, 0.55));
                painter.text(av_c, egui::Align2::CENTER_CENTER, *mono, FontId::proportional(av_r * if mono.len() > 1 { 0.72 } else { 0.95 }), Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            }
            let dot_a = if *age < 6.0 { 0.65 + 0.35 * (time * 3.0).sin() } else { 0.35 };
            let dot = av_c + Vec2::new(av_r * 0.72, av_r * 0.72);
            painter.circle_filled(dot, 8.5 * scale, Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            painter.circle_filled(dot, 6.2 * scale, rgba([52, 199, 89], dot_a));
        }

        // Status text: crossfade old -> new, slide-in with reveal.
        if reveal > 0.01 {
            let text_col = rustudio_engine::theme::text();
            let tx = pill.min.x + h + 10.0 + (1.0 - reveal) * 14.0;
            let draw = |txt: &str, a: f32, dy: f32| {
                if a <= 0.01 || txt.is_empty() {
                    return;
                }
                // During the morph the pill is narrower than the final
                // text: ellipsize to the CURRENT width so glyphs never
                // paint past the rounded edge / hard-clip mid-word.
                let avail = (pill.max.x - slot_w * scale - tx - 14.0).max(0.0);
                let shown = ellipsize(&painter, txt, FontId::proportional(13.0), avail);
                let g = painter.layout_no_wrap(shown, FontId::proportional(13.0), Color32::WHITE);
                clip.galley(
                    Pos2::new(tx, cy - g.size().y * 0.5 + dy),
                    g,
                    Color32::from_rgba_unmultiplied(text_col.r(), text_col.g(), text_col.b(), (255.0 * alpha * reveal * a) as u8),
                );
            };
            draw(&prev_text, prev_a, -7.0 * (1.0 - prev_a));
            draw(&text, new_a, 7.0 * (1.0 - new_a));
        }

        // Other AIs: small orbs beside the pill, following its morph.
        for (i, (brand_i, mono, col, col2, _st, _age)) in rows.iter().enumerate().skip(1) {
            let r = 15.0 * scale;
            let centre = Pos2::new(
                pill.max.x + 10.0 * scale + r + (i - 1) as f32 * 42.0 * scale,
                cy,
            );
            painter.circle_stroke(centre, r + 2.5, Stroke::new(2.0, rgba(*col, 0.45 * pulse)));
            painter.circle_filled(centre, r + 1.2, Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            if let Some(tex) = avatar_texture(ctx, brand_i) {
                painter.image(tex.id(), Rect::from_center_size(centre, Vec2::splat(r * 2.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            } else {
                painter.circle_filled(centre, r, rgba(*col, 1.0));
                painter.circle_filled(centre + Vec2::new(r * 0.4, -r * 0.4), r * 0.55, rgba(*col2, 0.55));
                painter.text(centre, egui::Align2::CENTER_CENTER, *mono, FontId::proportional(r * if mono.len() > 1 { 0.72 } else { 0.95 }), Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            }
        }

        // Tap orb/pill to expand/collapse controls.
        let controls = expanded && self.mcp.presence.island_controls;
        let hit = pill.expand(4.0);
        let tap = egui::Area::new(egui::Id::new("syaa_ai_island_tap"))
            .order(egui::Order::Foreground)
            .fixed_pos(hit.min)
            .show(ctx, |ui| {
                ui.allocate_exact_size(hit.size(), egui::Sense::click()).1.clicked()
            })
            .inner;
        if tap {
            self.mcp.presence.island_controls = !self.mcp.presence.island_controls;
        }
        if controls {
            let follow = self.mcp.settings.follow_ai;
            let mut toggle = false;
            let mut stop = false;
            let btn_y = pill.max.y + 8.0;
            let area = Rect::from_min_size(Pos2::new(cx - 82.0, btn_y), Vec2::new(164.0, 26.0));
            egui::Area::new(egui::Id::new("syaa_ai_island_buttons"))
                .order(egui::Order::Foreground)
                .fixed_pos(area.min)
                .show(ctx, |ui| {
                    ui.allocate_exact_size(area.size(), egui::Sense::hover());
                    let follow_label = if id_lang {
                        if follow { "Ikuti AI: Nyala" } else { "Ikuti AI: Mati" }
                    } else if follow {
                        "Follow AI: On"
                    } else {
                        "Follow AI: Off"
                    };
                    let r1 = Rect::from_min_size(Pos2::new(cx - 82.0, btn_y), Vec2::new(104.0, 24.0));
                    if ui.put(r1, egui::Button::new(egui::RichText::new(follow_label).size(11.5)).corner_radius(11)).clicked() {
                        toggle = true;
                    }
                    let r2 = Rect::from_min_size(Pos2::new(cx + 28.0, btn_y), Vec2::new(54.0, 24.0));
                    if ui.put(r2, egui::Button::new(egui::RichText::new("Stop").size(11.5)).corner_radius(11)).clicked() {
                        stop = true;
                    }
                });
            if toggle {
                self.mcp.settings.follow_ai = !follow;
                self.mcp.save_settings();
            }
            if stop {
                self.mcp.presence.follow_world = None;
                self.mcp.presence.follow_paused_until =
                    Some(Instant::now() + Duration::from_secs(30));
            }
        }
    }
}

impl crate::app::Editor {
    /// Soft aurora/smoke around the screen edges while an AI is active
    /// (v13.1): a few dozen translucent blobs drifting along the border
    /// in the lead AI's colour, very faint, fading in/out. Cheap: no
    /// blur passes, bounded blob count, stops when no AI is present.
    fn mcp_presence_edge_vfx(&mut self, ctx: &egui::Context, dt: f32) {
        let lead = self
            .mcp
            .presence
            .cursors
            .iter()
            .filter(|c| c.last.elapsed().as_secs_f32() <= 20.0)
            .min_by_key(|c| c.last.elapsed())
            .map(|c| c.color);
        let target = if self.mcp.settings.edge_vfx
            && !rustudio_core::rustudio_settings::lite_mode_active()
            && lead.is_some()
        {
            1.0
        } else {
            0.0
        };
        let k = 1.0 - (-dt * 3.0).exp();
        let p = &mut self.mcp.presence;
        p.edge_alpha += (target - p.edge_alpha) * k;
        let alpha = p.edge_alpha;
        let Some(col) = lead else { return };
        if alpha < 0.02 {
            return;
        }
        ctx.request_repaint();
        let screen = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("syaa_ai_edge_vfx"),
        ));
        let time = ctx.input(|i| i.time) as f32;
        let rgba = |a: f32| {
            Color32::from_rgba_unmultiplied(col[0], col[1], col[2], (255.0 * alpha * a) as u8)
        };
        // Thin glowing border, breathing slowly.
        let breathe = 0.5 + 0.5 * (time * 1.4).sin();
        // Thin but clearly visible: a narrow glowing frame hugging the
        // edge (max ~10pt in), higher alpha than v13.1's faint wash.
        for (inset, width, a) in [(1.0, 2.5, 0.30), (4.0, 2.0, 0.19), (8.0, 1.5, 0.10)] {
            painter.rect_stroke(
                screen.shrink(inset),
                CornerRadius::same(18),
                Stroke::new(width, rgba(a * (0.7 + 0.3 * breathe))),
                egui::StrokeKind::Inside,
            );
        }
        // Smoke blobs drifting along the perimeter (bounded: 36, small
        // radius so the band stays thin and never fills the screen).
        let per = 2.0 * (screen.width() + screen.height());
        for i in 0..36 {
            let f = ((i as f32 / 36.0) + time * 0.012) % 1.0;
            let mut d = f * per;
            let pos = if d < screen.width() {
                Pos2::new(screen.min.x + d, screen.min.y)
            } else if {
                d -= screen.width();
                d < screen.height()
            } {
                Pos2::new(screen.max.x, screen.min.y + d)
            } else if {
                d -= screen.height();
                d < screen.width()
            } {
                Pos2::new(screen.max.x - d, screen.max.y)
            } else {
                d -= screen.width();
                Pos2::new(screen.min.x, screen.max.y - d)
            };
            let wob = (time * 0.9 + i as f32 * 1.7).sin();
            let rad = 17.0 + 7.0 * wob;
            // Concentric falloff, stronger alpha: thin band, real VFX.
            for (rr, aa) in [(1.0, 0.10), (0.66, 0.16), (0.38, 0.24)] {
                painter.circle_filled(pos, rad * rr, rgba(aa));
            }
        }
    }

    /// Starts a real typing session for an AI `set_source` (v15.2).
    /// The caller (exec.rs) has validated the script; we write the
    /// first slice immediately so the tab shows typing from frame one.
    pub(crate) fn mcp_typing_start(&mut self, r: Ref, path: String, source: String) {
        self.mcp_typing_finish();
        // Preserve any uncommitted manual edits in Source/undo before
        // the AI starts typing over the buffer.
        self.commit_script_buffer(r);
        let total_chars = source.chars().count();
        // Start from the common prefix with the current source, so an
        // edit types only what changed instead of clearing the script.
        let old = match self.game.doc.prop(r, "Source") {
            Some(Variant::String(s)) => s,
            _ => String::new(),
        };
        let prefix = old
            .chars()
            .zip(source.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let duration = ((total_chars - prefix) as f32 / 280.0).clamp(0.9, 4.5);
        let undo_mark = self.game.doc.undo_len();
        self.mcp.presence.typing = Some(Typing {
            client: self.mcp.presence.current_client.clone(),
            r,
            path,
            final_source: source,
            expected: String::new(),
            shown_chars: prefix,
            start_chars: prefix,
            total_chars,
            started: Instant::now(),
            duration,
            undo_mark,
            last_write: None,
        });
        self.mcp_typing_write(prefix);
    }

    /// Writes the partial source for `shown_chars` into the document
    /// and the open editor buffer, caret at the typing point.
    fn mcp_typing_write(&mut self, shown_chars: usize) {
        let Some(t) = &mut self.mcp.presence.typing else {
            return;
        };
        let partial: String = t.final_source.chars().take(shown_chars).collect();
        t.shown_chars = shown_chars;
        t.last_write = Some(Instant::now());
        t.expected = partial.clone();
        let r = t.r;
        self.game.doc.set_props(
            "Edit script (MCP)",
            vec![(r, rbx_dom_weak::ustr("Source"), Variant::String(partial.clone()))],
            Some(format!("source:{r:?}")),
        );
        if let Some(buf) = self.scripts.bufs.get_mut(&r) {
            buf.text = partial.clone();
            buf.synced_text = partial.clone();
            buf.checked = None;
            buf.autocomplete.dismiss();
            buf.edited = Instant::now();
            let line = partial.matches('\n').count();
            buf.last_cursor = (line + 1, partial.rsplit('\n').next().map_or(1, |l| l.chars().count() + 1));
            if buf.last_code_height > 0.0 {
                let row_h = crate::studio_settings::font_px("Studio", "Font") * 1.15;
                let y = (line as f32 * row_h - buf.last_code_height * 0.55).max(0.0);
                buf.pending_scroll_y = Some(y);
            }
        }
    }

    /// Ends the session right now with the exact final source and one
    /// undo unit. Safe to call when no session is running. Used by
    /// the next tool call, play, save, and a person touch/key.
    pub(crate) fn mcp_typing_finish(&mut self) {
        let Some(t) = self.mcp.presence.typing.take() else {
            return;
        };
        // If the person edited the buffer mid-typing, their text wins:
        // never overwrite it with the AI final source.
        let user_edited = self
            .scripts
            .bufs
            .get(&t.r)
            .is_some_and(|b| b.text != t.expected);
        if user_edited {
            // Their text wins and lands in Source, not just the buffer.
            self.commit_script_buffer(t.r);
            return;
        }
        self.mcp.presence.typing = Some(t);
        let total = self.mcp.presence.typing.as_ref().unwrap().total_chars;
        self.mcp_typing_write(total);
        let t = self.mcp.presence.typing.take().unwrap();
        self.game
            .doc
            .squash_undo_since(t.undo_mark, "Edit script (MCP)");
        self.mcp_flush_live_edits();
    }

    /// Per-frame typing progress (v15.2). Runs from the presence
    /// paint hook; writes real partial source, follows with caret,
    /// scroll and the AI cursor.
    fn mcp_typing_tick(&mut self, ctx: &egui::Context) {
        if !self.mcp.settings.typing_fx {
            self.mcp_typing_finish();
            return;
        }
        let Some(t) = &self.mcp.presence.typing else {
            return;
        };
        let elapsed = t.started.elapsed().as_secs_f32();
        // The person edited the buffer: stop, their text wins.
        let user_edited = self
            .scripts
            .bufs
            .get(&t.r)
            .is_some_and(|b| b.text != t.expected);
        if user_edited {
            let r = t.r;
            self.mcp.presence.typing = None;
            self.commit_script_buffer(r);
            return;
        }
        // Touch/key (without an edit landing first) skips to final.
        let user_took_over = elapsed > 0.25
            && ctx.input(|i| {
                i.pointer.any_pressed()
                    || i.events.iter().any(|e| {
                        matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_))
                    })
            });
        if user_took_over || elapsed >= t.duration {
            self.mcp_typing_finish();
            return;
        }
        ctx.request_repaint();
        let frac = (elapsed / t.duration).clamp(0.0, 1.0);
        let shown = (t.start_chars
            + ((t.total_chars - t.start_chars) as f32 * frac) as usize)
            .min(t.total_chars);
        // Throttle partial writes to ~20/s: each write clones the partial
        // source into the document + editor buffer, which for a large
        // script every frame (60/s) is real UI-thread work stacked on
        // Play. The caret/cursor below still update every frame, and
        // finish always writes the exact final source.
        let write_due = t
            .last_write
            .is_none_or(|at| at.elapsed() >= Duration::from_millis(50));
        if shown != t.shown_chars && write_due {
            self.mcp_typing_write(shown);
        }
        let Some(t) = &self.mcp.presence.typing else {
            return;
        };
        // Caret at the typing point in the real editor.
        let editor_id = egui::Id::new(("script_text", t.r));
        let mut st = egui::TextEdit::load_state(ctx, editor_id).unwrap_or_default();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(t.shown_chars),
        )));
        st.store(ctx, editor_id);
        // AI cursor follows the caret's screen position when known.
        let caret = self.scripts.bufs.get(&t.r).and_then(|b| b.caret_screen);
        let client = t.client.clone();
        let label = format!("mengetik · {}", t.path);
        if let Some(c) = self
            .mcp
            .presence
            .cursors
            .iter_mut()
            .find(|c| c.name == client)
        {
            if let Some(pos) = caret {
                c.target = pos;
            }
            c.label = label;
            c.last = Instant::now();
        }
    }
}

/// "Cekrek": camera shutter when an AI takes a screenshot (v17).
/// Procedural: two short filtered-noise clicks + a soft body thock,
/// through the same rodio path as the sringgg. Respects mute.
#[cfg(not(target_arch = "wasm32"))]
fn play_shutter_sfx() {
    let _ = std::thread::Builder::new()
        .name("syaa-ai-shutter".into())
        .spawn(|| {
            use std::num::NonZero;
            const RATE: u32 = 44100;
            let dur = 0.28f32;
            let n = (RATE as f32 * dur) as usize;
            let mut data = Vec::with_capacity(n * 2);
            let mut seed: u32 = 0x9e3779b9;
            let mut lp = 0.0f32;
            for i in 0..n {
                let t = i as f32 / RATE as f32;
                // Deterministic white noise, low-passed for a click.
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let white = ((seed >> 9) as f32 / 8_388_608.0) - 1.0;
                lp += (white - lp) * 0.55;
                let click = |at: f32, gain: f32| {
                    let lt = t - at;
                    if (0.0..0.05).contains(&lt) {
                        lp * gain * (-lt * 160.0).exp()
                    } else {
                        0.0
                    }
                };
                let thock = (std::f32::consts::TAU * 190.0 * t).sin()
                    * 0.35
                    * (-t * 55.0).exp();
                let v = click(0.0, 0.9) + click(0.085, 0.65) + thock;
                let s = (v * 0.5).clamp(-1.0, 1.0);
                data.push(s);
                data.push(s);
            }
            let buf = rodio::buffer::SamplesBuffer::new(
                NonZero::new(2).unwrap(),
                NonZero::new(RATE).unwrap(),
                data,
            );
            let Ok(mut sink) = rodio::DeviceSinkBuilder::open_default_sink() else {
                return;
            };
            sink.log_on_drop(false);
            let player = rodio::Player::connect_new(sink.mixer());
            player.set_volume(0.6);
            player.append(buf);
            player.sleep_until_end();
        });
}

#[cfg(target_arch = "wasm32")]
fn play_shutter_sfx() {}

impl crate::app::Editor {
    /// Takeover wipe (v17): an AI-coloured mirror sweep expanding
    /// from the island across the whole screen when an AI first
    /// takes control, then fading to leave only the edge glow.
    /// Polite alpha, ~0.95 s, never blocks input (foreground paint).
    fn mcp_presence_wipe(&mut self, ctx: &egui::Context) {
        if !self.mcp.settings.takeover_wipe
            || rustudio_core::rustudio_settings::lite_mode_active()
        {
            self.mcp.presence.wipe = None;
            return;
        }
        let Some(wipe) = &self.mcp.presence.wipe else { return };
        let t = wipe.started.elapsed().as_secs_f32();
        if t > 0.95 {
            self.mcp.presence.wipe = None;
            return;
        }
        let (col, col2) = (wipe.color, wipe.color2);
        ctx.request_repaint();
        let screen = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("syaa_ai_takeover_wipe"),
        ));
        let origin = self
            .mcp
            .presence
            .island_rect
            .map(|r| r.center())
            .unwrap_or(Pos2::new(screen.center().x, screen.min.y + 90.0));
        // Ease-out expansion to cover the farthest corner.
        let p = (t / 0.95).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - p).powi(3);
        let max_r = [
            screen.min,
            Pos2::new(screen.max.x, screen.min.y),
            Pos2::new(screen.min.x, screen.max.y),
            screen.max,
        ]
        .iter()
        .map(|c| c.distance(origin))
        .fold(0.0f32, f32::max);
        let radius = ease * max_r;
        let fade = (1.0 - p).powf(1.4);
        let rgba = |c: [u8; 3], a: f32| {
            Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (255.0 * a * fade) as u8)
        };
        // Mirror wash inside the expanding disc + bright rim bands.
        painter.circle_filled(origin, radius, rgba(col, 0.10));
        painter.circle_filled(origin, radius * 0.82, rgba(col2, 0.06));
        for (f, width, a, c) in [
            (1.0, 26.0, 0.16, col),
            (0.97, 10.0, 0.24, col2),
            (0.93, 4.0, 0.30, col),
        ] {
            painter.circle_stroke(origin, radius * f, Stroke::new(width, rgba(c, a)));
        }
        // Diagonal sheen sweeping with the rim (the "usap").
        let sheen_x = screen.min.x + ease * (screen.width() + 240.0) - 120.0;
        let clip = painter.with_clip_rect(screen);
        for (dx, width, a) in [(-46.0, 30.0, 0.05), (0.0, 16.0, 0.09), (34.0, 8.0, 0.12)] {
            clip.line_segment(
                [
                    Pos2::new(sheen_x + dx - screen.height() * 0.35, screen.max.y),
                    Pos2::new(sheen_x + dx + screen.height() * 0.35, screen.min.y),
                ],
                Stroke::new(width, rgba(col2, a)),
            );
        }
    }

    /// Screenshot FX (v17): white flash + shutter at capture, the
    /// thumbnail pops in bottom-right (rounded UICorner ~16, AI
    /// border), then flies into the island rotating pseudo-3D and
    /// shrinking, lands with the jelly squash, fades smooth.
    fn mcp_presence_shot_fx(&mut self, ctx: &egui::Context) {
        if !self.mcp.settings.screenshot_fx
            || rustudio_core::rustudio_settings::lite_mode_active()
        {
            self.mcp.presence.shot_fx = None;
            return;
        }
        let Some(fx) = &mut self.mcp.presence.shot_fx else { return };
        let t = fx.started.elapsed().as_secs_f32();
        if t > 1.55 {
            self.mcp.presence.shot_fx = None;
            return;
        }
        if !fx.sfx_played {
            fx.sfx_played = true;
            if self.mcp.settings.ai_sfx {
                play_shutter_sfx();
            }
        }
        if fx.tex.is_none() {
            if let Some(img) = fx.pending.take() {
                fx.tex = Some(ctx.load_texture(
                    format!("syaa-ai-shot-{}", fx.seq),
                    img,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        let (col, tex) = (fx.color, fx.tex.clone());
        ctx.request_repaint();
        let screen = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("syaa_ai_shot_fx"),
        ));
        // Flash: thin white blink, gone in 0.18 s.
        if t < 0.18 {
            let a = 0.32 * (1.0 - t / 0.18);
            painter.rect_filled(
                screen,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * a) as u8),
            );
        }
        let Some(tex) = tex else { return };
        // Flight path: bottom-right -> the slot at the pill's
        // RIGHT end (v17.1), never the avatar/text centre.
        let start = Pos2::new(screen.max.x - 138.0, screen.max.y - 96.0);
        let target = self
            .mcp
            .presence
            .island_slot
            .map(|r| r.center())
            .or_else(|| {
                self.mcp
                    .presence
                    .island_rect
                    .map(|r| Pos2::new(r.max.x - 29.0, r.center().y))
            })
            .unwrap_or(Pos2::new(screen.center().x + 90.0, screen.min.y + 84.0));
        let fly = ((t - 0.30) / 0.65).clamp(0.0, 1.0);
        let fe = fly * fly * (3.0 - 2.0 * fly);
        let ctrl = Pos2::new(
            (start.x + target.x) * 0.5 + 60.0,
            (start.y + target.y) * 0.5 - 90.0,
        );
        let pos = Pos2::new(
            (1.0 - fe) * (1.0 - fe) * start.x + 2.0 * (1.0 - fe) * fe * ctrl.x + fe * fe * target.x,
            (1.0 - fe) * (1.0 - fe) * start.y + 2.0 * (1.0 - fe) * fe * ctrl.y + fe * fe * target.y,
        );
        // Pop-in scale, then shrink into the island; fade at the end.
        let pop = ((t / 0.22).clamp(0.0, 1.0)).sqrt();
        // Shrinks to fit inside the right-end slot (~46x29).
        let size = Vec2::new(
            (224.0 + (46.0 - 224.0) * fe) * pop,
            (140.0 + (29.0 - 140.0) * fe) * pop,
        );
        // Fades inside the slot while the slot closes smooth.
        let alpha = if t > 1.05 {
            (1.0 - (t - 1.05) / 0.30).clamp(0.0, 1.0)
        } else {
            1.0
        };
        // Pseudo-3D: rotate around Y (foreshorten + perspective) and
        // a gentle Z tilt, strongest mid-flight.
        let spin = (fe * std::f32::consts::PI).sin();
        let rot_y = spin * 0.95;
        let rot_z = -0.16 * spin + 0.05 * (1.0 - fe);
        let (sin_z, cos_z) = rot_z.sin_cos();
        let project = |local: Vec2| -> Pos2 {
            // local in -0.5..0.5; rounded-corner radius ~16 pt at
            // full size, scaled with the thumbnail.
            let x = local.x * size.x;
            let y = local.y * size.y;
            let persp = 1.0 / (1.0 + (local.x * rot_y.sin()) * 0.55);
            let px = x * rot_y.cos() * persp;
            let py = (y + local.x * size.y * 0.22 * rot_y.sin()) * persp;
            Pos2::new(
                pos.x + px * cos_z - py * sin_z,
                pos.y + px * sin_z + py * cos_z,
            )
        };
        // Rounded-rect boundary (UICorner ~16): fan mesh with UVs
        // from local position, so the image clips to the corners.
        let radius = (16.0 * pop * (size.x / 224.0).max(0.24)).min(size.y * 0.5);
        let (hw, hh) = (size.x * 0.5, size.y * 0.5);
        let mut boundary: Vec<Vec2> = Vec::new();
        for (cx, cy, a0) in [
            (hw - radius, -hh + radius, -90.0f32),
            (hw - radius, hh - radius, 0.0),
            (-hw + radius, hh - radius, 90.0),
            (-hw + radius, -hh + radius, 180.0),
        ] {
            for i in 0..=6 {
                let a = (a0 + i as f32 * 15.0).to_radians();
                boundary.push(Vec2::new(
                    (cx + radius * a.cos()) / size.x,
                    (cy + radius * a.sin()) / size.y,
                ));
            }
        }
        // Soft shadow under the thumbnail.
        let shadow: Vec<Pos2> = boundary
            .iter()
            .map(|l| project(*l) + Vec2::new(0.0, 7.0 * pop))
            .collect();
        painter.add(egui::Shape::convex_polygon(
            shadow,
            Color32::from_rgba_unmultiplied(0, 0, 0, (70.0 * alpha) as u8),
            Stroke::NONE,
        ));
        let mut mesh = egui::Mesh::with_texture(tex.id());
        mesh.vertices.push(egui::epaint::Vertex {
            pos: project(Vec2::ZERO),
            uv: Pos2::new(0.5, 0.5),
            color: Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8),
        });
        for l in &boundary {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: project(*l),
                uv: Pos2::new(l.x + 0.5, l.y + 0.5),
                color: Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8),
            });
        }
        let n = boundary.len() as u32;
        for i in 0..n {
            let next = if i + 1 == n { 1 } else { i + 2 };
            mesh.indices.extend_from_slice(&[0, i + 1, next]);
        }
        painter.add(egui::Shape::mesh(mesh));
        // Fine AI-coloured border following the rounded corners.
        let mut border: Vec<Pos2> = boundary.iter().map(|l| project(*l)).collect();
        if let Some(first) = border.first().copied() {
            border.push(first);
        }
        painter.add(egui::Shape::line(
            border,
            Stroke::new(
                1.8,
                Color32::from_rgba_unmultiplied(col[0], col[1], col[2], (230.0 * alpha) as u8),
            ),
        ));
    }
}
