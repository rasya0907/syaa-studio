//! Popup update Syaa Studio: sekali per buka aplikasi (async, tidak
//! memblokir UI) cek `https://syaastudio.vercel.app/api/status` yang
//! membalas `{ version, minVersion, downloadUrl64, downloadUrl32, notes? }`.
//! Lebih lama dari `version` -> popup "Update tersedia" + Download + Nanti.
//! Di bawah `minVersion` -> wajib update, tanpa Nanti, tidak bisa ditutup.
//! Gagal cek/offline/respons aneh -> diam saja, jangan ganggu user.

use egui::RichText;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

const STATUS_URL: &str = "https://syaastudio.vercel.app/api/status";
/// Versi APK sendiri (versionName). Build Android menyuntiknya lewat
/// `SYAA_APP_VERSION` (tools/android/build-apk.sh); fallback = rilis kini.
const OWN_VERSION: &str = match option_env!("SYAA_APP_VERSION") {
    Some(v) => v,
    // Platform versions are separate ecosystems: Android 1.0.4, iOS 1.1.1.
    None => {
        if cfg!(target_os = "ios") {
            "1.1.1"
        } else {
            "1.0.4"
        }
    }
};

/// Patch terpasang di build ini. Server menaikkan `patch` untuk update
/// kecil walau versi sama; popup muncul bila patch server lebih tinggi.
const OWN_PATCH: u64 = 2;

#[derive(Clone)]
struct Offer {
    version: String,
    patch: u64,
    notes: Option<String>,
    download_url: String,
    mandatory: bool,
}

enum State {
    /// Cek lagi jalan di thread latar (sekali per buka aplikasi).
    Pending(Receiver<Option<Offer>>),
    Show(Offer),
    /// Sudah terbaru / gagal cek / user pilih Nanti: tidak tampil lagi
    /// selama sesi ini.
    Done,
}

pub struct UpdatePopup {
    state: State,
}

