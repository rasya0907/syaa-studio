//! v14.1: stable per-Roblox-account MCP endpoint + user-chosen Kode MCP,
//! stored on Syaa Hub's relay server (`mcp.syahub.biz.id`).
//!
//! Design (syaa): every account has a stable MCP URL, a Kode MCP the person
//! sets themselves (custom or generated, like a password), and a token.
//! The code is the bridge: AI clients connect with URL + `X-MCP-Code` +
//! bearer token, and reclaiming after a reinstall needs the same account
//! login + the same code. Changing the code kills the old code immediately
//! and rotates the token. The server stores only a scrypt hash of the code.
//! No Roblox cookie/session ever leaves the app for this.

use serde_json::{json, Value as J};

#[derive(Clone, Debug)]
pub enum AccountResult {
    /// Claim/reclaim/regenerate/change-code: adopt slug + token (+ code the
    /// person just typed, so the panel can show/copy it masked).
    Adopted {
        user_id: u64,
        slug: String,
        endpoint: String,
        token: String,
        code: Option<String>,
        created: bool,
    },
    /// No account yet: the person must set their Kode MCP first.
    NeedsCodeSet { user_id: u64 },
    /// Existing Kode MCP verified against the relay (no token rotation);
    /// caller stores it locally so the panel can show/copy it.
    CodeVerified { code: String },
    /// Account already claimed; manual Kode MCP fallback (auto failed).
    ProofRequired { user_id: u64 },
    /// Auto-reclaim failed; show the error + manual fallback form.
    AutoFailed { user_id: u64, error: String },
    Error(String),
}

