//! Sign in through the default browser with Roblox's Quick Sign-in (the
//! "cross-device login" the Roblox app uses): rustudio asks for a short code,
//! the person enters it at [`CONFIRM_URL`] in any browser signed in to
//! Roblox, and once they confirm, the code and its private key are traded for
//! a `.ROBLOSECURITY` session of rustudio's own. The browser's own cookie is
//! never read.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::{session::session_agent, Result};

static APP_SUSPENDED: AtomicBool = AtomicBool::new(false);

/// Informs the Quick Sign-in poller whether the mobile host activity is
/// currently backgrounded (`suspended()` / `resumed()`). On Android, OEMs
/// restrict background DNS/network access as soon as the user switches to
/// Chrome to enter the code; pausing polling until resume avoids burning
/// through retries with `No address associated with hostname`.
pub fn set_app_suspended(suspended: bool) {
    APP_SUSPENDED.store(suspended, Ordering::Relaxed);
}

/// Where the person types the code (roblox.com asks them to log in first if
/// that browser isn't signed in).
pub const CONFIRM_URL: &str = "https://www.roblox.com/crossdevicelogin/ConfirmCode";

const CREATE: &str = "https://apis.roblox.com/auth-token-service/v1/login/create";
const STATUS: &str = "https://apis.roblox.com/auth-token-service/v1/login/status";
const LOGIN: &str = "https://auth.roblox.com/v2/login";
const COOKIE: &str = ".ROBLOSECURITY";

/// A pending Quick Sign-in. `private_key` proves this client asked for the
/// code; it never leaves this process except to Roblox.
pub struct QuickLogin {
    pub code: String,
    private_key: String,
}

impl std::fmt::Debug for QuickLogin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QuickLogin").field("code", &self.code).finish_non_exhaustive()
    }
}

/// Where the code is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickStatus {
    /// Waiting for someone to enter it.
    Created,
    /// Entered; the browser is asking that account to confirm.
    UserLinked(Option<String>),
    /// Confirmed: [`QuickLogin::finish`] gets the session.
    Validated,
    /// Turned down in the browser.
    Cancelled,
    /// Ran out of time (codes last a few minutes).
    Expired,
}

fn err(msg: impl Into<String>) -> crate::Error {
    crate::Error(msg.into())
}

fn post(agent: &ureq::Agent, url: &str, body: &serde_json::Value, csrf: Option<&str>) -> Result<ureq::http::Response<ureq::Body>> {
    let mut req = agent.post(url).header("Content-Type", "application/json").header("Accept", "application/json");
    if let Some(t) = csrf {
        req = req.header("x-csrf-token", t);
    }
    Ok(req.send(body.to_string().as_bytes())?)
}

/// POSTs `body`, retrying once with the `x-csrf-token` a 403 hands back
/// (every one of these endpoints wants one, signed in or not).
fn call(agent: &ureq::Agent, url: &str, body: &serde_json::Value) -> Result<(u16, String)> {
    let r = post(agent, url, body, None)?;
    let token = r.headers().get("x-csrf-token").and_then(|v| v.to_str().ok()).map(str::to_owned);
    match token {
        Some(t) if r.status().as_u16() == 403 => Ok(read(post(agent, url, body, Some(&t))?)),
        _ => Ok(read(r)),
    }
}

fn read(mut r: ureq::http::Response<ureq::Body>) -> (u16, String) {
    let status = r.status().as_u16();
    let text = r.body_mut().with_config().limit(1 << 20).read_to_string().unwrap_or_default();
    (status, text)
}

/// Roblox's first error message in a reply, if any.
fn roblox_error(text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    v.get("errors")?.get(0)?.get("message")?.as_str().map(str::to_owned)
}

impl QuickLogin {
    /// Asks Roblox for a new code.
    pub fn start() -> Result<QuickLogin> {
        let (status, text) = call(&session_agent(), CREATE, &serde_json::json!({}))?;
        if status != 200 {
            return Err(err(format!(
                "Roblox belum memberi kode masuk (HTTP {status}{}). Coba lagi sebentar lagi.",
                roblox_error(&text).map(|m| format!(": {m}")).unwrap_or_default()
            )));
        }
        let v: serde_json::Value = serde_json::from_str(&text)?;
        let field = |k: &str| v.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(str::to_owned);
        match (field("code"), field("privateKey")) {
            (Some(code), Some(private_key)) => Ok(QuickLogin { code, private_key }),
            _ => Err(err("Balasan Roblox tidak berisi kode masuk. Coba lagi.")),
        }
    }

