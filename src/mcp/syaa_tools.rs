//! MCP Tools AI Syaa Studio: `animate_character`, `mesh3d_from_image`,
//! `image_to_3d`. Sama seperti UI Settings > Tools AI (src/syaa_tools.rs):
//! job async ke gerbang syaastudio.vercel.app, worker di server bot,
//! tidak ada key rahasia di aplikasi. Hasil yang formatnya didukung
//! langsung diimpor ke place (satu undo step) kecuali `import: false`.
//!
//! Must-test tetap berlaku: sesudah tool ini, AI wajib playtest +
//! read_output + screenshot sebelum bilang berhasil.

use rustudio_core::time::Duration;
use serde_json::{json, Value as J};

use super::exec::s;
use super::server::ToolResult;
use super::{Op, Step};
use crate::app::Editor;
use crate::syaa_tools::{file_json, run_job, JobError, ToolKind};

const MAX_DATA: usize = 3 * 1024 * 1024;

fn inline_file(a: &J) -> Result<Option<serde_json::Value>, String> {
    let Some(data) = s(a, "data") else {
        return Ok(None);
    };
    let name = s(a, "name").ok_or(
        "\"data\" needs \"name\": the file name with its extension, as \"dance.mp4\" or \"cat.png\"",
    )?;
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
    if data.bytes().filter(|b| !b.is_ascii_whitespace()).count()
        > MAX_DATA.div_ceil(3) * 4
    {
        return Err(format!(
            "{name} is over the {} MiB the Tools AI gateway takes; use a link instead (tiktok_url / image_url)",
            MAX_DATA >> 20
        ));
    }
    let bytes = rustudio_core::asset_import::decode_base64(data)
        .ok_or("\"data\" isn't valid base64")?;
    if bytes.len() > MAX_DATA {
        return Err(format!(
            "{name} is over the {} MiB the Tools AI gateway takes; use a link instead",
            MAX_DATA >> 20
        ));
    }
    Ok(Some(file_json(name, &bytes)))
}

fn https_url(a: &J, keys: &[&str]) -> Result<Option<String>, String> {
    for k in keys {
        if let Some(u) = s(a, k) {
            let u = u.trim();
            if !u.is_empty() {
                if !u.starts_with("https://") {
                    return Err(format!("\"{k}\" must start with https://"));
                }
                return Ok(Some(u.to_string()));
            }
        }
    }
    Ok(None)
}

