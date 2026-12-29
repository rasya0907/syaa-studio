//! Rustudio logo, bundled primitive artwork, and Tabler class glyphs.

use egui::{Painter, Rect, Sense, Vec2};

/// The same embedded artwork is used in the chrome and native window icon.
const LOGO_PNG: &[u8] = include_bytes!("../assets/icons/syaa-studio-256.png");
/// Compact 64x64 December logo variant (~8 KB) used for the corner logo and window icon.
const CHRISTMAS_LOGO_PNG: &[u8] = include_bytes!("../assets/icons/syaa-studio-256.png");

/// Menu logo: the SYAA HUB STUDIO artwork in a rounded navy tile, so it
/// never reads as a sharp black square on light or dark chrome.
pub fn paint_menu_logo(p: &Painter, badge: Rect) {
    let r = Rect::from_center_size(badge.center(), Vec2::splat(22.0));
    paint_logo(p, r);
}

/// SYAA HUB STUDIO wordmark banner (960x447, rounded alpha), Settings/hero.
const SYAA_HUB_BANNER_PNG: &[u8] = include_bytes!("../assets/icons/syaa-hub-banner.png");

/// Paints the Syaa Hub banner filling `width`, keeping its aspect ratio.
pub fn syaa_hub_banner(ui: &mut egui::Ui, width: f32) {
    let height = width * 600.0 / 960.0;
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let id = egui::Id::new("syaa-hub-banner");
    let texture = ui
        .ctx()
        .data_mut(|data| data.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let image = image::load_from_memory(SYAA_HUB_BANNER_PNG)
                .expect("embedded Syaa Hub banner")
                .to_rgba8();
            let color = egui::ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                &image.into_raw(),
            );
            let texture = ui.ctx().load_texture("syaa-hub-banner", color, egui::TextureOptions::LINEAR);
            ui.ctx().data_mut(|data| data.insert_temp(id, texture.clone()));
            texture
        });
    ui.painter().image(
        texture.id(),
        r,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

/// Paints the Syaa Hub banner cropped to fill `r` (center band of the
/// wordmark), for hero headers. Keeps the wordmark readable at wide aspects.
pub fn paint_syaa_hub_banner(p: &Painter, r: Rect) {
    let id = egui::Id::new("syaa-hub-banner");
    let texture = p
        .ctx()
        .data_mut(|data| data.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let image = image::load_from_memory(SYAA_HUB_BANNER_PNG)
                .expect("embedded Syaa Hub banner")
                .to_rgba8();
            let color = egui::ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                &image.into_raw(),
            );
            let texture = p.ctx().load_texture("syaa-hub-banner", color, egui::TextureOptions::LINEAR);
            p.ctx().data_mut(|data| data.insert_temp(id, texture.clone()));
            texture
        });
    // Cover-crop: banner aspect is 960x447; crop vertically to fill `r`.
    let src_aspect = 960.0 / 600.0;
    let dst_aspect = (r.width() / r.height().max(1.0)).max(0.1);
    let uv = if dst_aspect > src_aspect {
        let v_span = (src_aspect / dst_aspect).clamp(0.05, 1.0);
        let v_top = (1.0 - v_span) * 0.5;
        Rect::from_min_max(egui::pos2(0.0, v_top), egui::pos2(1.0, v_top + v_span))
    } else {
        let u_span = (dst_aspect / src_aspect).clamp(0.05, 1.0);
        let u_left = (1.0 - u_span) * 0.5;
        Rect::from_min_max(egui::pos2(u_left, 0.0), egui::pos2(u_left + u_span, 1.0))
    };
    p.image(texture.id(), r, uv, egui::Color32::WHITE);
}

pub fn paint_logo(p: &Painter, r: Rect) {
    // v10: the artwork itself is clipped to the rounded tile shape via a
    // triangulated rounded-rect mesh with UVs. Before, the square texture
    // was painted inside the rounded tile with only a rectangular clip, so
    // sharp black corners poked out of the curve on every surface.
    let radius = (r.width().min(r.height()) * 0.28).clamp(4.0, 24.0);
    p.rect_filled(r, radius, egui::Color32::BLACK);
    paint_logo_rounded(p, r, radius);
    p.rect_stroke(
        r,
        radius,
        egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(120, 160, 255, 90)),
        egui::StrokeKind::Inside,
    );
}