impl UpdatePopup {
    pub fn start() -> Self {
        // Popup ini khusus APK Android; build lain tidak ditawari APK.
        if !cfg!(target_os = "android") {
            return UpdatePopup { state: State::Done };
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("syaa update check".into())
            .spawn(move || {
                let _ = tx.send(check());
            })
            .is_ok();
        UpdatePopup {
            state: if spawned { State::Pending(rx) } else { State::Done },
        }
    }

    /// Gambar popup bila ada tawaran update. Panggil sekali per frame.
    pub fn show(&mut self, ctx: &egui::Context) {
        let polled = match &self.state {
            State::Pending(rx) => Some(rx.try_recv()),
            _ => None,
        };
        match polled {
            Some(Ok(Some(offer))) => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                if !offer.mandatory
                    && rustudio_core::rustudio_settings::syaa_update_snooze_until() > now
                {
                    self.state = State::Done;
                } else {
                    self.state = State::Show(offer);
                }
            }
            Some(Ok(None)) | Some(Err(TryRecvError::Disconnected)) => self.state = State::Done,
            Some(Err(TryRecvError::Empty)) => {
                // Hasil cek datang dari thread latar; bangunkan UI
                // berkala sampai selesai, tanpa memblokir frame.
                ctx.request_repaint_after(Duration::from_millis(500));
                return;
            }
            None => {}
        }
        let State::Show(offer) = &self.state else {
            return;
        };
        let offer = offer.clone();
        let mut download = false;
        let mut later = false;
        // Liquid Glass: kaca navy transparan, border pale tipis, radius
        // besar, bayangan lembut (palet web syaastudio.vercel.app).
        // Mode Ringan: solid navy, no glass translucency / blurred shadow.
        let lite = rustudio_core::rustudio_settings::lite_mode_active();
        let glass = egui::Frame::new()
            .fill(if lite {
                egui::Color32::from_rgb(10, 32, 74)
            } else {
                egui::Color32::from_rgba_unmultiplied(10, 32, 74, 235)
            })
            .stroke(egui::Stroke::new(
                1.0,
                egui::Color32::from_rgba_unmultiplied(166, 201, 228, 90),
            ))
            .corner_radius(24)
            .shadow(if lite {
                egui::Shadow::NONE
            } else {
                egui::Shadow {
                    offset: [0, 10],
                    blur: 32,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(140),
                }
            })
            .inner_margin(egui::Margin::symmetric(22, 20));
        // Modal menahan klik ke UI di belakangnya. Klik backdrop / Esc
        // sengaja diabaikan: yang wajib tidak bisa ditutup, yang biasa
        // ditutup lewat tombol Nanti saja.
        egui::Modal::new(egui::Id::new("syaa_update_popup"))
            .frame(glass)
            .backdrop_color(egui::Color32::from_black_alpha(120))
            .show(ctx, |ui| {
                let width = (ctx.content_rect().width() - 48.0).clamp(280.0, 400.0);
                ui.set_width(width);
                ui.vertical_centered(|ui| {
                    crate::icons::logo(ui, 56.0);
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("Update tersedia")
                            .size(20.0)
                            .strong()
                            .color(egui::Color32::from_rgb(220, 239, 252)),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "Syaa Studio {} patch {} sudah rilis. Kamu pakai versi {} patch {}.",
                            offer.version, offer.patch, OWN_VERSION, OWN_PATCH
                        ))
                        .size(13.0)
                        .color(egui::Color32::from_rgba_unmultiplied(220, 239, 252, 190)),
                    );
                    if let Some(notes) = offer.notes.as_deref().filter(|s| !s.trim().is_empty()) {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(notes.trim())
                                .size(12.5)
                                .color(egui::Color32::from_rgba_unmultiplied(166, 201, 228, 230)),
                        );
                    }
                    if offer.mandatory {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                "Versi ini sudah terlalu lama dan wajib update supaya tetap bisa dipakai.",
                            )
                            .size(12.5)
                            .color(egui::Color32::from_rgb(255, 205, 130)),
                        );
                    }
                    ui.add_space(16.0);
                    let dl = egui::Button::new(
                        RichText::new("Download update")
                            .size(14.0)
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(egui::Color32::from_rgb(26, 63, 117))
                    .stroke(egui::Stroke::new(
                        1.0,
                        egui::Color32::from_rgba_unmultiplied(220, 239, 252, 120),
                    ))
                    .corner_radius(16)
                    .min_size(egui::vec2(width, 48.0));
                    if ui.add(dl).clicked() {
                        download = true;
                    }
                    if !offer.mandatory {
                        ui.add_space(8.0);
                        let nanti = egui::Button::new(
                            RichText::new("Nanti")
                                .size(13.5)
                                .color(egui::Color32::from_rgb(220, 239, 252)),
                        )
                        .fill(egui::Color32::from_rgba_unmultiplied(220, 239, 252, 26))
                        .stroke(egui::Stroke::new(
                            1.0,
                            egui::Color32::from_rgba_unmultiplied(166, 201, 228, 70),
                        ))
                        .corner_radius(16)
                        .min_size(egui::vec2(width, 44.0));
                        if ui.add(nanti).clicked() {
                            later = true;
                        }
                    }
                });
            });
        if download {
            // Buka browser ke file APK sesuai ABI; popup tetap tampil
            // (terutama yang wajib) sampai user benar-benar update.
            crate::android_bridge::open_url(&offer.download_url);
            if !offer.mandatory {
                self.state = State::Done;
            }
        } else if later && !offer.mandatory {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            rustudio_core::rustudio_settings::set_syaa_update_snooze_until(now + 86_400);
            self.state = State::Done;
        }
    }
}