    fn body(&self) -> serde_json::Value {
        serde_json::json!({ "code": self.code, "privateKey": self.private_key })
    }

    /// Where the code is now.
    pub fn status(&self) -> Result<QuickStatus> {
        let (status, text) = call(&session_agent(), STATUS, &self.body())?;
        if status == 400 || status == 404 {
            // An unknown code is an expired one.
            return Ok(QuickStatus::Expired);
        }
        if status != 200 {
            return Err(err(format!("Pengecekan kode masuk ke Roblox gagal (HTTP {status}). Tetap di jaringan yang sama, nanti dicoba lagi otomatis.")));
        }
        let v: serde_json::Value = serde_json::from_str(&text)?;
        match v.get("status").and_then(|s| s.as_str()).unwrap_or("") {
            "UserLinked" => Ok(QuickStatus::UserLinked(
                v.get("accountName").and_then(|s| s.as_str()).filter(|s| !s.is_empty()).map(str::to_owned),
            )),
            "Validated" => Ok(QuickStatus::Validated),
            "Cancelled" => Ok(QuickStatus::Cancelled),
            "Created" => Ok(QuickStatus::Created),
            // A status we do not know yet is a transient/transition state,
            // not proof the code expired: surface it as a retryable error so
            // `wait` backs off and polls again instead of cancelling login.
            other => Err(err(format!(
                "Status kode masuk belum dikenal ({other:?}). Tetap di jaringan yang sama, nanti dicoba lagi otomatis."
            ))),
        }
    }

    /// One attempt at trading a confirmed code for a session. The bool in
    /// the error says whether another attempt is worthwhile: Roblox binds a
    /// confirmed code to the network it was confirmed from, and on iOS the
    /// first exchange after returning from Safari often lands on a changed
    /// network (Wi-Fi/cellular switch, Private Relay, a stale socket) and
    /// answers 403 "The network changed during sign-in". Roblox asks for a new code
    /// then, so only one quick retry is worthwhile before failing fast.
    fn finish_once(&self) -> std::result::Result<String, (crate::Error, usize)> {
        // A fresh agent per attempt: no pooled connection from before the
        // app was backgrounded, whose source address may be the old network.
        let agent = session_agent();
        let body = serde_json::json!({ "ctype": "AuthToken", "cvalue": self.code, "password": self.private_key });
        let mut csrf: Option<String> = None;
        for _ in 0..2 {
            let r = match post(&agent, LOGIN, &body, csrf.as_deref()) {
                Ok(r) => r,
                // A transport failure here (socket cut while switching
                // apps) is exactly the transient case worth retrying.
                Err(e) => return Err((e, 6)),
            };
            let fresh = r.headers().get("x-csrf-token").and_then(|v| v.to_str().ok()).map(str::to_owned);
            let cookie = r
                .headers()
                .get_all("set-cookie")
                .iter()
                .filter_map(|v| v.to_str().ok())
                .find_map(|c| {
                    let (name, rest) = c.split_once('=')?;
                    let value = rest.split(';').next()?.trim();
                    (name.trim() == COOKIE && !value.is_empty()).then(|| value.to_owned())
                });
            let challenged = r.headers().contains_key("rblx-challenge-id");
            let (status, text) = read(r);
            if let Some(c) = cookie {
                return Ok(c);
            }
            if status == 403 && fresh.is_some() && fresh != csrf && !challenged {
                csrf = fresh;
                continue;
            }
            if challenged {
                return Err((err("Roblox minta verifikasi tambahan untuk masuk ini. Selesaikan verifikasi di browser, lalu coba masuk lagi."), 0));
            }
            let network_changed = status == 403
                && roblox_error(&text).is_some_and(|m| m.to_ascii_lowercase().contains("network changed"));
            // 403 network-changed: Roblox says start again with a new code,
            // so the confirmed code is likely dead. At most 2 quick total
            // attempts (one retry in case the network just settled), then
            // fail fast asking for a new code instead of burning ~33s.
            // 429/5xx are genuinely transient: more attempts, with backoff.
            let max_attempts = if network_changed {
                2
            } else if status == 429 || status >= 500 {
                6
            } else {
                0
            };
            let msg = if network_changed {
                "Jaringan berubah saat masuk, jadi Roblox menolak kode ini. Minta kode baru dan tetap di jaringan yang sama (jangan ganti Wi-Fi/data/VPN/Private Relay) dari awal sampai selesai.".to_string()
            } else {
                format!(
                    "Roblox belum menyelesaikan masuk (HTTP {status}{}). Coba lagi sebentar lagi.",
                    roblox_error(&text).map(|m| format!(": {m}")).unwrap_or_default()
                )
            };
            return Err((err(msg), max_attempts));
        }
        Err((err("Roblox terus menolak kode masuk. Coba lagi dengan kode baru."), 2))
    }