/// Paints the logo texture clipped to a rounded rect (fan triangulation of
/// the rounded perimeter, UV = position inside `r`).
fn paint_logo_rounded(p: &Painter, r: Rect, radius: f32) {
    let id = egui::Id::new("syaa-studio-app-icon");
    let texture = p
        .ctx()
        .data_mut(|data| data.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let rgba = logo_rgba(256);
            let side = ((rgba.len() / 4) as f64).sqrt() as usize;
            let image = egui::ColorImage::from_rgba_unmultiplied([side, side], &rgba);
            let texture = p.ctx().load_texture(
                "syaa-studio-app-icon",
                image,
                egui::TextureOptions::LINEAR,
            );
            p.ctx().data_mut(|data| data.insert_temp(id, texture.clone()));
            texture
        });
    let rad = radius.min(r.width() * 0.5).min(r.height() * 0.5);
    let corners = [
        (egui::pos2(r.max.x - rad, r.min.y + rad), -90.0f32),
        (egui::pos2(r.max.x - rad, r.max.y - rad), 0.0),
        (egui::pos2(r.min.x + rad, r.max.y - rad), 90.0),
        (egui::pos2(r.min.x + rad, r.min.y + rad), 180.0),
    ];
    let mut mesh = egui::epaint::Mesh::with_texture(texture.id());
    let uv = |pos: egui::Pos2| {
        egui::pos2(
            ((pos.x - r.min.x) / r.width().max(1.0)).clamp(0.0, 1.0),
            ((pos.y - r.min.y) / r.height().max(1.0)).clamp(0.0, 1.0),
        )
    };
    mesh.vertices.push(egui::epaint::Vertex {
        pos: r.center(),
        uv: uv(r.center()),
        color: egui::Color32::WHITE,
    });
    let steps = 6;
    for (center, start) in corners {
        for i in 0..=steps {
            let a = (start + 90.0 * i as f32 / steps as f32).to_radians();
            let pos = egui::pos2(center.x + rad * a.cos(), center.y + rad * a.sin());
            mesh.vertices.push(egui::epaint::Vertex {
                pos,
                uv: uv(pos),
                color: egui::Color32::WHITE,
            });
        }
    }
    let n = mesh.vertices.len() as u32;
    for i in 1..n {
        let next = if i + 1 < n { i + 1 } else { 1 };
        mesh.indices.extend_from_slice(&[0, i, next]);
    }
    p.add(egui::Shape::mesh(mesh));
}

#[allow(dead_code)]
fn paint_logo_texture(p: &Painter, r: Rect, name: &'static str, tint: egui::Color32, rgba: impl FnOnce() -> Vec<u8>) {
    let id = egui::Id::new(name);
    let texture = p
        .ctx()
        .data_mut(|data| data.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let rgba = rgba();
            let side = ((rgba.len() / 4) as f64).sqrt() as usize;
            let image = egui::ColorImage::from_rgba_unmultiplied([side, side], &rgba);
            let texture =
                p.ctx()
                    .load_texture(name, image, egui::TextureOptions::LINEAR);
            p.ctx()
                .data_mut(|data| data.insert_temp(id, texture.clone()));
            texture
        });
    p.image(
        texture.id(),
        r,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        tint,
    );
}

pub fn logo(ui: &mut egui::Ui, size: f32) {
    let festive = false;
    let sense = Sense::hover();
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), sense);
    paint_logo(ui.painter(), r);
    if festive {
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            crate::christmas::trigger(ui.ctx());
        }
    }
}

/// RGBA pixels of the logo for the window icon.
pub fn logo_rgba(size: u32) -> Vec<u8> {
    let bytes = if crate::christmas::is_active() { CHRISTMAS_LOGO_PNG } else { LOGO_PNG };
    let image = image::load_from_memory(bytes)
        .expect("embedded Syaa Studio icon must be a valid PNG")
        .to_rgba8();
    if image.width() == size && image.height() == size {
        return image.into_raw();
    }
    image::imageops::resize(&image, size, size, image::imageops::FilterType::Lanczos3).into_raw()
}