/// Cek server di thread latar. Semua kegagalan = `None` (diam saja).
fn check() -> Option<Offer> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .http_status_as_error(false)
        .user_agent(concat!("SyaaStudio/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent();
    let mut resp = agent.get(STATUS_URL).call().ok()?;
    if resp.status().as_u16() != 200 {
        return None;
    }
    let text = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .ok()?;
    let feed: serde_json::Value = serde_json::from_str(&text).ok()?;
    offer_from(&feed, OWN_VERSION, OWN_PATCH, is_64bit())
}

/// Keputusan murni dari respons `/api/status` (bisa dites tanpa jaringan).
fn offer_from(feed: &serde_json::Value, own: &str, own_patch: u64, is64: bool) -> Option<Offer> {
    let latest = feed["version"].as_str()?.trim().trim_start_matches('v');
    let own_v = parse_version(own)?;
    let latest_v = parse_version(latest)?;
    let min_v = feed["minVersion"]
        .as_str()
        .and_then(parse_version)
        .unwrap_or([0, 0, 0, 0]);
    let server_patch = feed["patch"].as_u64().unwrap_or(0);
    let patch_wajib = feed["patchWajib"].as_bool().unwrap_or(false);
    let newer_version = latest_v > own_v;
    let newer_patch = latest_v == own_v && server_patch > own_patch;
    let mandatory = own_v < min_v || (newer_patch && patch_wajib);
    if !mandatory && !newer_version && !newer_patch {
        return None;
    }
    let url = if is64 {
        feed["downloadUrl64"].as_str()
    } else {
        feed["downloadUrl32"].as_str()
    }?
    .trim();
    // Hanya https: jangan pernah buka skema aneh dari respons server.
    if !url.starts_with("https://") {
        return None;
    }
    let notes = ["notes", "catatan", "message"]
        .iter()
        .find_map(|k| feed[*k].as_str())
        .map(|s| s.chars().take(300).collect());
    Some(Offer {
        version: latest.to_string(),
        patch: server_patch,
        notes,
        download_url: url.to_string(),
        mandatory,
    })
}

/// "1.0" / "v1.2.3" -> [1, 0, 0, 0] / [1, 2, 3, 0]; sampah -> None.
fn parse_version(s: &str) -> Option<[u64; 4]> {
    let s = s.trim().trim_start_matches('v');
    let s = s.split(['-', '+']).next()?;
    if s.is_empty() {
        return None;
    }
    let mut out = [0u64; 4];
    for (i, part) in s.split('.').enumerate() {
        if i >= 4 || part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        out[i] = part.parse().ok()?;
    }
    Some(out)
}

fn is_64bit() -> bool {
    #[cfg(target_os = "android")]
    {
        rustudio_core::android_ffi::primary_abi() == "arm64-v8a"
    }
    #[cfg(not(target_os = "android"))]
    {
        cfg!(target_pointer_width = "64")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(version: &str, min: &str) -> serde_json::Value {
        serde_json::json!({
            "version": version,
            "minVersion": min,
            "downloadUrl64": "https://syaastudio.vercel.app/download",
            "downloadUrl32": "https://syaastudio.vercel.app/download?abi=32",
            "notes": "Perbaikan crash."
        })
    }

    #[test]
    fn newer_offers_optional_update_per_abi() {
        let o = offer_from(&feed("1.1", "1.0"), "1.0", 1, true).unwrap();
        assert!(!o.mandatory);
        assert!(o.download_url.ends_with("/download"));
        let o32 = offer_from(&feed("1.1", "1.0"), "1.0", 1, false).unwrap();
        assert!(o32.download_url.ends_with("abi=32"));
    }

    #[test]
    fn below_min_is_mandatory() {
        let o = offer_from(&feed("1.1", "1.1"), "1.0", 1, true).unwrap();
        assert!(o.mandatory);
    }

    #[test]
    fn current_or_broken_is_silent() {
        assert!(offer_from(&feed("1.0", "1.0"), "1.0", 1, true).is_none());
        assert!(offer_from(&feed("sampah", "1.0"), "1.0", 1, true).is_none());
        assert!(offer_from(&serde_json::json!({}), "1.0", 1, true).is_none());
    }

    #[test]
    fn same_version_higher_patch_offers() {
        let mut f = feed("1.0.2", "1.0");
        f["patch"] = serde_json::json!(2);
        let o = offer_from(&f, "1.0.2", 1, true).unwrap();
        assert!(!o.mandatory);
        assert_eq!(o.patch, 2);
        f["patchWajib"] = serde_json::json!(true);
        assert!(offer_from(&f, "1.0.2", 1, true).unwrap().mandatory);
        f["patch"] = serde_json::json!(1);
        assert!(offer_from(&f, "1.0.2", 1, true).is_none());
    }

    #[test]
    fn version_parsing() {
        assert_eq!(parse_version("1.0"), Some([1, 0, 0, 0]));
        assert_eq!(parse_version("v1.2.3"), Some([1, 2, 3, 0]));
        assert!(parse_version("1.0") < parse_version("1.0.1"));
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("1.x"), None);
    }
}
