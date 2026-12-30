//! Tools AI Syaa Studio (Settings > Tools AI): Video→Animasi, Mesh3D,
//! 3DImage. Ketiganya TIDAK jalan di HP dan tidak ada key rahasia di
//! aplikasi: aplikasi cuma kirim job ke gerbang
//! `https://syaastudio.vercel.app/api/tools/{vidanim,mesh3d,image3d}`
//! (POST -> `{jobId}`), lalu polling `GET /api/tools/jobs/:id`
//! (status + progress + hasil). Worker-nya di server bot syw.
//!
//! Jujur soal status server: selama endpoint/worker belum aktif
//! (HTTP 404/501), UI menampilkan "menunggu server", bukan pura-pura
//! berhasil. Hasil yang formatnya didukung (rbxmx/glb/obj/fbx/…)
//! bisa diimpor langsung ke place yang lagi dibuka.
//!
//! Batas file jujur: file dikirim base64 di body JSON, gerbang
//! serverless menolak body di atas ~4,5 MB, jadi file maks 3 MiB.
//! Video panjang pakai link TikTok saja.

use egui::RichText;
use rustudio_engine::theme;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

const TOOLS_BASE: &str = "https://syaastudio.vercel.app/api/tools";
const MAX_FILE_BYTES: usize = 3 * 1024 * 1024;
const MAX_RESULT_BYTES: u64 = 32 * 1024 * 1024;
const POLL_EVERY: Duration = Duration::from_secs(3);
const JOB_TIMEOUT: Duration = Duration::from_secs(12 * 60);

pub const VIDEO_EXTS: &[&str] = &["mp4", "mov", "webm", "mkv"];
pub const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp"];
/// Hasil job yang bisa diimpor ke place.
const IMPORTABLE_EXTS: &[&str] = &[
    "rbxmx", "rbxm", "glb", "gltf", "obj", "fbx", "mesh", "zip",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolKind {
    Vidanim,
    Mesh3d,
    Image3d,
}

impl ToolKind {
    pub fn slug(self) -> &'static str {
        match self {
            ToolKind::Vidanim => "vidanim",
            ToolKind::Mesh3d => "mesh3d",
            ToolKind::Image3d => "image3d",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ToolKind::Vidanim => "Video→Animasi",
            ToolKind::Mesh3d => "Mesh3D",
            ToolKind::Image3d => "3DImage",
        }
    }
}

/// File picker mana yang diminta kartu Tools (dibuka pemanggil lewat
/// jalur Dialogs yang sama dengan Feedback).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickKind {
    VidVideo,
    MeshImage,
    ImgImage,
}

impl PickKind {
    pub fn exts(self) -> &'static [&'static str] {
        match self {
            PickKind::VidVideo => VIDEO_EXTS,
            PickKind::MeshImage | PickKind::ImgImage => IMAGE_EXTS,
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            PickKind::VidVideo => "Pilih Video",
            PickKind::MeshImage | PickKind::ImgImage => "Pilih Gambar",
        }
    }
}

pub struct JobOutcome {
    pub job_id: String,
    /// JSON job terakhir dari server (status done).
    pub job: serde_json::Value,
    /// File hasil yang sudah diunduh (nama, bytes), bila ada.
    pub file: Option<(String, Vec<u8>)>,
    /// Preview hasil (video/gambar) bila server mengirim URL-nya.
    pub preview_url: Option<String>,
    /// Hasil yang sudah di-decode siap paste (diisi jalur MCP).
    pub dom: Option<rbx_dom_weak::WeakDom>,
}

pub enum JobError {
    /// Endpoint/worker belum aktif: bukan salah user, jangan retry
    /// membabi buta.
    WaitingServer(String),
    Failed(String),
}

impl JobError {
    pub fn message(&self) -> &str {
        match self {
            JobError::WaitingServer(m) | JobError::Failed(m) => m,
        }
    }
}

fn mime_for(nama: &str) -> Option<&'static str> {
    let ext = nama.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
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