/// Monotonic visual revision bumped when the active Icon Pack changes.
#[inline]
pub fn rev() -> u64 {
    rustudio_engine::ti::icon_pack_rev()
}

/// Small icon for a class in the Explorer and dialogs: checks active Icon Pack
/// overrides first (bitmap PNG, sprite-sheet atlas cell, or glyph/color remap),
/// else bundled primitive artwork or its Tabler glyph in its family's colour.
pub fn paint_class_icon(p: &Painter, r: Rect, class: &str) {
    paint_instance_icon(p, r, class, None);
}

/// Paints an instance icon in Explorer, checking active Icon Pack overrides
/// first (including runtime Modern/Classic Studio icons) before falling back to
/// RusTudio's bundled primitive shape artwork and Tabler class glyphs.
pub fn paint_instance_icon(p: &Painter, r: Rect, class: &str, shape: Option<u32>) {
    paint_instance_icon_tinted(p, r, class, shape, None);
}

/// Instance-specific color, without changing class icon or Icon Pack state.
pub fn paint_instance_icon_tinted(
    p: &Painter,
    r: Rect,
    class: &str,
    shape: Option<u32>,
    tint: Option<egui::Color32>,
) {
    let icon = crate::addons::resolve_instance_icon(class, tint.is_some());
    paint_resolved_instance_icon(p, r, class, shape, tint, icon);
}

fn paint_resolved_instance_icon(
    p: &Painter,
    r: Rect,
    class: &str,
    shape: Option<u32>,
    tint: Option<egui::Color32>,
    icon: Option<crate::addons::ClassIconOverride>,
) {
    if let Some(ov) = icon {
        match ov {
            crate::addons::ClassIconOverride::Bitmap { rev, key, bytes } => {
                let painted = match tint {
                    Some(tint) => rustudio_engine::ti::paint_cached_bitmap_recolored(
                        p, r, "addon-class-icon", rev, &key, &bytes, tint,
                    ),
                    None => rustudio_engine::ti::paint_cached_bitmap(
                        p, r, "addon-class-icon", rev, &key, &bytes,
                    ),
                };
                if painted {
                    return;
                }
            }
            crate::addons::ClassIconOverride::AtlasCell { rev, key, bytes, index } => {
                if rustudio_engine::ti::paint_cached_atlas_cell_recolored(
                    p,
                    r,
                    "addon-class-atlas",
                    rev,
                    &key,
                    &bytes,
                    index,
                    tint,
                ) {
                    return;
                }
            }
            crate::addons::ClassIconOverride::Glyph { glyph, color } => {
                let (default_name, default_color) = crate::class_icons::icon_for(class);
                let name = glyph.as_deref().unwrap_or(default_name);
                let col = color.unwrap_or(default_color);
                rustudio_engine::ti::paint_with_instance_tint(p, r.expand(1.0), name, col, tint);
                return;
            }
        }
    }
    if paint_part_icon(p, r, class, shape) { return; }
    let (default_name, color) = crate::class_icons::icon_for(class);
    // Match Studio's Explorer: Folder icons with an IconTint fill solid with
    // the tint color instead of rendering as thin outlines.
    let name = if class == "Folder" && tint.is_some() && default_name == "folder" {
        "folder-filled"
    } else {
        default_name
    };
    rustudio_engine::ti::paint_with_instance_tint(p, r.expand(1.0), name, color, tint);
}

pub fn class_icon(ui: &mut egui::Ui, class: &str, size: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_class_icon(ui.painter(), r, class);
}

/// Shape-dependent Part artwork, also used for dedicated primitive classes.
pub fn paint_part_icon(p: &Painter, r: Rect, class: &str, shape: Option<u32>) -> bool {
    let Some((name, bytes)) = part_artwork(class, shape) else { return false; };
    let id = egui::Id::new(("primitive-icon", name));
    let texture = p.ctx().data_mut(|data| data.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let rgba = image::load_from_memory(bytes).expect("embedded primitive icon").to_rgba8();
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
            let texture = p.ctx().load_texture(name, image, egui::TextureOptions::LINEAR);
            p.ctx().data_mut(|data| data.insert_temp(id, texture.clone()));
            texture
        });
    p.image(texture.id(), r, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    true
}