fn origin() -> String {
    std::env::var("RUSTUDIO_MCP_PUBLIC_ORIGIN")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://mcp.syahub.biz.id".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn post(path: &str, body: &J) -> Result<(u16, J), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .http_status_as_error(false)
        .user_agent(concat!("SyaaStudio/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent();
    let url = format!("{}{path}", origin());
    let mut resp = agent
        .post(&url)
        .header("Content-Type", "application/json")
        .send(body.to_string().as_bytes())
        .map_err(|e| format!("{e}"))?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .map_err(|e| format!("{e}"))?;
    let value = serde_json::from_str(&text).unwrap_or(J::Null);
    Ok((status, value))
}

#[cfg(target_arch = "wasm32")]
fn post(_path: &str, _body: &J) -> Result<(u16, J), String> {
    Err("account registry is native-only for now".to_string())
}

fn adopt(user_id: u64, v: &J, code: Option<String>) -> AccountResult {
    let slug = v["slug"].as_str().unwrap_or_default().to_string();
    let token = v["token"].as_str().unwrap_or_default().to_string();
    if slug.len() != 20 || token.len() < 16 {
        return AccountResult::Error("relay returned an incomplete account".to_string());
    }
    AccountResult::Adopted {
        user_id,
        endpoint: v["endpoint"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| format!("{}/__mcp/u/{slug}", origin())),
        slug,
        token,
        code,
        created: v["created"].as_bool().unwrap_or(false),
    }
}

fn err(status: u16, v: &J) -> AccountResult {
    AccountResult::Error(format!(
        "relay HTTP {status}: {}",
        v["error"].as_str().unwrap_or("unknown")
    ))
}

/// v16 auto flow (syaa: login = address appears, no re-setup): probe, and
/// when the account already has a stable address, reclaim it automatically
/// (slug + rotated token; the Kode MCP is unchanged and never sent by the
/// server, AI connect still requires it). Manual code entry is only the
/// fallback when this fails.
pub fn probe(user_id: u64, username: &str) -> AccountResult {
    match post("/__mcp_account/status", &json!({ "user_id": user_id.to_string() })) {
        Ok((200, v)) if v["status"].as_str() == Some("exists") => {
            reclaim_auto(user_id, username)
        }
        Ok((200, _)) => AccountResult::NeedsCodeSet { user_id },
        Ok((status, v)) => err(status, &v),
        Err(e) => AccountResult::Error(e),
    }
}

/// Auto-reclaim after reinstall/login: no typing. Token rotates; the old
/// token and paired OAuth clients die, the Kode MCP stays the same.
pub fn reclaim_auto(user_id: u64, username: &str) -> AccountResult {
    match post(
        "/__mcp_account/reclaim_auto",
        &json!({ "user_id": user_id.to_string(), "username": username }),
    ) {
        Ok((200, v)) => adopt(user_id, &v, None),
        Ok((404, _)) => AccountResult::NeedsCodeSet { user_id },
        Ok((status, v)) => AccountResult::AutoFailed {
            user_id,
            error: format!(
                "relay HTTP {status}: {}",
                v["error"].as_str().unwrap_or("unknown")
            ),
        },
        Err(e) => AccountResult::AutoFailed { user_id, error: e },
    }
}

/// First claim: the person sets their own Kode MCP (min 8 chars, custom or
/// generated in the panel). Server stores only its scrypt hash.
pub fn claim(user_id: u64, username: &str, code: &str) -> AccountResult {
    match post(
        "/__mcp_account/claim",
        &json!({ "user_id": user_id.to_string(), "username": username, "code": code }),
    ) {
        Ok((200, v)) => adopt(user_id, &v, Some(code.to_string())),
        Ok((403, _)) => AccountResult::ProofRequired { user_id },
        Ok((status, v)) => err(status, &v),
        Err(e) => AccountResult::Error(e),
    }
}

/// Reclaim after reinstall: same account login + the Kode MCP. The address
/// stays, the token rotates.
pub fn reclaim(user_id: u64, username: &str, code: &str) -> AccountResult {
    match post(
        "/__mcp_account/claim",
        &json!({
            "user_id": user_id.to_string(),
            "username": username,
            "proof": { "type": "code", "code": code },
        }),
    ) {
        Ok((200, v)) => adopt(user_id, &v, Some(code.to_string())),
        Ok((403, _)) => AccountResult::Error("Kode MCP rejected".to_string()),
        Ok((status, v)) => err(status, &v),
        Err(e) => AccountResult::Error(e),
    }
}

/// Rotate the token only (endpoint + code stay). Proof is the current
/// token; the relay also revokes paired OAuth clients for this endpoint.
pub fn regenerate(user_id: u64, current_token: &str) -> AccountResult {
    match post(
        "/__mcp_account/regenerate",
        &json!({
            "user_id": user_id.to_string(),
            "proof": { "type": "token", "token": current_token },
        }),
    ) {
        Ok((200, v)) => adopt(user_id, &v, None),
        Ok((403, _)) => AccountResult::Error("current token rejected by relay".to_string()),
        Ok((status, v)) => err(status, &v),
        Err(e) => AccountResult::Error(e),
    }
}

/// Change the Kode MCP (custom typed or generated). Proof is the old code,
/// or the current token when the code is forgotten but this install still
/// holds the token. Old code dies immediately; token rotates too, so AIs
/// must be updated with the new code + token.
pub fn change_code(user_id: u64, proof: &J, new_code: &str) -> AccountResult {
    match post(
        "/__mcp_account/change_code",
        &json!({
            "user_id": user_id.to_string(),
            "proof": proof,
            "new_code": new_code,
        }),
    ) {
        Ok((200, v)) => adopt(user_id, &v, Some(new_code.to_string())),
        Ok((403, _)) => AccountResult::Error("old Kode MCP rejected".to_string()),
        Ok((status, v)) => err(status, &v),
        Err(e) => AccountResult::Error(e),
    }
}

/// Verify an existing Kode MCP without rotating anything: one MCP
/// `initialize` against the account endpoint with token + X-MCP-Code,
/// exactly like an AI client connecting. Only a relay-accepted code is
/// stored locally by the caller, so a typo can never be saved as truth.
pub fn verify_code(slug: &str, token: &str, code: &str) -> AccountResult {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (slug, token, code);
        return AccountResult::Error("account registry is native-only for now".to_string());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(20)))
            .http_status_as_error(false)
            .user_agent(concat!("SyaaStudio/", env!("CARGO_PKG_VERSION")))
            .build()
            .new_agent();
        let url = format!("{}/__mcp/u/{slug}", origin());
        let body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "Syaa Studio (cek kode)", "version": "1.0" }
            }
        });
        match agent
            .post(&url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("Authorization", &format!("Bearer {token}"))
            .header("X-MCP-Code", code)
            .send(body.to_string().as_bytes())
        {
            Ok(resp) => match resp.status().as_u16() {
                200 | 202 => AccountResult::CodeVerified { code: code.to_string() },
                401 | 403 => AccountResult::Error(
                    "Kode MCP ditolak relay. Cek lagi kodenya, atau pakai Ganti Kode MCP di bawah.".to_string(),
                ),
                other => AccountResult::Error(format!("relay HTTP {other} saat cek kode")),
            },
            Err(e) => AccountResult::Error(format!("tidak bisa cek kode ke relay: {e}")),
        }
    }
}
