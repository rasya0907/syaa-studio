//! Menu Feedback Syaa Studio (Settings > Feedback): laporan bug / saran
//! dari user, boleh lampir foto/video dari galeri, dikirim ke
//! `https://syaastudio.vercel.app/api/feedback` sebagai JSON + base64.
//! Tanpa token/kode user. Kirim di thread latar: UI tidak pernah
//! terblokir, offline/gagal = pesan jelas + tombol coba lagi.
//!
//! Batas lampiran jujur: maks 3 file, total 3 MiB mentah. Body JSON
//! base64 membengkak ~33%, dan fungsi serverless Vercel menolak body
//! di atas ~4,5 MB, jadi video panjang memang tidak muat — user
//! dikasih tahu, bukan diam-diam gagal.

use egui::RichText;
use rustudio_engine::theme;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

const FEEDBACK_URL: &str = "https://syaastudio.vercel.app/api/feedback";
const MAX_FILES: usize = 3;
const MAX_TOTAL_BYTES: usize = 3 * 1024 * 1024;
const MAX_TITLE_CHARS: usize = 120;
const MAX_TEXT_CHARS: usize = 4000;
/// Ekstensi lampiran yang diterima (foto + video pendek).
pub const ATTACH_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "mp4", "mov", "webm", "mkv",
];

#[derive(Clone, Copy, PartialEq)]
enum Jenis {
    Bug,
    Saran,
}

impl Jenis {
    fn as_str(self) -> &'static str {
        match self {
            Jenis::Bug => "bug",
            Jenis::Saran => "saran",
        }
    }
}

struct Lampiran {
    nama: String,
    mime: &'static str,
    bytes: Vec<u8>,
}

enum Status {
    Idle,
    Sending(Receiver<Result<(), String>>),
    Sent,
    Failed(String),
}

pub struct Feedback {
    jenis: Jenis,
    judul: String,
    teks: String,
    lampiran: Vec<Lampiran>,
    status: Status,
    /// Pesan validasi/lampiran terakhir (ditolak kegedean, dll).
    notice: Option<String>,
}

impl Default for Feedback {
    fn default() -> Self {
        Feedback {
            jenis: Jenis::Bug,
            judul: String::new(),
            teks: String::new(),
            lampiran: Vec::new(),
            status: Status::Idle,
            notice: None,
        }
    }
}

fn mime_for(nama: &str) -> Option<&'static str> {
    let ext = nama.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        _ => return None,
    })
}

fn fmt_size(bytes: usize) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", (bytes / 1024).max(1))
    }
}

impl Feedback {
    fn total_bytes(&self) -> usize {
        self.lampiran.iter().map(|l| l.bytes.len()).sum()
    }

    /// Tambah lampiran dari byte yang sudah dibaca (web picker).
    pub fn attach_bytes(&mut self, files: Vec<(String, Vec<u8>)>) {
        for (nama, bytes) in files {
            self.push_lampiran(nama, bytes);
        }
    }