    /// Trades a confirmed code for a session: the `.ROBLOSECURITY` value.
    /// Retries transient refusals (429, 5xx, transport cuts; 403
    /// network-changed only once, fast) waiting out app suspension so
    /// polling/exchange resumes when the app returns to the foreground.
    pub fn finish(&self) -> Result<String> {
        self.finish_retry(&|| false)
    }

    fn finish_retry(&self, stop: &dyn Fn() -> bool) -> Result<String> {
        let mut last: Option<crate::Error> = None;
        let mut max_attempts = 6usize;
        let mut attempt = 0usize;
        while attempt < max_attempts {
            if attempt > 0 {
                // Quick retry first (network may just have settled), then
                // exponential backoff for 429/5xx/transport failures. Pause
                // entirely while backgrounded so attempts are not burned in
                // Safari. 250ms units: 1s, 2s, 4s, 8s, 16s.
                let units = (4usize << (attempt - 1).min(4)).min(64);
                let mut waited = 0;
                while waited < units {
                    if stop() {
                        return Err(err("Masuk dibatalkan."));
                    }
                    if !APP_SUSPENDED.load(Ordering::Relaxed) {
                        waited += 1;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
            match self.finish_once() {
                Ok(c) => return Ok(c),
                Err((e, 0)) => return Err(e),
                Err((e, cap)) => {
                    max_attempts = max_attempts.min(cap.max(attempt + 1));
                    last = Some(e);
                }
            }
            attempt += 1;
        }
        Err(last.unwrap_or_else(|| err("Roblox belum menyelesaikan masuk. Coba lagi dengan kode baru.")))
    }

    /// Checks every couple of seconds until the code is confirmed, turned
    /// down, expired, or `stop` says to give up; `on_status` hears each
    /// change. The session value on success, None if it ended without one
    /// (the reason went to `on_status`).
    pub fn wait(&self, stop: &dyn Fn() -> bool, on_status: &mut dyn FnMut(&QuickStatus)) -> Result<Option<String>> {
        let mut last = QuickStatus::Created;
        let mut consecutive_errs = 0u32;
        // Roblox quick-login codes live ~5 minutes; on mobile, transient DNS /
        // socket errors while switching to/from the browser should not abort
        // the login flow after 10 seconds.
        let max_errs: u32 = if cfg!(any(target_os = "android", target_os = "ios")) { 30 } else { 5 };
        loop {
            if stop() {
                return Ok(None);
            }
            if APP_SUSPENDED.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
            let now = match self.status() {
                Ok(s) => {
                    consecutive_errs = 0;
                    s
                }
                Err(e) => {
                    // Switching to Chrome / Safari / Roblox app on mobile suspends
                    // sockets or cuts background DNS. Retry until the user returns
                    // (or the code lifetime elapses) before surfacing the error.
                    if APP_SUSPENDED.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(250));
                        continue;
                    }
                    consecutive_errs += 1;
                    if consecutive_errs >= max_errs {
                        return Err(e);
                    }
                    // Exponential backoff, longer on 429 so we stop feeding
                    // the rate limit: 2s, 4s, 8s, 16s, then 30s cap
                    // (429 starts at 8s). 250ms units.
                    let msg = e.to_string();
                    let base: u32 = if msg.contains("429") { 32 } else { 8 };
                    let units = (base << (consecutive_errs - 1).min(4)).min(120);
                    for _ in 0..units {
                        if stop() {
                            return Ok(None);
                        }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    continue;
                }
            };
            if now != last {
                on_status(&now);
                last = now.clone();
            }
            match now {
                QuickStatus::Validated => {
                    return match self.finish_retry(stop) {
                        Ok(c) => Ok(Some(c)),
                        Err(_) if stop() => Ok(None),
                        Err(e) => Err(e),
                    }
                }
                QuickStatus::Cancelled | QuickStatus::Expired => return Ok(None),
                _ => {}
            }
            // Short sleeps so Cancel and app-resume take effect quickly.
            for _ in 0..8 {
                if stop() {
                    return Ok(None);
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn network_changed_is_the_retryable_403() {
        let text = r#"{"errors":[{"message":"The network changed during sign-in. Please start sign-in again with a new code"}]}"#;
        assert!(super::roblox_error(text)
            .is_some_and(|m| m.to_ascii_lowercase().contains("network changed")));
    }
}