pub fn base64(bytes: &[u8]) -> String {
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

/// Objek file di payload job: `{nama, mime, dataBase64}`.
pub fn file_json(nama: &str, bytes: &[u8]) -> serde_json::Value {
    serde_json::json!({
        "nama": nama,
        "mime": mime_for(nama).unwrap_or("application/octet-stream"),
        "dataBase64": base64(bytes),
    })
}

fn abi_label() -> String {
    #[cfg(target_os = "android")]
    {
        rustudio_core::android_ffi::primary_abi()
    }
    #[cfg(target_os = "ios")]
    {
        "ios".to_string()
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        "desktop".to_string()
    }
}

/// Tambahkan versi/abi ke payload (buat statistik + debug server).
pub fn with_meta(mut payload: serde_json::Value) -> serde_json::Value {
    if let Some(obj) = payload.as_object_mut() {
        obj.insert(
            "versi".into(),
            serde_json::json!(option_env!("SYAA_APP_VERSION").unwrap_or("1.0")),
        );
        obj.insert("abi".into(), serde_json::json!(abi_label()));
    }
    payload
}

// ---------------------------------------------------------------------
// Klien job (blocking; panggil dari thread latar saja)
// ---------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .user_agent(concat!("SyaaStudio/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

#[cfg(not(target_arch = "wasm32"))]
fn server_msg(text: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(text).ok().and_then(|v| {
        v["error"]
            .as_str()
            .or_else(|| v["message"].as_str())
            .map(str::to_string)
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn http_error(kind: ToolKind, status: u16, text: &str) -> JobError {
    match status {
        404 | 501 => JobError::WaitingServer(format!(
            "Server Tools AI ({}) belum aktif. Fiturnya sudah siap di aplikasi, tinggal menunggu worker di server dinyalakan. Coba lagi nanti ya.",
            kind.label()
        )),
        413 => JobError::Failed(
            "File kegedean buat server. Pakai file lebih kecil, atau link TikTok buat video."
                .into(),
        ),
        429 => JobError::Failed(
            "Terlalu sering / antrean penuh. Tunggu sebentar lalu coba lagi.".into(),
        ),
        _ => match server_msg(text) {
            Some(m) => JobError::Failed(format!("Server menolak (HTTP {status}): {m}")),
            None => JobError::Failed(format!("Server error (HTTP {status}). Coba lagi nanti.")),
        },
    }
}

/// Progress dari JSON job: terima 0..1 maupun 0..100.
fn progress_of(job: &serde_json::Value) -> Option<f32> {
    let p = job["progress"].as_f64().or_else(|| job["persen"].as_f64())?;
    let f = if p > 1.0 { p / 100.0 } else { p };
    Some(f.clamp(0.0, 1.0) as f32)
}

fn status_of(job: &serde_json::Value) -> String {
    job["status"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// URL + nama file hasil dari JSON job done. Server boleh pakai
/// beberapa nama field; terima semuanya.
fn result_file(job: &serde_json::Value) -> Option<(Option<String>, Option<String>)> {
    let scopes = [job, &job["result"], &job["hasil"]];
    for s in scopes {
        for key in ["downloadUrl", "resultUrl", "fileUrl", "url"] {
            if let Some(u) = s[key].as_str() {
                let name = s["nama"]
                    .as_str()
                    .or_else(|| s["name"].as_str())
                    .or_else(|| s["filename"].as_str())
                    .map(str::to_string);
                return Some((Some(u.to_string()), name));
            }
        }
        if let Some(first) = s["files"].as_array().and_then(|a| a.first()) {
            if let Some(u) = first["url"].as_str().or_else(|| first["downloadUrl"].as_str()) {
                let name = first["nama"]
                    .as_str()
                    .or_else(|| first["name"].as_str())
                    .map(str::to_string);
                return Some((Some(u.to_string()), name));
            }
        }
        if let Some(b64) = s["dataBase64"].as_str() {
            let name = s["nama"]
                .as_str()
                .or_else(|| s["name"].as_str())
                .map(str::to_string);
            return Some((None, name.map(|n| format!("{n}\u{1}{b64}"))));
        }
    }
    None
}

fn preview_of(job: &serde_json::Value) -> Option<String> {
    let scopes = [job, &job["result"], &job["hasil"]];
    for s in scopes {
        for key in ["previewUrl", "preview", "thumbnailUrl"] {
            if let Some(u) = s[key].as_str() {
                if u.starts_with("https://") {
                    return Some(u.to_string());
                }
            }
        }
    }
    None
}

fn name_from_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.rsplit('/')
        .next()
        .filter(|n| n.contains('.'))
        .unwrap_or("hasil-tool")
        .to_string()
}

fn importable(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    IMPORTABLE_EXTS.contains(&ext.as_str())
}

/// Kirim job + polling sampai selesai. Blocking: thread latar saja.
/// `on_event` dipanggil tiap status/progress berubah.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_job(
    kind: ToolKind,
    payload: serde_json::Value,
    mut on_event: impl FnMut(Option<f32>, String),
) -> Result<JobOutcome, JobError> {
    let body = with_meta(payload).to_string();
    let mut resp = agent(Duration::from_secs(60))
        .post(&format!("{TOOLS_BASE}/{}", kind.slug()))
        .header("Content-Type", "application/json")
        .send(body.as_bytes())
        .map_err(|_| {
            JobError::Failed(
                "Tidak ada koneksi internet, atau server tidak terjangkau. Cek koneksi lalu coba lagi."
                    .into(),
            )
        })?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_string()
        .unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(http_error(kind, status, &text));
    }
    let created: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        JobError::Failed("Balasan server tidak terbaca. Coba lagi nanti.".into())
    })?;
    let job_id = created["jobId"]
        .as_str()
        .or_else(|| created["id"].as_str())
        .or_else(|| created["job_id"].as_str())
        .ok_or_else(|| {
            JobError::Failed("Server tidak memberi ID job. Coba lagi nanti.".into())
        })?
        .to_string();
    on_event(Some(0.0), "Job masuk antrean server…".into());

    let started = std::time::Instant::now();
    loop {
        if started.elapsed() > JOB_TIMEOUT {
            return Err(JobError::Failed(format!(
                "Job {job_id} belum selesai setelah {} menit. Server mungkin lagi sibuk; coba lagi nanti.",
                JOB_TIMEOUT.as_secs() / 60
            )));
        }
        std::thread::sleep(POLL_EVERY);
        let mut resp = match agent(Duration::from_secs(30))
            .get(&format!("{TOOLS_BASE}/jobs/{job_id}"))
            .call()
        {
            Ok(r) => r,
            Err(_) => continue, // jaringan kedip: polling berikutnya
        };
        let status = resp.status().as_u16();
        let text = resp
            .body_mut()
            .with_config()
            .limit(1024 * 1024)
            .read_to_string()
            .unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(http_error(kind, status, &text));
        }
        let job: serde_json::Value = match serde_json::from_str(&text) {
            Ok(j) => j,
            Err(_) => continue,
        };
        let st = status_of(&job);
        let msg = job["message"]
            .as_str()
            .or_else(|| job["pesan"].as_str())
            .unwrap_or("")
            .to_string();
        match st.as_str() {
            "done" | "selesai" | "completed" | "success" => {
                on_event(Some(1.0), "Selesai, mengunduh hasil…".into());
                let preview_url = preview_of(&job);
                let file = download_result(&job)?;
                return Ok(JobOutcome {
                    job_id,
                    job,
                    file,
                    preview_url,
                    dom: None,
                });
            }
            "failed" | "gagal" | "error" => {
                let why = if msg.is_empty() {
                    job["error"].as_str().unwrap_or("tidak diketahui").to_string()
                } else {
                    msg
                };
                return Err(JobError::Failed(format!("Job gagal di server: {why}")));
            }
            "waiting_server" | "belum_aktif" | "waiting" => {
                return Err(JobError::WaitingServer(format!(
                    "Server Tools AI ({}) belum aktif. Job {job_id} menunggu worker di server dinyalakan.",
                    kind.label()
                )));
            }
            _ => {
                let label = if msg.is_empty() {
                    match st.as_str() {
                        "queued" | "antre" => "Mengantre di server…".to_string(),
                        _ => "Diproses di server…".to_string(),
                    }
                } else {
                    msg
                };
                on_event(progress_of(&job), label);
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn download_result(
    job: &serde_json::Value,
) -> Result<Option<(String, Vec<u8>)>, JobError> {
    let Some((url, name)) = result_file(job) else {
        return Ok(None);
    };
    // Hasil inline base64: nama + \u{1} + data (lihat result_file).
    if url.is_none() {
        if let Some(packed) = name {
            if let Some((n, b64)) = packed.split_once('\u{1}') {
                let bytes = rustudio_core::asset_import::decode_base64(b64).ok_or_else(|| {
                    JobError::Failed("Hasil dari server rusak (base64 tidak valid).".into())
                })?;
                return Ok(Some((n.to_string(), bytes)));
            }
        }
        return Ok(None);
    }
    let url = url.unwrap();
    if !url.starts_with("https://") {
        return Err(JobError::Failed(
            "Server memberi link hasil yang tidak aman, ditolak.".into(),
        ));
    }
    let name = name.unwrap_or_else(|| name_from_url(&url));
    let mut resp = agent(Duration::from_secs(120)).get(&url).call().map_err(|_| {
        JobError::Failed("Gagal mengunduh hasil dari server. Cek koneksi lalu coba lagi.".into())
    })?;
    if !(200..300).contains(&resp.status().as_u16()) {
        return Err(JobError::Failed(format!(
            "Gagal mengunduh hasil (HTTP {}).",
            resp.status().as_u16()
        )));
    }
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(MAX_RESULT_BYTES)
        .read_to_vec()
        .map_err(|_| JobError::Failed("Hasil kegedean / unduhan terputus.".into()))?;
    Ok(Some((name, bytes)))
}

#[cfg(target_arch = "wasm32")]
pub fn run_job(
    _kind: ToolKind,
    _payload: serde_json::Value,
    _on_event: impl FnMut(Option<f32>, String),
) -> Result<JobOutcome, JobError> {
    Err(JobError::Failed(
        "Tools AI dari versi web belum tersedia. Pakai aplikasi Android/iOS ya.".into(),
    ))
}

// ---------------------------------------------------------------------
// UI: tiga kartu di Settings > Tools AI
// ---------------------------------------------------------------------

struct Picked {
    nama: String,
    bytes: Vec<u8>,
}

enum CardMsg {
    Progress(Option<f32>, String),
    Done(Box<JobOutcome>),
    Waiting(String),
    Failed(String),
}

enum CardStatus {
    Idle,
    Running {
        rx: Receiver<CardMsg>,
        progress: Option<f32>,
        message: String,
    },
    Done(Box<JobOutcome>),
    Waiting(String),
    Failed(String),
}

struct Card {
    status: CardStatus,
    notice: Option<String>,
}

impl Default for Card {
    fn default() -> Self {
        Card {
            status: CardStatus::Idle,
            notice: None,
        }
    }
}

impl Card {
    fn running(&self) -> bool {
        matches!(self.status, CardStatus::Running { .. })
    }

    fn poll(&mut self, ctx: &egui::Context) {
        loop {
            let msg = match &self.status {
                CardStatus::Running { rx, .. } => rx.try_recv(),
                _ => return,
            };
            match msg {
                Ok(CardMsg::Progress(p, m)) => {
                    if let CardStatus::Running {
                        progress, message, ..
                    } = &mut self.status
                    {
                        *progress = p;
                        *message = m;
                    }
                    ctx.request_repaint_after(Duration::from_millis(300));
                    return;
                }
                Ok(CardMsg::Done(out)) => {
                    self.status = CardStatus::Done(out);
                    return;
                }
                Ok(CardMsg::Waiting(m)) => {
                    self.status = CardStatus::Waiting(m);
                    return;
                }
                Ok(CardMsg::Failed(m)) => {
                    self.status = CardStatus::Failed(m);
                    return;
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(300));
                    return;
                }
                Err(TryRecvError::Disconnected) => {
                    self.status =
                        CardStatus::Failed("Proses terputus. Coba lagi.".into());
                    return;
                }
            }
        }
    }

    fn start(&mut self, kind: ToolKind, payload: serde_json::Value) {
        self.notice = None;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name(format!("syaa tools {}", kind.slug()))
                .spawn(move || {
                    let tx2 = tx.clone();
                    let result = run_job(kind, payload, move |p, m| {
                        let _ = tx2.send(CardMsg::Progress(p, m));
                    });
                    let _ = tx.send(match result {
                        Ok(out) => CardMsg::Done(Box::new(out)),
                        Err(JobError::WaitingServer(m)) => CardMsg::Waiting(m),
                        Err(JobError::Failed(m)) => CardMsg::Failed(m),
                    });
                })
                .is_ok();
            self.status = if spawned {
                CardStatus::Running {
                    rx,
                    progress: Some(0.0),
                    message: "Mengirim job ke server…".into(),
                }
            } else {
                CardStatus::Failed("Tidak bisa memulai proses. Coba lagi.".into())
            };
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (kind, payload);
            self.status = CardStatus::Failed(
                "Tools AI dari versi web belum tersedia. Pakai aplikasi Android/iOS ya.".into(),
            );
        }
    }

    /// Baris status + progress + tombol impor hasil.
    fn status_ui(
        &mut self,
        ui: &mut egui::Ui,
        import_requested: &mut Option<(String, Vec<u8>)>,
    ) {
        match &self.status {
            CardStatus::Idle => {}
            CardStatus::Running {
                progress, message, ..
            } => {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new(message.clone())
                            .size(13.0)
                            .color(theme::text_dim()),
                    );
                });
                ui.add_space(6.0);
                let bar = egui::ProgressBar::new(progress.unwrap_or(0.0))
                    .desired_width(ui.available_width())
                    .desired_height(8.0)
                    .fill(theme::accent())
                    .corner_radius(4);
                ui.add(bar);
            }
            CardStatus::Done(out) => {
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Selesai. Hasil dari server sudah diunduh.")
                        .size(13.0)
                        .color(theme::accent()),
                );
                if let Some((nama, bytes)) = &out.file {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{nama} ({})", fmt_size(bytes.len())))
                                .size(12.5)
                                .color(theme::text()),
                        )
                        .truncate(),
                    );
                    if importable(nama) {
                        ui.add_space(8.0);
                        let btn = egui::Button::new(
                            RichText::new("Impor ke Place")
                                .size(13.5)
                                .strong()
                                .color(theme::text_on(theme::accent())),
                        )
                        .fill(theme::accent())
                        .corner_radius(14)
                        .min_size(egui::vec2(ui.available_width(), 44.0));
                        if ui.add(btn).clicked() {
                            *import_requested = Some((nama.clone(), bytes.clone()));
                        }
                    } else {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Format hasil ini belum bisa diimpor langsung ke place.",
                            )
                            .size(12.0)
                            .color(theme::text_dim()),
                        );
                    }
                }
                if let Some(u) = &out.preview_url {
                    ui.add_space(4.0);
                    ui.hyperlink_to("Lihat preview hasil", u.clone());
                }
            }
            CardStatus::Waiting(m) => {
                ui.add_space(10.0);
                ui.label(
                    RichText::new(format!("Menunggu server: {m}"))
                        .size(13.0)
                        .color(theme::warn()),
                );
            }
            CardStatus::Failed(m) => {
                ui.add_space(10.0);
                ui.label(
                    RichText::new(format!("Gagal: {m}"))
                        .size(13.0)
                        .color(theme::warn()),
                );
            }
        }
        if let Some(n) = &self.notice {
            ui.add_space(6.0);
            ui.label(RichText::new(n.clone()).size(12.5).color(theme::warn()));
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum MeshFormat {
    Glb,
    Obj,
    Fbx,
}

impl MeshFormat {
    fn as_str(self) -> &'static str {
        match self {
            MeshFormat::Glb => "glb",
            MeshFormat::Obj => "obj",
            MeshFormat::Fbx => "fbx",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Preset {
    Fast,
    High,
    Ultra,
}

impl Preset {
    fn as_str(self) -> &'static str {
        match self {
            Preset::Fast => "fast",
            Preset::High => "high",
            Preset::Ultra => "ultra",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Preset::Fast => "Fast",
            Preset::High => "High Detail",
            Preset::Ultra => "Ultra PBR",
        }
    }
}

pub struct Tools {
    // Video→Animasi
    vid_card: Card,
    vid_link: String,
    vid_name: String,
    vid_file: Option<Picked>,
    // Mesh3D
    mesh_card: Card,
    mesh_name: String,
    mesh_format: MeshFormat,
    mesh_file: Option<Picked>,
    // 3DImage
    img_card: Card,
    img_prompt: String,
    img_preset: Preset,
    img_file: Option<Picked>,
}

impl Default for Tools {
    fn default() -> Self {
        Tools {
            vid_card: Card::default(),
            vid_link: String::new(),
            vid_name: String::new(),
            vid_file: None,
            mesh_card: Card::default(),
            mesh_name: String::new(),
            mesh_format: MeshFormat::Glb,
            mesh_file: None,
            img_card: Card::default(),
            img_prompt: String::new(),
            img_preset: Preset::Fast,
            img_file: None,
        }
    }
}

impl Tools {
    /// File dari picker web (bytes).
    pub fn attach_bytes(&mut self, kind: PickKind, files: Vec<(String, Vec<u8>)>) {
        for (nama, bytes) in files {
            self.set_picked(kind, nama, bytes);
        }
    }

    /// File dari picker native/Android (path, dibaca dengan cap).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn attach_files(&mut self, kind: PickKind, paths: Vec<std::path::PathBuf>) {
        for p in paths {
            let nama = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "file".into());
            if let Ok(m) = std::fs::metadata(&p) {
                if m.len() > MAX_FILE_BYTES as u64 {
                    self.card_mut(kind).notice = Some(format!(
                        "{nama} ({}) kegedean. Maks {} lewat server; video panjang pakai link TikTok saja.",
                        fmt_size(m.len() as usize),
                        fmt_size(MAX_FILE_BYTES),
                    ));
                    continue;
                }
            }
            match std::fs::read(&p) {
                Ok(bytes) => self.set_picked(kind, nama, bytes),
                Err(e) => {
                    self.card_mut(kind).notice =
                        Some(format!("Tidak bisa membaca {nama}: {e}"));
                }
            }
        }
    }

    fn card_mut(&mut self, kind: PickKind) -> &mut Card {
        match kind {
            PickKind::VidVideo => &mut self.vid_card,
            PickKind::MeshImage => &mut self.mesh_card,
            PickKind::ImgImage => &mut self.img_card,
        }
    }

    fn set_picked(&mut self, kind: PickKind, nama: String, bytes: Vec<u8>) {
        let ext = nama.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        if !kind.exts().contains(&ext.as_str()) || mime_for(&nama).is_none() {
            self.card_mut(kind).notice =
                Some(format!("{nama} formatnya tidak didukung buat tool ini."));
            return;
        }
        if bytes.len() > MAX_FILE_BYTES {
            self.card_mut(kind).notice = Some(format!(
                "{nama} ({}) kegedean. Maks {} lewat server; video panjang pakai link TikTok saja.",
                fmt_size(bytes.len()),
                fmt_size(MAX_FILE_BYTES),
            ));
            return;
        }
        self.card_mut(kind).notice = None;
        let picked = Some(Picked { nama, bytes });
        match kind {
            PickKind::VidVideo => self.vid_file = picked,
            PickKind::MeshImage => self.mesh_file = picked,
            PickKind::ImgImage => self.img_file = picked,
        }
    }

    /// Halaman Tools AI. `pick_requested` diisi saat user tap tombol
    /// pilih file; `import_requested` saat tap Impor ke Place.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        pick_requested: &mut Option<PickKind>,
        import_requested: &mut Option<(String, Vec<u8>)>,
    ) {
        self.vid_card.poll(ui.ctx());
        self.mesh_card.poll(ui.ctx());
        self.img_card.poll(ui.ctx());
        let w = ui.available_width();
        ui.add_space(4.0);
        ui.label(
            RichText::new("Tools AI")
                .size(16.0)
                .strong()
                .color(theme::text()),
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(
                "Bikin animasi dari video, mesh 3D dari gambar, dan model 3D dari gambar/prompt. Prosesnya di server Syaa, HP-mu tinggal kirim dan terima hasil. AI yang tersambung lewat MCP juga bisa memakai tools ini.",
            )
            .size(13.0)
            .color(theme::text_dim()),
        );
        ui.add_space(14.0);

        self.vid_ui(ui, w, pick_requested, import_requested);
        ui.add_space(14.0);
        self.mesh_ui(ui, w, pick_requested, import_requested);
        ui.add_space(14.0);
        self.img_ui(ui, w, pick_requested, import_requested);
    }

    fn glass(ui: &mut egui::Ui, w: f32, add: impl FnOnce(&mut egui::Ui)) {
        egui::Frame::new()
            .fill(theme::panel_alt())
            .stroke(egui::Stroke::new(1.0, theme::divider()))
            .corner_radius(18)
            .inner_margin(egui::Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_width((w - 34.0).max(200.0));
                add(ui);
            });
    }

    fn card_title(ui: &mut egui::Ui, title: &str, desc: &str) {
        ui.label(
            RichText::new(title)
                .size(15.0)
                .strong()
                .color(theme::text()),
        );
        ui.add_space(4.0);
        ui.label(RichText::new(desc).size(12.5).color(theme::text_dim()));
        ui.add_space(10.0);
    }

    fn picked_row(
        ui: &mut egui::Ui,
        picked: &Option<Picked>,
        running: bool,
        pick_label: &str,
    ) -> (bool, bool) {
        // (minta picker, hapus pilihan)
        let mut want_pick = false;
        let mut want_clear = false;
        if let Some(p) = picked {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{} ({})", p.nama, fmt_size(p.bytes.len())))
                            .size(12.5)
                            .color(theme::text()),
                    )
                    .truncate(),
                );
                if !running
                    && ui
                        .add(
                            egui::Button::new("Hapus")
                                .corner_radius(12)
                                .min_size(egui::vec2(72.0, 36.0)),
                        )
                        .clicked()
                {
                    want_clear = true;
                }
            });
            ui.add_space(6.0);
        }
        let btn = egui::Button::new(
            RichText::new(pick_label).size(13.0).color(theme::text()),
        )
        .corner_radius(14)
        .min_size(egui::vec2(ui.available_width().min(220.0), 44.0));
        if ui.add_enabled(!running, btn).clicked() {
            want_pick = true;
        }
        (want_pick, want_clear)
    }

    fn chip(ui: &mut egui::Ui, selected: bool, label: &str, running: bool) -> bool {
        ui.add_enabled(
            !running,
            egui::Button::selectable(selected, label)
                .corner_radius(14)
                .min_size(egui::vec2(88.0, 40.0)),
        )
        .clicked()
    }

    fn run_button(ui: &mut egui::Ui, label: &str, running: bool) -> bool {
        ui.add_space(12.0);
        let btn = egui::Button::new(
            RichText::new(label)
                .size(14.0)
                .strong()
                .color(theme::text_on(theme::accent())),
        )
        .fill(theme::accent())
        .corner_radius(16)
        .min_size(egui::vec2(ui.available_width(), 48.0));
        ui.add_enabled(!running, btn).clicked()
    }

    fn vid_ui(
        &mut self,
        ui: &mut egui::Ui,
        w: f32,
        pick_requested: &mut Option<PickKind>,
        import_requested: &mut Option<(String, Vec<u8>)>,
    ) {
        let running = self.vid_card.running();
        Self::glass(ui, w, |ui| {
            Self::card_title(
                ui,
                "Video→Animasi",
                "Video 1 orang (maks 20 detik) jadi animasi KeyframeSequence R15 yang bisa diimpor ke place. Pilih video dari galeri atau tempel link TikTok.",
            );
            ui.label(
                RichText::new("Link TikTok (atau pilih video di bawah)")
                    .size(12.5)
                    .color(theme::text_dim()),
            );
            ui.add_space(4.0);
            ui.add_enabled(
                !running,
                egui::TextEdit::singleline(&mut self.vid_link)
                    .hint_text("https://www.tiktok.com/@…/video/…")
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(10.0);
            let (want_pick, want_clear) =
                Self::picked_row(ui, &self.vid_file, running, "Pilih video");
            if want_pick {
                *pick_requested = Some(PickKind::VidVideo);
            }
            if want_clear {
                self.vid_file = None;
            }
            ui.add_space(10.0);
            ui.label(
                RichText::new("Nama animasi")
                    .size(12.5)
                    .color(theme::text_dim()),
            );
            ui.add_space(4.0);
            ui.add_enabled(
                !running,
                egui::TextEdit::singleline(&mut self.vid_name)
                    .hint_text("Contoh: JogetSyaa")
                    .desired_width(f32::INFINITY),
            );
            if Self::run_button(ui, "Buat Animasi", running) {
                let link = self.vid_link.trim().to_string();
                if link.is_empty() && self.vid_file.is_none() {
                    self.vid_card.notice = Some(
                        "Tempel link TikTok atau pilih video dulu ya.".into(),
                    );
                } else if !link.is_empty() && !link.starts_with("https://") {
                    self.vid_card.notice =
                        Some("Link-nya harus diawali https:// ya.".into());
                } else {
                    let mut payload = serde_json::json!({
                        "name": self.vid_name.trim(),
                    });
                    if !link.is_empty() {
                        payload["tiktokUrl"] = serde_json::json!(link);
                    }
                    if let Some(p) = &self.vid_file {
                        payload["file"] = file_json(&p.nama, &p.bytes);
                    }
                    self.vid_card.start(ToolKind::Vidanim, payload);
                }
            }
            self.vid_card.status_ui(ui, import_requested);
        });
    }

    fn mesh_ui(
        &mut self,
        ui: &mut egui::Ui,
        w: f32,
        pick_requested: &mut Option<PickKind>,
        import_requested: &mut Option<(String, Vec<u8>)>,
    ) {
        let running = self.mesh_card.running();
        Self::glass(ui, w, |ui| {
            Self::card_title(
                ui,
                "Mesh3D",
                "Gambar jadi mesh 3D bertekstur (background dibuang + upscale di server). Hasil GLB/OBJ/FBX bisa diimpor ke place.",
            );
            let (want_pick, want_clear) =
                Self::picked_row(ui, &self.mesh_file, running, "Pilih gambar");
            if want_pick {
                *pick_requested = Some(PickKind::MeshImage);
            }
            if want_clear {
                self.mesh_file = None;
            }
            ui.add_space(10.0);
            ui.label(
                RichText::new("Nama file hasil")
                    .size(12.5)
                    .color(theme::text_dim()),
            );
            ui.add_space(4.0);
            ui.add_enabled(
                !running,
                egui::TextEdit::singleline(&mut self.mesh_name)
                    .hint_text("Contoh: pedang-api")
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(10.0);
            ui.label(
                RichText::new("Format hasil")
                    .size(12.5)
                    .color(theme::text_dim()),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                for (f, label) in [
                    (MeshFormat::Glb, "GLB"),
                    (MeshFormat::Obj, "OBJ"),
                    (MeshFormat::Fbx, "FBX"),
                ] {
                    if Self::chip(ui, self.mesh_format == f, label, running) {
                        self.mesh_format = f;
                    }
                }
            });
            if Self::run_button(ui, "Buat Mesh 3D", running) {
                match &self.mesh_file {
                    None => {
                        self.mesh_card.notice =
                            Some("Pilih gambar dulu ya.".into());
                    }
                    Some(p) => {
                        let payload = serde_json::json!({
                            "name": self.mesh_name.trim(),
                            "format": self.mesh_format.as_str(),
                            "file": file_json(&p.nama, &p.bytes),
                        });
                        self.mesh_card.start(ToolKind::Mesh3d, payload);
                    }
                }
            }
            self.mesh_card.status_ui(ui, import_requested);
        });
    }

    fn img_ui(
        &mut self,
        ui: &mut egui::Ui,
        w: f32,
        pick_requested: &mut Option<PickKind>,
        import_requested: &mut Option<(String, Vec<u8>)>,
    ) {
        let running = self.img_card.running();
        Self::glass(ui, w, |ui| {
            Self::card_title(
                ui,
                "3DImage",
                "Gambar atau prompt teks jadi model 3D bertekstur penuh (GLB). Fast paling cepat, Ultra PBR paling detail tapi paling lama.",
            );
            let (want_pick, want_clear) =
                Self::picked_row(ui, &self.img_file, running, "Pilih gambar");
            if want_pick {
                *pick_requested = Some(PickKind::ImgImage);
            }
            if want_clear {
                self.img_file = None;
            }
            ui.add_space(10.0);
            ui.label(
                RichText::new("Atau prompt teks")
                    .size(12.5)
                    .color(theme::text_dim()),
            );
            ui.add_space(4.0);
            ui.add_enabled(
                !running,
                egui::TextEdit::multiline(&mut self.img_prompt)
                    .hint_text("Contoh: a cute robot cat, game asset")
                    .desired_width(f32::INFINITY)
                    .desired_rows(2),
            );
            ui.add_space(10.0);
            ui.label(
                RichText::new("Preset kualitas")
                    .size(12.5)
                    .color(theme::text_dim()),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                for p in [Preset::Fast, Preset::High, Preset::Ultra] {
                    if Self::chip(ui, self.img_preset == p, p.label(), running) {
                        self.img_preset = p;
                    }
                }
            });
            if Self::run_button(ui, "Buat Model 3D", running) {
                let prompt = self.img_prompt.trim().to_string();
                if prompt.is_empty() && self.img_file.is_none() {
                    self.img_card.notice = Some(
                        "Pilih gambar atau tulis prompt dulu ya.".into(),
                    );
                } else {
                    let mut payload = serde_json::json!({
                        "preset": self.img_preset.as_str(),
                    });
                    if !prompt.is_empty() {
                        payload["prompt"] = serde_json::json!(prompt);
                    }
                    if let Some(p) = &self.img_file {
                        payload["file"] = file_json(&p.nama, &p.bytes);
                    }
                    self.img_card.start(ToolKind::Image3d, payload);
                }
            }
            self.img_card.status_ui(ui, import_requested);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_accepts_fraction_and_percent() {
        assert_eq!(progress_of(&serde_json::json!({"progress": 0.5})), Some(0.5));
        assert_eq!(progress_of(&serde_json::json!({"progress": 50})), Some(0.5));
        assert_eq!(progress_of(&serde_json::json!({})), None);
    }

    #[test]
    fn result_file_reads_common_shapes() {
        let j = serde_json::json!({"status":"done","result":{"downloadUrl":"https://x.test/a.glb","name":"a.glb"}});
        let (url, name) = result_file(&j).unwrap();
        assert_eq!(url.as_deref(), Some("https://x.test/a.glb"));
        assert_eq!(name.as_deref(), Some("a.glb"));
        assert_eq!(name_from_url("https://x.test/dir/b.rbxmx?sig=1"), "b.rbxmx");
        assert!(importable("b.rbxmx") && importable("a.GLB") && !importable("v.mp4"));
    }

    #[test]
    fn oversized_and_wrong_type_picks_are_rejected() {
        let mut t = Tools::default();
        t.set_picked(PickKind::MeshImage, "a.txt".into(), vec![0; 10]);
        assert!(t.mesh_file.is_none() && t.mesh_card.notice.is_some());
        t.set_picked(
            PickKind::VidVideo,
            "big.mp4".into(),
            vec![0; MAX_FILE_BYTES + 1],
        );
        assert!(t.vid_file.is_none() && t.vid_card.notice.is_some());
        t.set_picked(PickKind::MeshImage, "ok.png".into(), vec![0; 10]);
        assert!(t.mesh_file.is_some());
    }
}