    /// Tambah lampiran dari path picker native/Android. Baca dengan cap:
    /// file kegedean ditolak sebelum dibaca penuh ke memori bila metadata
    /// ukurannya sudah melewati sisa kuota.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn attach_files(&mut self, paths: Vec<std::path::PathBuf>) {
        for p in paths {
            let nama = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "lampiran".into());
            if mime_for(&nama).is_none() {
                self.notice = Some(format!(
                    "{nama} bukan foto/video yang didukung, tidak dilampirkan."
                ));
                continue;
            }
            let sisa = MAX_TOTAL_BYTES.saturating_sub(self.total_bytes());
            match std::fs::metadata(&p) {
                Ok(m) if m.len() > sisa as u64 => {
                    self.notice = Some(format!(
                        "{nama} ({}) kegedean. Total lampiran maks {}, sisa kuota {}. Potong videonya atau kirim tanpa lampiran.",
                        fmt_size(m.len() as usize),
                        fmt_size(MAX_TOTAL_BYTES),
                        fmt_size(sisa),
                    ));
                    continue;
                }
                _ => {}
            }
            match std::fs::read(&p) {
                Ok(bytes) => self.push_lampiran(nama, bytes),
                Err(e) => {
                    self.notice = Some(format!("Tidak bisa membaca {nama}: {e}"));
                }
            }
        }
    }

    fn push_lampiran(&mut self, nama: String, bytes: Vec<u8>) {
        let Some(mime) = mime_for(&nama) else {
            self.notice = Some(format!(
                "{nama} bukan foto/video yang didukung, tidak dilampirkan."
            ));
            return;
        };
        if self.lampiran.len() >= MAX_FILES {
            self.notice = Some(format!(
                "Maksimal {MAX_FILES} lampiran. Hapus satu dulu kalau mau ganti."
            ));
            return;
        }
        if self.total_bytes() + bytes.len() > MAX_TOTAL_BYTES {
            self.notice = Some(format!(
                "{nama} ({}) kegedean. Total lampiran maks {}. Potong videonya atau kirim tanpa lampiran.",
                fmt_size(bytes.len()),
                fmt_size(MAX_TOTAL_BYTES),
            ));
            return;
        }
        self.notice = None;
        self.lampiran.push(Lampiran { nama, mime, bytes });
    }

    fn validate(&self) -> Result<(), String> {
        if self.judul.trim().is_empty() {
            return Err("Judulnya diisi dulu ya.".into());
        }
        if self.judul.chars().count() > MAX_TITLE_CHARS {
            return Err(format!("Judul maksimal {MAX_TITLE_CHARS} karakter."));
        }
        if self.teks.trim().is_empty() {
            return Err("Ceritakan bug/sarannya dulu di kolom teks.".into());
        }
        if self.teks.chars().count() > MAX_TEXT_CHARS {
            return Err(format!("Teks maksimal {MAX_TEXT_CHARS} karakter."));
        }
        Ok(())
    }

    fn payload(&self) -> serde_json::Value {
        serde_json::json!({
            "jenis": self.jenis.as_str(),
            "judul": self.judul.trim(),
            "teks": self.teks.trim(),
            "versi": option_env!("SYAA_APP_VERSION").unwrap_or("1.0"),
            "abi": abi_label(),
            "lampiran": self.lampiran.iter().map(|l| serde_json::json!({
                "nama": l.nama,
                "mime": l.mime,
                "dataBase64": base64(&l.bytes),
            })).collect::<Vec<_>>(),
        })
    }

    fn send(&mut self) {
        if let Err(e) = self.validate() {
            self.notice = Some(e);
            return;
        }
        self.notice = None;
        let body = self.payload().to_string();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("syaa feedback".into())
                .spawn(move || {
                    let _ = tx.send(post_feedback(&body));
                })
                .is_ok();
            self.status = if spawned {
                Status::Sending(rx)
            } else {
                Status::Failed("Tidak bisa memulai pengiriman. Coba lagi.".into())
            };
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = body;
            self.status = Status::Failed(
                "Kirim feedback dari versi web belum tersedia. Pakai APK Android ya.".into(),
            );
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let polled = match &self.status {
            Status::Sending(rx) => Some(rx.try_recv()),
            _ => None,
        };
        match polled {
            Some(Ok(Ok(()))) => {
                self.status = Status::Sent;
                self.judul.clear();
                self.teks.clear();
                self.lampiran.clear();
            }
            Some(Ok(Err(e))) => self.status = Status::Failed(e),
            Some(Err(TryRecvError::Disconnected)) => {
                self.status = Status::Failed("Pengiriman terputus. Coba lagi.".into());
            }
            Some(Err(TryRecvError::Empty)) => {
                ctx.request_repaint_after(Duration::from_millis(300));
            }
            None => {}
        }
    }

    /// Form Feedback. `pick_requested` diset true saat user tap tombol
    /// lampir; pemanggil membuka file picker galeri (jalur Dialogs yang
    /// sama dengan lampiran AI Assistant).
    pub fn ui(&mut self, ui: &mut egui::Ui, pick_requested: &mut bool) {
        self.poll(ui.ctx());
        let sending = matches!(self.status, Status::Sending(_));
        let w = ui.available_width();
        ui.add_space(4.0);
        ui.label(RichText::new("Feedback").size(16.0).strong().color(theme::text()));
        ui.add_space(6.0);
        ui.label(
            RichText::new(
                "Ada bug atau saran buat Syaa Studio? Tulis di sini, boleh lampir foto/video dari galeri. Laporan langsung masuk ke owner.",
            )
            .size(13.0)
            .color(theme::text_dim()),
        );
        ui.add_space(14.0);

        // Liquid Glass: kartu kaca radius besar, border tipis.
        let glass = egui::Frame::new()
            .fill(theme::panel_alt())
            .stroke(egui::Stroke::new(1.0, theme::divider()))
            .corner_radius(18)
            .inner_margin(egui::Margin::symmetric(16, 14));
        glass.show(ui, |ui| {
            ui.set_width((w - 34.0).max(200.0));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                for (jenis, label) in [(Jenis::Bug, "Lapor Bug"), (Jenis::Saran, "Saran")] {
                    let chip = egui::Button::selectable(self.jenis == jenis, label)
                        .corner_radius(14)
                        .min_size(egui::vec2(112.0, 40.0));
                    if ui.add_enabled(!sending, chip).clicked() {
                        self.jenis = jenis;
                    }
                }
            });
            ui.add_space(10.0);
            ui.label(RichText::new("Judul").size(12.5).color(theme::text_dim()));
            ui.add_space(4.0);
            ui.add_enabled(
                !sending,
                egui::TextEdit::singleline(&mut self.judul)
                    .hint_text("Contoh: crash pas AI playtest")
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(10.0);
            ui.label(RichText::new("Ceritakan detailnya").size(12.5).color(theme::text_dim()));
            ui.add_space(4.0);
            ui.add_enabled(
                !sending,
                egui::TextEdit::multiline(&mut self.teks)
                    .hint_text("Lagi ngapain, di place apa, terus apa yang terjadi...")
                    .desired_width(f32::INFINITY)
                    .desired_rows(5),
            );
            ui.add_space(12.0);

            // Lampiran yang sudah dipilih + tombol hapus per file.
            let mut remove: Option<usize> = None;
            for (i, l) in self.lampiran.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{} ({})", l.nama, fmt_size(l.bytes.len())))
                                .size(12.5)
                                .color(theme::text()),
                        )
                        .truncate(),
                    );
                    if !sending
                        && ui
                            .add(
                                egui::Button::new("Hapus")
                                    .corner_radius(12)
                                    .min_size(egui::vec2(72.0, 36.0)),
                            )
                            .clicked()
                    {
                        remove = Some(i);
                    }
                });
                ui.add_space(4.0);
            }
            if let Some(i) = remove {
                self.lampiran.remove(i);
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 6.0);
                let lampir = egui::Button::new(
                    RichText::new("Lampirkan foto/video").size(13.0).color(theme::text()),
                )
                .corner_radius(14)
                .min_size(egui::vec2(ui.available_width().min(220.0), 44.0));
                if ui.add_enabled(!sending, lampir).clicked() {
                    *pick_requested = true;
                }
                ui.label(
                    RichText::new(format!(
                        "maks {MAX_FILES} file, total {}",
                        fmt_size(MAX_TOTAL_BYTES)
                    ))
                    .size(11.5)
                    .color(theme::text_dim()),
                );
            });
            ui.add_space(14.0);

            let kirim_label = if matches!(self.status, Status::Failed(_)) {
                "Coba kirim lagi"
            } else {
                "Kirim laporan"
            };
            let accent = theme::accent();
            let kirim = egui::Button::new(
                RichText::new(kirim_label)
                    .size(14.0)
                    .strong()
                    .color(rustudio_engine::theme::text_on(accent)),
            )
            .fill(accent)
            .corner_radius(16)
            .min_size(egui::vec2(ui.available_width(), 48.0));
            if ui.add_enabled(!sending, kirim).clicked() {
                self.send();
            }

            // Status kirim: selalu jelas, tidak pernah diam.
            ui.add_space(10.0);
            match &self.status {
                Status::Idle => {}
                Status::Sending(_) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new("Mengirim laporan...")
                                .size(13.0)
                                .color(theme::text_dim()),
                        );
                    });
                }
                Status::Sent => {
                    ui.label(
                        RichText::new("Terkirim. Makasih laporannya, langsung dibaca owner.")
                            .size(13.0)
                            .color(theme::accent()),
                    );
                }
                Status::Failed(e) => {
                    ui.label(
                        RichText::new(format!("Gagal terkirim: {e}"))
                            .size(13.0)
                            .color(theme::warn()),
                    );
                }
            }
            if let Some(n) = &self.notice {
                ui.add_space(6.0);
                ui.label(RichText::new(n.clone()).size(12.5).color(theme::warn()));
            }
        });
    }
}

