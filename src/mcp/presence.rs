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
    click_at: Option<Instant>,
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
    island_w: f32,
    island_h: f32,
    island_alpha: f32,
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
    if n.contains("claude") {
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
            c.click_at = Some(Instant::now());
        }
    }

    pub fn follow_to(&mut self, world: glam::Vec3) {
        self.follow_world = Some(world);
        self.follow_until = Some(Instant::now() + Duration::from_secs(6));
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
                    crate::toolbox::insert::aabb(&self.game.doc.dom, &[r])
                {
                    let centre = (lo + hi) * 0.5;
                    if let Some(p2) = self.game.cam.project(vp, centre) {
                        target = p2.clamp(vp.min + Vec2::splat(24.0), vp.max - Vec2::splat(24.0));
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
                if let Some(steps) = a.get("steps").and_then(|s| s.as_array()) {
                    for st in steps {
                        if let Some(xy) = st.get("click").and_then(|c| c.as_array()) {
                            let v: Vec<f32> = xy
                                .iter()
                                .filter_map(|x| x.as_f64().map(|f| f as f32))
                                .collect();
                            if let [x, y] = v[..] {
                                target = vp.min + Vec2::new(x, y);
                                click = true;
                                label = "klik".into();
                            }
                        } else if let Some(k) = st.get("key").and_then(|k| k.as_str()) {
                            label = format!("tombol {k}");
                        } else if st.get("type").is_some() {
                            label = "mengetik".into();
                        }
                    }
                }
            }
            "ui_action" => {
                target = Pos2::new(screen.center().x, screen.min.y + 64.0);
                click = true;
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
                target = Pos2::new(screen.center().x - 120.0, screen.min.y + 64.0);
                click = true;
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

        if !self.mcp.settings.show_ai_cursor {
            return;
        }
        self.mcp_presence_island(ctx, dt);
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
            let pos = match c.pos {
                None => {
                    // Spawn near the target, offset, so the glide is visible.
                    let start = (c.target + Vec2::new(-90.0, 70.0))
                        .clamp(screen.min + Vec2::splat(8.0), screen.max - Vec2::splat(8.0));
                    c.pos = Some(start);
                    start
                }
                Some(p) => {
                    // Spring-ish glide, never a teleport.
                    let k = 1.0 - (-dt * 9.0).exp();
                    let next = p + (c.target - p) * k;
                    c.pos = Some(next);
                    next
                }
            };
            if c.trail.back().is_none_or(|t| t.distance(pos) > 3.0) {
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
                painter.circle_filled(*t, 2.5 * f, col(0.28 * f));
            }
            // Click ripple.
            if let Some(at) = c.click_at {
                let t = at.elapsed().as_secs_f32();
                if t < 0.55 {
                    let rad = 6.0 + t * 46.0;
                    painter.circle_stroke(
                        pos,
                        rad,
                        Stroke::new(2.0, col((1.0 - t / 0.55) * 0.8)),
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
                .map(|v| pos + *v * s)
                .collect()
            };
            painter.add(egui::Shape::convex_polygon(
                arrow(1.18),
                Color32::from_rgba_unmultiplied(255, 255, 255, (235.0 * alpha) as u8),
                Stroke::NONE,
            ));
            painter.add(egui::Shape::convex_polygon(
                arrow(1.0),
                col(1.0),
                Stroke::NONE,
            ));
            // Name + action pill beside the arrow.
            let text = if c.label.is_empty() {
                c.display.clone()
            } else {
                format!("{} · {}", c.display, c.label)
            };
            let galley = painter.layout_no_wrap(
                text,
                FontId::proportional(12.0),
                Color32::WHITE,
            );
            let pad = Vec2::new(8.0, 4.0);
            let mut pill_min = pos + Vec2::new(16.0, 14.0);
            let pill_size = galley.size() + pad * 2.0;
            pill_min.x = pill_min.x.min(screen.max.x - pill_size.x - 6.0);
            pill_min.y = pill_min.y.min(screen.max.y - pill_size.y - 6.0);
            let pill = Rect::from_min_size(pill_min.max(screen.min + Vec2::splat(4.0)), pill_size);
            painter.rect_filled(pill, CornerRadius::same(9), col(0.92));
            painter.galley(
                pill.min + pad,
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
    } else if hit(&["claude"]) {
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
        "get_tree" | "get_properties" | "get_source" | "grep_scripts" => {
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
    /// Siri/Dynamic Island popup at the top centre: who is connected,
    /// their brand avatar, and what they are doing right now. Morphs
    /// small (idle) <-> wide (acting), glass, glow + aurora shimmer,
    /// fades out when no AI is present. Only its two small buttons take
    /// touches; the rest is paint.
    fn mcp_presence_island(&mut self, ctx: &egui::Context, dt: f32) {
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
        rows.truncate(4);
        let expanded = rows.iter().any(|r| r.5 < 6.0);
        let target_alpha = if total == 0 { 0.0 } else { 1.0 };
        let k = 1.0 - (-dt * 8.0).exp();
        let p = &mut self.mcp.presence;
        p.island_alpha += (target_alpha - p.island_alpha) * k;
        if p.island_alpha < 0.02 {
            return;
        }
        let max_w = (screen.width() - 24.0).clamp(200.0, 430.0);
        let target_w = if expanded { max_w } else { 196.0_f32.min(max_w) };
        let row_h = if expanded { 46.0 } else { 36.0 };
        let target_h = 14.0 + row_h * rows.len().max(1) as f32 + if expanded { 36.0 } else { 0.0 };
        if p.island_w < 1.0 {
            p.island_w = target_w * 0.6;
            p.island_h = target_h * 0.6;
        }
        p.island_w += (target_w - p.island_w) * k;
        p.island_h += (target_h - p.island_h) * k;
        let (w, h, alpha) = (p.island_w, p.island_h, p.island_alpha);
        ctx.request_repaint();

        let island = Rect::from_min_size(
            Pos2::new(screen.center().x - w * 0.5, screen.min.y + 46.0),
            Vec2::new(w, h),
        );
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
        // Glow pulse ring in the lead AI's colour.
        let pulse = 0.55 + 0.45 * (time * 2.4).sin();
        painter.rect_stroke(
            island.expand(2.5 + pulse * 2.0),
            CornerRadius::same(24),
            Stroke::new(2.0, rgba(lead, 0.35 * pulse)),
            egui::StrokeKind::Outside,
        );
        // Glass body following the active theme.
        let bg = rustudio_engine::theme::bg();
        painter.rect_filled(
            island,
            CornerRadius::same(22),
            Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), (225.0 * alpha) as u8),
        );
        // Aurora shimmer: two soft colour blobs drifting inside, clipped.
        let clip = painter.with_clip_rect(island);
        for (i, c) in [lead, lead2].into_iter().enumerate() {
            let fx = 0.5 + 0.38 * (time * 0.35 + i as f32 * 2.1).sin();
            clip.circle_filled(
                Pos2::new(island.min.x + island.width() * fx, island.center().y),
                island.height() * 0.9,
                rgba(c, 0.16),
            );
        }
        painter.rect_stroke(
            island,
            CornerRadius::same(22),
            Stroke::new(1.0, rgba(lead, 0.55)),
            egui::StrokeKind::Inside,
        );

        let text_col = rustudio_engine::theme::text();
        let dim_col = rustudio_engine::theme::text_dim();
        let fade = |c: Color32| {
            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (255.0 * alpha) as u8)
        };
        for (i, (brand, mono, col, col2, status, age)) in rows.iter().enumerate() {
            let y = island.min.y + 7.0 + row_h * i as f32;
            let centre = Pos2::new(island.min.x + 26.0, y + row_h * 0.5);
            // Brand avatar: two-tone disc + monogram (drawn, no logo asset).
            painter.circle_filled(centre, 15.0, rgba(*col, 1.0));
            painter.circle_filled(centre + Vec2::new(6.0, -6.0), 9.0, rgba(*col2, 0.55));
            painter.text(
                centre,
                egui::Align2::CENTER_CENTER,
                mono,
                FontId::proportional(13.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8),
            );
            // Live dot.
            let dot_a = if *age < 6.0 { 0.6 + 0.4 * (time * 3.0).sin() } else { 0.35 };
            painter.circle_filled(
                centre + Vec2::new(11.0, 11.0),
                3.5,
                rgba([52, 199, 89], dot_a),
            );
            painter.text(
                Pos2::new(island.min.x + 50.0, y + 5.0),
                egui::Align2::LEFT_TOP,
                brand,
                FontId::proportional(13.5),
                fade(text_col),
            );
            if expanded {
                let mut s: String = status.chars().take(44).collect();
                if total > 4 && i == 3 {
                    s = format!("{s}  (+{})", total - 4);
                }
                painter.text(
                    Pos2::new(island.min.x + 50.0, y + 23.0),
                    egui::Align2::LEFT_TOP,
                    s,
                    FontId::proportional(11.5),
                    fade(dim_col),
                );
            }
        }

        if expanded {
            // Small controls: follow toggle + Stop (pauses following only;
            // disconnect/revoke stays in the MCP panel, with its confirms).
            let follow = self.mcp.settings.follow_ai;
            let mut toggle = false;
            let mut stop = false;
            let btn_y = island.max.y - 32.0;
            egui::Area::new(egui::Id::new("syaa_ai_island_buttons"))
                .order(egui::Order::Foreground)
                .fixed_pos(island.min)
                .show(ctx, |ui| {
                    ui.allocate_exact_size(island.size(), egui::Sense::hover());
                    let follow_label = if id_lang {
                        if follow { "Ikuti AI: Nyala" } else { "Ikuti AI: Mati" }
                    } else if follow {
                        "Follow AI: On"
                    } else {
                        "Follow AI: Off"
                    };
                    let r1 = Rect::from_min_size(
                        Pos2::new(island.max.x - 196.0, btn_y),
                        Vec2::new(118.0, 26.0),
                    );
                    if ui
                        .put(r1, egui::Button::new(egui::RichText::new(follow_label).size(11.5)).corner_radius(9))
                        .clicked()
                    {
                        toggle = true;
                    }
                    let r2 = Rect::from_min_size(
                        Pos2::new(island.max.x - 70.0, btn_y),
                        Vec2::new(58.0, 26.0),
                    );
                    if ui
                        .put(r2, egui::Button::new(egui::RichText::new("Stop").size(11.5)).corner_radius(9))
                        .on_hover_text(if id_lang {
                            "Pause kamera mengikuti AI (tidak memutus koneksi)"
                        } else {
                            "Pause camera following (does not disconnect)"
                        })
                        .clicked()
                    {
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
