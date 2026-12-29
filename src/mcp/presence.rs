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
    island_alpha: f32,
    /// Island controls row shown (tap the island to expand, v13.1).
    island_controls: bool,
    /// Pop-in spring progress 0..1 for the avatar popup (v13.2).
    island_pop: f32,
    /// Siri morph width + spring velocity (v13.3): orb <-> pill.
    island_w: f32,
    island_w_vel: f32,
    island_pop_vel: f32,
    /// Status text crossfade state (v13.3).
    island_text: String,
    island_prev_text: String,
    island_text_t: f32,
    /// Brands seen recently + when, for the takeover SFX (v13.2).
    sfx_seen: Vec<(String, Instant)>,
    sfx_last: Option<Instant>,
    /// Edge aurora fade state (v13.1).
    edge_alpha: f32,
    /// Live typing replay for the latest AI script write (v13.1).
    typing: Option<Typing>,
}

/// Visual-only replay of an AI `set_source`: the real Source is written
/// once by the tool exactly as before; this only paints the text
/// appearing character by character over the editor pane, so undo,
/// dirty state and the final bytes can never be corrupted by it.
pub struct Typing {
    client: String,
    path: String,
    source: String,
    color: [u8; 3],
    started: Instant,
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

        if tool == "set_source" && self.mcp.settings.typing_fx {
            if let Some(src) = arg("source") {
                self.mcp.presence.typing = Some(Typing {
                    client: job.client.clone(),
                    path: eff_path.map(short_path).unwrap_or_default(),
                    // Cap the replay copy; long scripts show progress.
                    source: src.chars().take(20000).collect(),
                    color: color_for(&job.client),
                    started: Instant::now(),
                });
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
        self.mcp_presence_edge_vfx(ctx, dt);
        self.mcp_presence_typing(ctx);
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
                painter.circle_filled(*t, 1.5 * f, col(0.18 * f));
            }
            // Click ripple.
            if let Some(at) = c.click_at {
                let t = at.elapsed().as_secs_f32();
                if t < 0.55 {
                    let rad = 4.0 + t * 30.0;
                    painter.circle_stroke(
                        pos,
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
                .map(|v| pos + *v * s)
                .collect()
            };
            // Slim macOS arrow (~19pt tall): soft shadow, thin white
            // outline pass, coloured fill pass (v13.1, was too big).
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
            // Name + action pill beside the arrow.
            let text = if c.label.is_empty() {
                c.display.clone()
            } else {
                let short: String = c.label.chars().take(30).collect();
                format!("{} · {}", c.display, short)
            };
            let galley = painter.layout_no_wrap(
                text,
                FontId::proportional(10.5),
                Color32::WHITE,
            );
            let pad = Vec2::new(6.0, 2.5);
            let (brand, _mono, _bc, _bc2) = brand_for(&c.name);
            let mini = avatar_texture(ctx, &brand);
            let mini_w = if mini.is_some() { 17.0 } else { 0.0 };
            let mut pill_min = pos + Vec2::new(13.0, 11.0);
            let pill_size = Vec2::new(galley.size().x + pad.x * 2.0 + mini_w, (galley.size().y + pad.y * 2.0).max(19.0));
            pill_min.x = pill_min.x.min(screen.max.x - pill_size.x - 6.0);
            pill_min.y = pill_min.y.min(screen.max.y - pill_size.y - 6.0);
            let pill = Rect::from_min_size(pill_min.max(screen.min + Vec2::splat(4.0)), pill_size);
            painter.rect_filled(pill, CornerRadius::same(9), col(0.92));
            if let Some(tex) = &mini {
                let c0 = pill.min + Vec2::new(10.5, pill.height() * 0.5);
                painter.circle_filled(c0, 7.5, Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
                painter.image(tex.id(), Rect::from_center_size(c0, Vec2::splat(15.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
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
fn avatar_texture(ctx: &egui::Context, brand: &str) -> Option<egui::TextureHandle> {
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
    /// AI takeover popup, Siri-style (v13.3): a small round orb
    /// (the AI's profile) springs in with a breathing aurora ring,
    /// then MORPHS wider into a glass pill — avatar stays round at
    /// the left inside the pill, name + live status fade/slide in
    /// once it is wide enough. Status changes crossfade while the
    /// width springs to the new size; idle shrinks back to the orb;
    /// gone shrinks + fades. One shape, interpolated every frame,
    /// critically-damped springs (~450 ms), no size/position jumps.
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

        // Takeover SFX: a brand that was absent >20 s and is now active
        // plays one soft shimmer as the orb appears; 10 s cooldown.
        {
            let p = &mut self.mcp.presence;
            let mut ring = false;
            for r in &rows {
                let seen = p.sfx_seen.iter().find(|(b, _)| *b == r.0).map(|(_, t)| *t);
                if r.5 < 6.0 && seen.is_none_or(|t| t.elapsed().as_secs_f32() > 20.0) {
                    ring = true;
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
        // Critically-damped spring step (no overshoot, ~450 ms settle).
        let spring = |x: &mut f32, v: &mut f32, target: f32, omega: f32| {
            let accel = omega * omega * (target - *x) - 2.0 * omega * *v;
            *v += accel * dt;
            *x += *v * dt;
        };
        let p = &mut self.mcp.presence;
        p.island_alpha += (target_alpha - p.island_alpha) * (1.0 - (-dt * 7.0).exp());
        spring(&mut p.island_pop, &mut p.island_pop_vel, target_alpha, 13.0);
        if p.island_alpha < 0.02 && target_alpha == 0.0 {
            p.island_pop = 0.0;
            p.island_pop_vel = 0.0;
            p.island_w = 0.0;
            p.island_w_vel = 0.0;
            p.island_text.clear();
            p.island_prev_text.clear();
            return;
        }
        let alpha = p.island_alpha.clamp(0.0, 1.0);
        // Gentle ease-out-back on the pop spring for the orb scale-in.
        let pop = p.island_pop.clamp(0.0, 1.05);
        let back = 1.0 + 1.4 * (pop - 1.0).powi(3) + 0.4 * (pop - 1.0).powi(2);
        let scale = (0.35 + 0.65 * back).clamp(0.1, 1.05);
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
        let cx = screen.center().x;
        let top = screen.min.y + 104.0;
        let h = 48.0 * scale;
        let cy = top + h * 0.5;

        // Status text + crossfade bookkeeping.
        let (brand, status) = rows
            .first()
            .map(|r| (r.0.clone(), r.4.clone()))
            .unwrap_or_default();
        let mut text = if expanded {
            let mut st: String = status.chars().take(38).collect();
            if total > 1 {
                st = format!("{st}  +{}", total - 1);
            }
            format!("{brand} · {st}")
        } else {
            brand.clone()
        };
        if text.is_empty() {
            text = "AI".into();
        }
        let galley = painter.layout_no_wrap(text.clone(), FontId::proportional(12.5), Color32::WHITE);
        let max_w = (screen.width() - 24.0).clamp(160.0, 380.0);
        // Orb width = height; pill fits avatar + text + padding.
        let target_w = if expanded {
            (galley.size().x + 78.0).clamp(150.0, max_w)
        } else {
            h
        };
        let p = &mut self.mcp.presence;
        if p.island_text != text {
            p.island_prev_text = std::mem::replace(&mut p.island_text, text.clone());
            p.island_text_t = 0.0;
        }
        p.island_text_t = (p.island_text_t + dt / 0.28).min(1.0);
        if p.island_w < 1.0 {
            p.island_w = h * 0.6;
        }
        spring(&mut p.island_w, &mut p.island_w_vel, target_w, 13.0);
        let w = p.island_w.clamp(h * 0.6, max_w);
        let text_t = p.island_text_t;
        let prev_text = p.island_prev_text.clone();
        // Text only once the pill is wide enough (Siri reveal).
        let reveal = ((w - h - 30.0) / 70.0).clamp(0.0, 1.0);
        let pill = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(w, h));
        let radius = CornerRadius::same((h * 0.5) as u8);

        // Glass body: shadow, theme glass, aurora wash, soft stroke.
        painter.rect_filled(pill.translate(Vec2::new(0.0, 4.0)), radius, Color32::from_rgba_unmultiplied(0, 0, 0, (55.0 * alpha) as u8));
        let bg = rustudio_engine::theme::bg();
        painter.rect_filled(pill, radius, Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), (232.0 * alpha) as u8));
        let clip = painter.with_clip_rect(pill);
        for (i, c) in [lead, lead2].into_iter().enumerate() {
            let fx = 0.5 + 0.40 * (time * 0.30 + i as f32 * 2.4).sin();
            clip.circle_filled(Pos2::new(pill.min.x + pill.width() * fx, cy), h * 0.85, rgba(c, 0.15));
        }
        // Aurora glow travelling slowly around the rim.
        let per = 2.0 * (w + h);
        for (i, c) in [lead, lead2].into_iter().enumerate() {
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
            painter.circle_filled(pos, 13.0 * scale, rgba(c, 0.20));
            painter.circle_filled(pos, 6.0 * scale, rgba(c, 0.28));
        }
        let pulse = 0.55 + 0.45 * (time * 2.2).sin();
        painter.rect_stroke(pill, radius, Stroke::new(1.2, rgba(lead, 0.35 + 0.30 * pulse)), egui::StrokeKind::Inside);

        // Lead avatar: round, left inside the pill (centred as orb).
        let av_r = 19.0 * scale;
        let av_c = Pos2::new(pill.min.x + h * 0.5, cy);
        if let Some((brand0, mono, col, col2, _st, age)) = rows.first() {
            painter.circle_stroke(av_c, av_r + 2.0 + pulse * 1.4, Stroke::new(1.8, rgba(*col, 0.50 * pulse)));
            painter.circle_filled(av_c, av_r + 1.2, Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            if let Some(tex) = avatar_texture(ctx, brand0) {
                painter.image(tex.id(), Rect::from_center_size(av_c, Vec2::splat(av_r * 2.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            } else {
                painter.circle_filled(av_c, av_r, rgba(*col, 1.0));
                painter.circle_filled(av_c + Vec2::new(av_r * 0.4, -av_r * 0.4), av_r * 0.55, rgba(*col2, 0.55));
                painter.text(av_c, egui::Align2::CENTER_CENTER, *mono, FontId::proportional(av_r * 0.95), Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            }
            let dot_a = if *age < 6.0 { 0.65 + 0.35 * (time * 3.0).sin() } else { 0.35 };
            let dot = av_c + Vec2::new(av_r * 0.72, av_r * 0.72);
            painter.circle_filled(dot, 5.0 * scale, Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            painter.circle_filled(dot, 3.8 * scale, rgba([52, 199, 89], dot_a));
        }

        // Status text: crossfade old -> new, slide-in with reveal.
        if reveal > 0.01 {
            let text_col = rustudio_engine::theme::text();
            let tx = pill.min.x + h + 6.0 + (1.0 - reveal) * 8.0;
            let draw = |txt: &str, a: f32, dy: f32| {
                if a <= 0.01 || txt.is_empty() {
                    return;
                }
                let g = painter.layout_no_wrap(txt.to_string(), FontId::proportional(12.5), Color32::WHITE);
                clip.galley(
                    Pos2::new(tx, cy - g.size().y * 0.5 + dy),
                    g,
                    Color32::from_rgba_unmultiplied(text_col.r(), text_col.g(), text_col.b(), (255.0 * alpha * reveal * a) as u8),
                );
            };
            draw(&prev_text, 1.0 - text_t, -4.0 * text_t);
            draw(&text, text_t, 4.0 * (1.0 - text_t));
        }

        // Other AIs: small orbs beside the pill, following its morph.
        for (i, (brand_i, mono, col, col2, _st, _age)) in rows.iter().enumerate().skip(1) {
            let side = if i % 2 == 1 { 1.0 } else { -1.0 };
            let step = ((i + 1) / 2) as f32;
            let r = 15.0 * scale;
            let centre = Pos2::new(cx + side * (w * 0.5 + 8.0 + r + (step - 1.0) * 38.0 * scale), cy);
            painter.circle_stroke(centre, r + 2.0, Stroke::new(1.6, rgba(*col, 0.45 * pulse)));
            painter.circle_filled(centre, r + 1.2, Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            if let Some(tex) = avatar_texture(ctx, brand_i) {
                painter.image(tex.id(), Rect::from_center_size(centre, Vec2::splat(r * 2.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
            } else {
                painter.circle_filled(centre, r, rgba(*col, 1.0));
                painter.circle_filled(centre + Vec2::new(r * 0.4, -r * 0.4), r * 0.55, rgba(*col2, 0.55));
                painter.text(centre, egui::Align2::CENTER_CENTER, *mono, FontId::proportional(r * 0.95), Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8));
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
        let target = if self.mcp.settings.edge_vfx && lead.is_some() {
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
        for inset in [1.0, 5.0, 11.0] {
            painter.rect_stroke(
                screen.shrink(inset),
                CornerRadius::same(18),
                Stroke::new(2.0, rgba(0.10 * (1.0 - inset / 14.0) * (0.6 + 0.4 * breathe))),
                egui::StrokeKind::Inside,
            );
        }
        // Smoke blobs drifting along the perimeter (bounded: 28).
        let per = 2.0 * (screen.width() + screen.height());
        for i in 0..28 {
            let f = ((i as f32 / 28.0) + time * 0.012) % 1.0;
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
            let rad = 46.0 + 26.0 * wob;
            // Concentric falloff reads as soft smoke without a blur pass.
            for (rr, aa) in [(1.0, 0.045), (0.66, 0.06), (0.38, 0.08)] {
                painter.circle_filled(pos, rad * rr, rgba(aa));
            }
        }
    }

    /// Live typing replay over the editor pane (v13.1). Visual only:
    /// the tool already wrote the exact Source once; this paints it
    /// appearing fast, line by line, with a blinking caret the AI
    /// cursor follows, auto-scrolling to the newest line. Any touch
    /// or key from the person cancels the replay instantly (the
    /// person's edit always wins; nothing here touches the buffer).
    fn mcp_presence_typing(&mut self, ctx: &egui::Context) {
        if !self.mcp.settings.typing_fx {
            self.mcp.presence.typing = None;
            return;
        }
        let Some(t) = &self.mcp.presence.typing else {
            return;
        };
        let total = t.source.chars().count().max(1);
        // Short scripts type out; long ones race with line progress.
        let dur = (total as f32 / 280.0).clamp(0.9, 4.5);
        let elapsed = t.started.elapsed().as_secs_f32();
        let user_took_over = elapsed > 0.35
            && ctx.input(|i| i.pointer.any_pressed() || !i.events.is_empty() && i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_))));
        if user_took_over || elapsed > dur + 0.7 {
            self.mcp.presence.typing = None;
            return;
        }
        ctx.request_repaint();
        let screen = ctx.content_rect();
        let frac = (elapsed / dur).clamp(0.0, 1.0);
        let shown = ((total as f32 * frac) as usize).min(total);
        let prefix: String = t.source.chars().take(shown).collect();
        let total_lines = t.source.lines().count().max(1);
        let shown_lines = prefix.lines().count().max(1);
        let (brand, _mono, col, _col2) = brand_for(&t.client);
        let card = Rect::from_min_max(
            Pos2::new(
                screen.min.x + screen.width() * 0.06,
                screen.min.y + screen.height() * 0.16,
            ),
            Pos2::new(
                screen.min.x + screen.width() * 0.64,
                screen.min.y + screen.height() * 0.82,
            ),
        );
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("syaa_ai_typing"),
        ));
        let fade = if elapsed > dur {
            1.0 - (elapsed - dur) / 0.7
        } else {
            1.0
        };
        let rgba = |c: [u8; 3], a: f32| {
            Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (255.0 * fade * a) as u8)
        };
        painter.rect_filled(
            card,
            CornerRadius::same(14),
            Color32::from_rgba_unmultiplied(16, 16, 22, (238.0 * fade) as u8),
        );
        painter.rect_stroke(
            card,
            CornerRadius::same(14),
            Stroke::new(1.2, rgba(col, 0.75)),
            egui::StrokeKind::Inside,
        );
        // Header: who is typing, which script, line progress.
        painter.circle_filled(card.min + Vec2::new(18.0, 18.0), 8.0, rgba(col, 1.0));
        painter.text(
            card.min + Vec2::new(32.0, 10.0),
            egui::Align2::LEFT_TOP,
            format!("{brand} · {}", t.path),
            FontId::proportional(12.0),
            Color32::from_rgba_unmultiplied(244, 234, 216, (255.0 * fade) as u8),
        );
        painter.text(
            Pos2::new(card.max.x - 12.0, card.min.y + 10.0),
            egui::Align2::RIGHT_TOP,
            format!("{shown_lines}/{total_lines}"),
            FontId::proportional(11.0),
            rgba(col, 0.95),
        );
        // Progress bar.
        let bar = Rect::from_min_size(
            Pos2::new(card.min.x + 12.0, card.min.y + 32.0),
            Vec2::new(card.width() - 24.0, 3.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), rgba(col, 0.25));
        painter.rect_filled(
            Rect::from_min_size(bar.min, Vec2::new(bar.width() * frac, 3.0)),
            CornerRadius::same(2),
            rgba(col, 0.95),
        );
        // Code, auto-scrolled: only the newest lines that fit.
        let line_h = 16.0;
        let code_top = card.min.y + 44.0;
        let max_lines = (((card.max.y - 12.0) - code_top) / line_h).floor().max(1.0) as usize;
        let lines: Vec<&str> = prefix.lines().collect();
        let start = lines.len().saturating_sub(max_lines);
        let clip = painter.with_clip_rect(card.shrink(6.0));
        let mut caret = Pos2::new(card.min.x + 52.0, code_top);
        for (i, line) in lines.iter().enumerate().skip(start) {
            let y = code_top + (i - start) as f32 * line_h;
            clip.text(
                Pos2::new(card.min.x + 14.0, y),
                egui::Align2::LEFT_TOP,
                format!("{}", i + 1),
                FontId::monospace(11.0),
                Color32::from_rgba_unmultiplied(120, 124, 140, (255.0 * fade) as u8),
            );
            let galley = clip.layout_no_wrap(
                line.to_string(),
                FontId::monospace(12.0),
                Color32::from_rgba_unmultiplied(230, 232, 240, (255.0 * fade) as u8),
            );
            let w = galley.size().x;
            clip.galley(
                Pos2::new(card.min.x + 52.0, y),
                galley,
                Color32::from_rgba_unmultiplied(230, 232, 240, (255.0 * fade) as u8),
            );
            caret = Pos2::new(card.min.x + 52.0 + w + 2.0, y);
        }
        // Blinking caret; the AI cursor glides after it.
        let time = ctx.input(|i| i.time) as f32;
        if (time * 2.2) % 1.0 < 0.65 {
            painter.rect_filled(
                Rect::from_min_size(caret, Vec2::new(2.0, 14.0)),
                CornerRadius::same(1),
                rgba(col, 1.0),
            );
        }
        let client = t.client.clone();
        if let Some(c) = self
            .mcp
            .presence
            .cursors
            .iter_mut()
            .find(|c| c.name == client)
        {
            c.target = caret + Vec2::new(4.0, 6.0);
        }
    }
}