fn abi_label() -> String {
    #[cfg(target_os = "android")]
    {
        rustudio_core::android_ffi::primary_abi()
    }
    #[cfg(not(target_os = "android"))]
    {
        "desktop".to_string()
    }
}

/// POST JSON di thread latar. Semua kegagalan jadi pesan Bahasa
/// Indonesia yang jelas; tidak pernah panic ke UI.
#[cfg(not(target_arch = "wasm32"))]
fn post_feedback(body: &str) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .user_agent(concat!("SyaaStudio/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent();
    let mut resp = agent
        .post(FEEDBACK_URL)
        .header("Content-Type", "application/json")
        .send(body.as_bytes())
        .map_err(|_| {
            "tidak ada koneksi internet, atau server tidak terjangkau. Cek koneksi lalu coba lagi."
                .to_string()
        })?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .unwrap_or_default();
    if (200..300).contains(&status) {
        return Ok(());
    }
    let server_msg = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| {
            v["error"]
                .as_str()
                .or_else(|| v["message"].as_str())
                .map(str::to_string)
        });
    Err(match (status, server_msg) {
        (413, _) => "lampiran kegedean buat server. Kurangi ukuran file lalu coba lagi.".into(),
        (429, _) => "terlalu sering mengirim. Tunggu sebentar lalu coba lagi.".into(),
        (_, Some(m)) => format!("server menolak (HTTP {status}): {m}"),
        _ => format!("server error (HTTP {status}). Coba lagi nanti."),
    })
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        out.push(T[(b[0] >> 2) as usize] as char);
        out.push(T[(((b[0] & 3) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            T[(((b[1] & 15) << 2) | (b[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[(b[2] & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn oversized_and_unsupported_attachments_are_rejected() {
        let mut f = Feedback::default();
        f.push_lampiran("a.txt".into(), vec![0; 10]);
        assert!(f.lampiran.is_empty() && f.notice.is_some());
        f.push_lampiran("big.mp4".into(), vec![0; MAX_TOTAL_BYTES + 1]);
        assert!(f.lampiran.is_empty() && f.notice.is_some());
        f.push_lampiran("ok.png".into(), vec![0; 10]);
        assert_eq!(f.lampiran.len(), 1);
    }

    #[test]
    fn validation_requires_title_and_text() {
        let mut f = Feedback::default();
        assert!(f.validate().is_err());
        f.judul = "crash".into();
        assert!(f.validate().is_err());
        f.teks = "pas playtest".into();
        assert!(f.validate().is_ok());
    }
}