impl Editor {
    pub(super) fn mcp_syaa_tool(&mut self, tool: &str, a: &J) -> Result<Step, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (tool, a);
            return Err(
                "Tools AI are not available in the web version; use the Android/iOS app."
                    .into(),
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (kind, payload) = match tool {
                "animate_character" => {
                    let link = https_url(a, &["tiktok_url", "video_url", "url"])?;
                    let file = inline_file(a)?;
                    if link.is_none() && file.is_none() {
                        return Err(
                            "Pass \"tiktok_url\" (a TikTok link, 1 person, max 20s) or \"data\"+\"name\" (a video file, max 3 MiB)"
                                .into(),
                        );
                    }
                    let mut p = json!({ "name": s(a, "animation_name").unwrap_or("") });
                    if let Some(u) = link {
                        p["tiktokUrl"] = json!(u);
                    }
                    if let Some(f) = file {
                        p["file"] = f;
                    }
                    if let Some(u) = s(a, "username") {
                        p["username"] = json!(u);
                    }
                    (ToolKind::Vidanim, p)
                }
                "mesh3d_from_image" => {
                    let format = s(a, "format").unwrap_or("glb").to_ascii_lowercase();
                    if !["glb", "obj", "fbx"].contains(&format.as_str()) {
                        return Err("\"format\" must be \"glb\", \"obj\" or \"fbx\"".into());
                    }
                    let url = https_url(a, &["image_url", "url"])?;
                    let file = inline_file(a)?;
                    if url.is_none() && file.is_none() {
                        return Err(
                            "Pass \"data\"+\"name\" (an image, max 3 MiB) or \"image_url\""
                                .into(),
                        );
                    }
                    let mut p = json!({
                        "name": s(a, "output_name").unwrap_or(""),
                        "format": format,
                    });
                    if let Some(u) = url {
                        p["imageUrl"] = json!(u);
                    }
                    if let Some(f) = file {
                        p["file"] = f;
                    }
                    (ToolKind::Mesh3d, p)
                }
                "image_to_3d" => {
                    let preset = s(a, "preset").unwrap_or("fast").to_ascii_lowercase();
                    if !["fast", "high", "ultra"].contains(&preset.as_str()) {
                        return Err(
                            "\"preset\" must be \"fast\", \"high\" or \"ultra\"".into(),
                        );
                    }
                    let prompt = s(a, "prompt").unwrap_or("").trim().to_string();
                    let url = https_url(a, &["image_url", "url"])?;
                    let file = inline_file(a)?;
                    if prompt.is_empty() && url.is_none() && file.is_none() {
                        return Err(
                            "Pass \"prompt\" (text to 3D), or \"data\"+\"name\" / \"image_url\" (image to 3D)"
                                .into(),
                        );
                    }
                    let mut p = json!({ "preset": preset });
                    if !prompt.is_empty() {
                        p["prompt"] = json!(prompt);
                    }
                    if let Some(u) = url {
                        p["imageUrl"] = json!(u);
                    }
                    if let Some(f) = file {
                        p["file"] = f;
                    }
                    (ToolKind::Image3d, p)
                }
                _ => return Err(format!("Unknown tool {tool}")),
            };
            let import = a.get("import").and_then(|v| v.as_bool()).unwrap_or(true);
            let parent = match s(a, "parent") {
                Some(p) => self.mcp_resolve(p)?,
                None => self.game.doc.workspace().ok_or("no Workspace")?,
            };
            let target = self.import_target_kind(parent);
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::Builder::new()
                .name(format!("syaa-tools-mcp-{}", kind.slug()))
                .spawn(move || {
                    let result = run_job(kind, payload, |_, _| {}).map_err(|e| match e {
                        JobError::WaitingServer(m) => format!(
                            "Tools AI server is not active yet, so nothing was created. Tell the user honestly and do not claim success. ({m})"
                        ),
                        JobError::Failed(m) => m,
                    });
                    let result = result.and_then(|mut out| {
                        if import {
                            if let Some((nama, bytes)) = &out.file {
                                let ext = nama
                                    .rsplit('.')
                                    .next()
                                    .unwrap_or("")
                                    .to_ascii_lowercase();
                                if [
                                    "rbxmx", "rbxm", "glb", "gltf", "obj", "fbx",
                                    "mesh", "zip",
                                ]
                                .contains(&ext.as_str())
                                {
                                    out.dom = Some(
                                        rustudio_core::asset_import::import_local_bytes(
                                            nama, bytes, None, target,
                                        )
                                        .map_err(|e| {
                                            format!(
                                                "Job {} finished but importing {nama} failed: {e}",
                                                out.job_id
                                            )
                                        })?,
                                    );
                                }
                            }
                        }
                        Ok(out)
                    });
                    let _ = tx.send(result);
                })
                .map_err(|e| format!("Could not start the Tools AI job: {e}"))?;
            Ok(Step::Wait(
                Op::SyaaTool {
                    rx,
                    parent,
                    doc_id: self.game.doc.id,
                    name: kind.label().to_string(),
                },
                Duration::from_secs(13 * 60),
            ))
        }
    }
}

impl Editor {
    /// Job Tools AI selesai: impor hasil (bila ada dom-nya) dan
    /// laporkan jujur + pengingat must-test.
    pub(super) fn mcp_finish_syaa_tool(
        &mut self,
        mut out: crate::syaa_tools::JobOutcome,
        parent: rbx_dom_weak::types::Ref,
        doc_id: u64,
        name: &str,
    ) -> ToolResult {
        let file_name = out.file.as_ref().map(|(n, _)| n.clone());
        let mut body = json!({
            "tool": name,
            "job_id": out.job_id,
            "status": "done",
            "file": file_name,
            "preview_url": out.preview_url,
            "imported": false,
            "must_test": "MANDATORY: playtest the result (play + send_input), read_output for errors, and screenshot to verify visually before claiming it works. Ask the user if anything is missing or needs a decision.",
        });
        if let Some(dom) = out.dom.take() {
            let label = file_name.as_deref().unwrap_or(name);
            match self.mcp_paste_import(dom, parent, doc_id, label) {
                Ok(r) => {
                    if let Some(text) = r.content[0]["text"].as_str() {
                        if let Ok(v) = serde_json::from_str::<J>(text) {
                            body["import"] = v;
                        }
                    }
                    body["imported"] = json!(true);
                }
                Err(e) => {
                    return ToolResult::error(format!(
                        "{name} job {} finished but importing the result failed: {e}",
                        out.job_id
                    ));
                }
            }
        } else if out.file.is_some() {
            body["note"] = json!(
                "Result file downloaded but not imported (import: false or unsupported format)."
            );
        } else {
            body["note"] = json!("Server finished without a result file.");
        }
        ToolResult::json(&body)
    }
}