fn part_artwork(class: &str, shape: Option<u32>) -> Option<(&'static str, &'static [u8])> {
    Some(match (class, shape) {
        ("WedgePart", _) | ("Part", Some(3)) => ("Wedge", include_bytes!("../assets/icons/parts/WedgePart.png")),
        ("CornerWedgePart", _) | ("Part", Some(4)) => ("CornerWedge", include_bytes!("../assets/icons/parts/CornerWedgePart.png")),
        ("TrussPart", _) => ("Truss", include_bytes!("../assets/icons/parts/TrussPart.png")),
        ("Part", Some(0)) => ("Sphere", include_bytes!("../assets/icons/parts/Sphere.png")),
        ("Part", Some(2)) => ("Cylinder", include_bytes!("../assets/icons/parts/Cylinder.png")),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::ClassIconOverride;
    use egui::Color32;
    use std::sync::Arc;

    #[test]
    fn folder_icon_tint_bitmap_and_atlas_share_mask_across_colors() {
        // Yellow artwork with a dark, partially transparent detail. The
        // neutral mask must allow blue without discarding the original alpha.
        let img = image::RgbaImage::from_fn(4, 2, |x, _| {
            if x == 2 { image::Rgba([60, 40, 10, 128]) }
            else { image::Rgba([255, 210, 80, 255]) }
        });
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let bytes: Arc<[u8]> = png.into();
        for atlas in [false, true] {
            let ctx = egui::Context::default();
            let icon = if atlas {
                ClassIconOverride::AtlasCell { rev: 1, key: "fixture".into(), bytes: bytes.clone(), index: 1 }
            } else {
                ClassIconOverride::Bitmap { rev: 1, key: "fixture".into(), bytes: bytes.clone() }
            };
            let mut previous_texture = None;
            for tint in [Color32::RED, Color32::BLUE, Color32::GREEN] {
                let mut frame = ctx.run_ui(Default::default(), |ui| {
                    let rect = Rect::from_min_size(egui::pos2(20.0, 20.0), Vec2::splat(16.0));
                    paint_resolved_instance_icon(ui.painter(), rect, "Folder", None, Some(tint), Some(icon.clone()));
                });
                let mesh = frame.shapes.iter().find_map(|s| match &s.shape {
                    egui::Shape::Mesh(m) if m.vertices.iter().all(|v| v.color == tint) => Some(m),
                    _ => None,
                }).expect("class artwork must use the instance tint");
                if let Some(previous) = previous_texture {
                    assert_eq!(mesh.texture_id, previous);
                    assert!(!frame.textures_delta.set.contains_key(&previous), "tint change uploaded a texture");
                } else {
                    let delta = frame.textures_delta.set[&mesh.texture_id].first().expect("initial mask upload");
                    let egui::ImageData::Color(img) = &delta.image;
                    assert_eq!(img.pixels[0], Color32::WHITE);
                    assert_eq!(img.pixels[2].a(), 128);
                    assert_eq!(img.pixels[2].r(), img.pixels[2].b());
                    previous_texture = Some(mesh.texture_id);
                }
                if atlas {
                    assert!(mesh.vertices.iter().all(|v| (0.5..=1.0).contains(&v.uv.x)));
                }
                frame.textures_delta.clear();
            }
            // Generic/unmodified folders still use the original artwork.
            let mut frame = ctx.run_ui(Default::default(), |ui| {
                let rect = Rect::from_min_size(egui::pos2(20.0, 20.0), Vec2::splat(16.0));
                paint_resolved_instance_icon(ui.painter(), rect, "Folder", None, None, Some(icon.clone()));
            });
            let original = frame.textures_delta.set.values().flatten().find(|delta| delta.image.size() == [4, 2]
                && matches!(&delta.image, egui::ImageData::Color(img) if img.pixels[0] == Color32::from_rgb(255, 210, 80)));
            assert!(original.is_some(), "untinted original artwork changed");
            frame.textures_delta.clear();
        }
    }
}
