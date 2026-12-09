//! Debug mode support: redaction, masking, the structured
//! trace ring, and the debug-bundle builder.
//!
//! Hard rules (enforced by tests): nothing in this module ever
//! emits session keys, API keys, pairing codes, tokens, or full
//! phone numbers. Message bodies live only in the local trace
//! ring's `body` field (visible in the inspector while debug
//! mode is on) and reach an exported bundle ONLY when the user
//! explicitly opts in.

use std::collections::VecDeque;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

static DEBUG_ON: AtomicBool = AtomicBool::new(false);

/// Turns debug mode on/off for this process. The permission
/// gate and every capability check ignore this flag, a test in
/// the agent crate locks that parity in.
pub fn set_debug(on: bool) {
    DEBUG_ON.store(on, Ordering::Relaxed);
}

/// Masks a phone-like digit run, keeping only the last 2 digits:
/// `+1 555-013-4472` and `+62.812.3456.7890` both mask.
/// Runs shorter than 7 digits are returned unchanged (they are not phone numbers).
#[must_use]
pub(crate) fn mask_phones(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut digits = String::new();
    let mut run = String::new();
    let flush = |run: &str, digits: &str, out: &mut String| {
        if digits.len() >= 7 {
            out.push_str("***");
            out.push_str(&digits[digits.len() - 2..]);
        } else {
            out.push_str(run);
        }
    };
    for ch in text.chars() {
        if ch.is_ascii_digit()
            || matches!(ch, '+' | '(') && run.is_empty()
            || matches!(ch, '-' | ' ' | '.' | '(' | ')') && !run.is_empty()
        {
            run.push(ch);
            if ch.is_ascii_digit() {
                digits.push(ch);
            }
        } else {
            if !run.is_empty() {
                flush(&run, &digits, &mut out);
                run.clear();
                digits.clear();
            }
            out.push(ch);
        }
    }
    if !run.is_empty() {
        flush(&run, &digits, &mut out);
    }
    out
}

/// Byte offset of an ASCII case-insensitive `needle` in `text`,
/// searching from `from`. Byte-wise on purpose: lowercasing the
/// haystack first changes byte lengths for characters such as
/// `\u{130}` (whose lowercase form is longer), which shifts every
/// offset after it and can slice the original string at the
/// wrong place.
fn find_ascii_ci(text: &str, needle: &str, from: usize) -> Option<usize> {
    let b = text.as_bytes();
    let n = needle.as_bytes();
    if from > b.len() || b.len() - from < n.len() {
        return None;
    }
    (from..=b.len() - n.len()).find(|&i| b[i..i + n.len()].eq_ignore_ascii_case(n))
}

/// Redacts secrets from a log line or summary. Applied to every
/// line that reaches a log file, the trace ring, or a bundle.
#[must_use]
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    // sk-... API keys (OpenAI-style) and Bearer tokens.
    while let Some(idx) = rest.find("sk-") {
        out.push_str(&rest[..idx]);
        let tail = &rest[idx..];
        let end = tail
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(tail.len());
        if end >= 8 {
            out.push_str("sk-***");
            rest = &tail[end..];
        } else {
            out.push_str("sk-");
            rest = &tail[3..];
        }
    }
    out.push_str(rest);
    // "Bearer <token>": mask the token itself, not just the
    // prefix. Any run of spaces or tabs may separate the scheme
    // from the token in a pasted header.
    let mut masked_bearer = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(idx) = find_ascii_ci(rest, "bearer", 0) {
        let after = &rest[idx + "bearer".len()..];
        let sep = after.len() - after.trim_start_matches([' ', '\t']).len();
        if sep == 0 {
            // "bearer" glued to other text is not a header.
            masked_bearer.push_str(&rest[..idx + "bearer".len()]);
            rest = after;
            continue;
        }
        let token_start = idx + "bearer".len() + sep;
        let tail = &rest[token_start..];
        let token_end = tail
            .find(|c: char| {
                !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+' | '/' | '=' | '~'))
            })
            .unwrap_or(tail.len());
        masked_bearer.push_str(&rest[..token_start]);
        masked_bearer.push_str("***");
        rest = &tail[token_end..];
    }
    masked_bearer.push_str(rest);
    let out = masked_bearer;
    // GitHub / AWS style tokens.
    let mut out = out;
    for prefix in [
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "AKIA",
        "ASIA",
        "AIza",
        "xoxb-",
        "xoxp-",
        "xoxa-",
        "xoxr-",
        "xoxs-",
        "glpat-",
        "npm_",
        "pypi-",
        "hf_",
        "sk_live_",
        "rk_live_",
        "whsec_",
    ] {
        let mut rebuilt = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(idx) = rest.find(prefix) {
            let tail = &rest[idx..];
            let end = tail
                .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-')))
                .unwrap_or(tail.len());
            rebuilt.push_str(&rest[..idx]);
            rebuilt.push_str(prefix);
            rebuilt.push_str("***");
            rest = &tail[end..];
        }
        rebuilt.push_str(rest);
        out = rebuilt;
    }
    mask_phones(&redact_emails(&redact_url_credentials(&redact_jids(&mask_labelled_secrets(
        &redact_pem_blocks(&out),
    )))))
}

/// Masks labelled secrets wherever they appear: `token=value`,
/// `token: value`, and the quoted JSON form `"token": "value"`
/// all carry the same secret, so the separator and quoting are
/// parsed instead of requiring a literal `key=` spelling.
fn mask_labelled_secrets(text: &str) -> String {
    let mut masked = text.to_owned();
    for key in [
        "pair_code",
        "api_key",
        "apikey",
        "access_token",
        "refresh_token",
        "token",
        "password",
        "passwd",
        "secret",
        "authorization",
        "cookie",
    ] {
        let mut search_from = 0;
        while let Some(pos) = find_ascii_ci(&masked, key, search_from) {
            let after_key = pos + key.len();
            let tail = &masked[after_key..];
            // Optional closing quote, spaces, one separator,
            // spaces, optional opening quote, then the value.
            let mut offset = 0;
            let bytes = tail.as_bytes();
            if bytes.get(offset) == Some(&b'"') {
                offset += 1;
            }
            while matches!(bytes.get(offset), Some(b' ' | b'\t')) {
                offset += 1;
            }
            if !matches!(bytes.get(offset), Some(b'=' | b':')) {
                search_from = after_key;
                continue;
            }
            offset += 1;
            while matches!(bytes.get(offset), Some(b' ' | b'\t')) {
                offset += 1;
            }
            if bytes.get(offset) == Some(&b'"') {
                offset += 1;
            }
            // An Authorization value carries a scheme word
            // first (Bearer, Basic). The credential after it
            // is the secret; masking the scheme alone would
            // leave Basic credentials in the output.
            if key == "authorization" {
                let rest = &tail[offset..];
                for scheme in ["bearer ", "basic "] {
                    if rest.len() > scheme.len()
                        && rest[..scheme.len()].eq_ignore_ascii_case(scheme)
                    {
                        offset += scheme.len();
                        break;
                    }
                }
            }
            let value_start = after_key + offset;
            let value_end = masked[value_start..]
                .find(|c: char| {
                    !(c.is_ascii_alphanumeric()
                        || matches!(c, '-' | '_' | '.' | '+' | '/' | '=' | '~'))
                })
                .map_or(masked.len(), |e| value_start + e);
            if value_end == value_start {
                search_from = value_start;
                continue;
            }
            masked.replace_range(value_start..value_end, "***");
            search_from = value_start + 3;
        }
    }
    // JSON Web Tokens: three base64url segments, the first of
    // which spells the header and starts with eyJ. Mask the
    // whole token, not just the header segment.
    let mut search_from = 0;
    while let Some(pos) = masked[search_from..].find("eyJ") {
        let start = search_from + pos;
        let tail = &masked[start..];
        let end = tail
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
            .unwrap_or(tail.len());
        let token = &tail[..end];
        if token.matches('.').count() == 2 && token.len() >= 20 {
            masked.replace_range(start..start + end, "***");
        }
        search_from = start + 3;
    }
    masked
}

/// Masks PEM private key blocks whole, header to footer: a
/// pasted or logged key must not survive in pieces, and the
/// base64 body alone is the secret even without the markers
/// around it. An unterminated block masks to the end.
fn redact_pem_blocks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("-----BEGIN ") {
        let after = &rest[start..];
        let header_end = after[11..].find("-----").map_or(after.len(), |e| 11 + e);
        if !after[11..header_end].contains("PRIVATE KEY") {
            out.push_str(&rest[..start + 11]);
            rest = &rest[start + 11..];
            continue;
        }
        out.push_str(&rest[..start]);
        out.push_str("-----BEGIN PRIVATE KEY-----***-----END PRIVATE KEY-----");
        rest = match after.find("-----END ") {
            Some(end) => match after[end..].find("-----") {
                Some(close) => &after[end + close + 5..],
                None => "",
            },
            None => "",
        };
    }
    out.push_str(rest);
    out
}

/// Masks the local part of email addresses, keeping the
/// domain as the diagnostic: `***@example.com`. Runs after
/// JID removal, so chat identifiers are already gone whole.
fn redact_emails(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'@' {
            // Domain: labels and dots, ending in a letter TLD.
            let mut j = i + 1;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'.' | b'-'))
            {
                j += 1;
            }
            let domain = &text[i + 1..j];
            let is_email_domain = domain.contains('.')
                && domain.rsplit('.').next().is_some_and(|tld| {
                    tld.len() >= 2 && tld.bytes().all(|b| b.is_ascii_alphabetic())
                });
            // Local part already emitted: pop it if present.
            let local_len = out
                .chars()
                .rev()
                .take_while(|c| {
                    c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '%' | '+')
                })
                .map(char::len_utf8)
                .sum::<usize>();
            if is_email_domain && local_len > 0 {
                out.truncate(out.len() - local_len);
                out.push_str("***@");
                out.push_str(domain);
                i = j;
                continue;
            }
        }
        let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&text[i..i + ch_len]);
        i += ch_len;
    }
    out
}

/// Removes WhatsApp JID shapes whole, local part and domain:
/// masking only the digits would leave `@s.whatsapp.net` or
/// `@g.us` behind, and a shared log or bundle must not carry a
/// chat identifier in any form. The domain must end at a
/// boundary, so an ordinary word that merely starts with a
/// domain spelling is left alone.
fn redact_jids(text: &str) -> String {
    const DOMAINS: &[&str] =
        &["s.whatsapp.net", "hosted.lid", "newsletter", "broadcast", "c.us", "g.us", "lid", "bot"];
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'@' {
            let rest = &text[i + 1..];
            let domain = DOMAINS.iter().find(|d| {
                rest.starts_with(**d)
                    && rest[d.len()..]
                        .chars()
                        .next()
                        .is_none_or(|c| !c.is_ascii_alphanumeric() && !matches!(c, '.' | '-' | '_'))
            });
            if let Some(domain) = domain {
                while out.ends_with(|c: char| {
                    c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '+')
                }) {
                    out.pop();
                }
                out.push_str("***");
                i += 1 + domain.len();
                continue;
            }
        }
        let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&text[i..i + ch_len]);
        i += ch_len;
    }
    out
}

/// Masks the password in a URL authority
/// (`scheme://user:password@host`): download and media URLs in
/// backend errors can carry credentials, and the host alone is
/// the useful diagnostic.
fn redact_url_credentials(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(idx) = rest.find("://") {
        let authority_start = idx + 3;
        let tail = &rest[authority_start..];
        let authority_end =
            tail.find(['/', '?', '#', ' ', '\t', '\n', '"', '\'']).unwrap_or(tail.len());
        let authority = &tail[..authority_end];
        out.push_str(&rest[..authority_start]);
        match authority.rfind('@') {
            Some(at) if authority[..at].contains(':') => {
                let colon = authority[..at].find(':').unwrap_or(at);
                out.push_str(&authority[..=colon]);
                out.push_str("***");
                out.push_str(&authority[at..]);
            }
            _ => out.push_str(authority),
        }
        rest = &tail[authority_end..];
    }
    out.push_str(rest);
    out
}

/// Longest byte run buffered while waiting for a line's newline
/// before the scrubbed buffer is flushed as one chunk. Real log
/// lines are far shorter; this only bounds memory against a
/// writer that never terminates a line.
const MAX_PENDING_LINE: usize = 1 << 20;

/// Placeholder written in place of a line whose redaction failed.
/// The raw line is never written as a fallback.
const REDACTION_FAILED_LINE: &str = "<log line dropped: redaction failed>";

/// Scrubs one log line (without its newline) through the
/// crash-report pipeline. The scrubber is audited panic-free; the
/// `catch_unwind` is a last resort so a future scrubber
/// regression degrades to a dropped line instead of raw secrets
/// on disk or a dead logger.
fn scrub_log_line(text: &str, home: Option<&Path>) -> String {
    let scrubbed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match home {
        Some(home) => crate::crash::scrub(text, home),
        None => crate::crash::scrub_secrets(text),
    }));
    scrubbed.unwrap_or_else(|_| REDACTION_FAILED_LINE.to_owned())
}

/// Writer adapter that scrubs every line with the crash-report
/// redaction pipeline ([`crate::crash::scrub_secrets`], plus the
/// home-prefix redaction when built with
/// [`ScrubWriter::with_home`]) before the line reaches the inner
/// writer. This is the sink used for the `--debug` log file, so
/// backend and library lines get the same treatment as crash
/// reports instead of persisting raw.
///
/// Bytes are buffered until a newline arrives, so a partial line
/// is never written unscrubbed and a scrubbed line is never
/// split; `flush` flushes the inner writer but deliberately
/// leaves a trailing partial line buffered. Clones share one
/// buffer, so the adapter can sit behind a make-writer closure
/// that hands out a writer per event.
pub struct ScrubWriter<W> {
    state: Arc<Mutex<ScrubState<W>>>,
}

struct ScrubState<W> {
    inner: W,
    pending: Vec<u8>,
    home: Option<PathBuf>,
}

impl<W> Clone for ScrubWriter<W> {
    fn clone(&self) -> Self {
        Self { state: Arc::clone(&self.state) }
    }
}

impl<W> std::fmt::Debug for ScrubWriter<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the pending buffer: it is unscrubbed text.
        let pending = self.state.try_lock().map(|s| s.pending.len());
        f.debug_struct("ScrubWriter").field("pending_bytes", &pending).finish_non_exhaustive()
    }
}

impl<W: std::io::Write> ScrubWriter<W> {
    /// Wraps `inner`; every completed line is scrubbed with the
    /// crash-report secret scrubber before it is written.
    #[must_use]
    pub fn new(inner: W) -> Self {
        Self { state: Arc::new(Mutex::new(ScrubState { inner, pending: Vec::new(), home: None })) }
    }

    /// Wraps `inner`; lines additionally get the crash reports'
    /// home-prefix redaction (`home` shows up as `~`, never
    /// verbatim).
    #[must_use]
    pub fn with_home(inner: W, home: PathBuf) -> Self {
        Self {
            state: Arc::new(Mutex::new(ScrubState {
                inner,
                pending: Vec::new(),
                home: Some(home),
            })),
        }
    }
}

impl<W: std::io::Write> ScrubState<W> {
    /// Writes every complete line in `pending`, scrubbed, to the
    /// inner writer. A trailing partial line stays buffered.
    fn drain_scrubbed(&mut self) -> std::io::Result<()> {
        while let Some(end) = self.pending.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=end).collect();
            let text = String::from_utf8_lossy(&line[..line.len() - 1]);
            let scrubbed = scrub_log_line(&text, self.home.as_deref());
            self.inner.write_all(scrubbed.as_bytes())?;
            self.inner.write_all(b"\n")?;
        }
        if self.pending.len() >= MAX_PENDING_LINE {
            // A line that never terminates: scrub and flush what
            // is buffered rather than growing memory without
            // bound. The next bytes simply start a new chunk.
            let text = String::from_utf8_lossy(&self.pending).into_owned();
            self.pending.clear();
            let scrubbed = scrub_log_line(&text, self.home.as_deref());
            self.inner.write_all(scrubbed.as_bytes())?;
        }
        Ok(())
    }
}

impl<W: std::io::Write> std::io::Write for ScrubWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        // A poisoned lock means an earlier write panicked while
        // holding it; recover the state instead of letting one
        // failure silence logging for the rest of the process.
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.pending.extend_from_slice(buf);
        state.drain_scrubbed()?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        // Only the inner writer is flushed: a trailing partial
        // line stays buffered until its newline arrives, so it
        // can never reach disk unscrubbed.
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.inner.flush()
    }
}

/// One structured trace entry. `body` is the optional message
/// body: local-only, exported only on explicit user opt-in.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceEntry {
    /// Monotonic sequence number.
    pub seq: u64,
    /// Milliseconds since the flow (app start in debug mode).
    pub at_ms: u64,
    /// Pipeline stage: backend/command/archive/ui/receipt/gate/
    /// scheduler/memory/feature.
    pub stage: String,
    /// Short redacted summary.
    pub summary: String,
    /// Stage duration when measured.
    pub duration_ms: Option<u64>,
    /// Message body (local inspector only; see module rules).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

/// Bounded in-memory ring of trace entries (the inspector and
/// the tracing file writer feed from the same events).
#[derive(Debug)]
pub struct TraceRing {
    entries: VecDeque<TraceEntry>,
    cap: usize,
    next_seq: u64,
}

impl Default for TraceRing {
    fn default() -> Self {
        Self::new(500)
    }
}

impl TraceRing {
    /// Creates a ring holding at most `cap` entries.
    #[must_use]
    pub fn new(cap: usize) -> Self {
        Self { entries: VecDeque::new(), cap, next_seq: 1 }
    }

    /// Records an entry. The summary is scrubbed here with the
    /// full crash-report pipeline, at the single choke point,
    /// so no caller can leak a secret.
    pub fn push(
        &mut self,
        at_ms: u64,
        stage: &str,
        summary: &str,
        duration_ms: Option<u64>,
        body: Option<String>,
    ) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.entries.push_back(TraceEntry {
            seq,
            at_ms,
            stage: stage.to_owned(),
            summary: crate::crash::scrub_secrets(summary),
            duration_ms,
            body,
        });
        while self.entries.len() > self.cap {
            self.entries.pop_front();
        }
        seq
    }

    /// All entries, oldest first.
    #[must_use]
    pub fn entries(&self) -> Vec<TraceEntry> {
        self.entries.iter().cloned().collect()
    }

    /// JSON export of the timeline. Bodies are included only
    /// when `include_bodies` is explicitly true.
    #[must_use]
    pub fn export_json(&self, include_bodies: bool) -> String {
        let entries: Vec<TraceEntry> = self
            .entries
            .iter()
            .map(|e| {
                let mut e = e.clone();
                if !include_bodies {
                    e.body = None;
                } else if let Some(b) = &e.body {
                    e.body = Some(crate::crash::scrub_secrets(b));
                }
                e
            })
            .collect();
        serde_json::to_string_pretty(&entries).unwrap_or_else(|_| "[]".to_owned())
    }
}

/// One structured log record captured for the in-app log viewer.
#[derive(Debug, Clone)]
pub struct LogEntry {
    /// Monotonic sequence number.
    pub seq: u64,
    /// Level name, lowercase: error/warn/info/debug/trace.
    pub level: String,
    /// Emitting module path (the tracing target).
    pub target: String,
    /// Redacted message text.
    pub message: String,
}

/// Severity rank for level filtering: lower is more severe.
/// Unknown levels rank as info.
#[must_use]
pub fn level_rank(level: &str) -> u8 {
    match level.to_ascii_lowercase().as_str() {
        "error" => 0,
        "warn" => 1,
        "info" => 2,
        "debug" => 3,
        "trace" => 4,
        _ => 2,
    }
}

/// Bounded in-memory ring of structured log records feeding the
/// in-app log viewer. Messages are redacted at push, the same
/// choke-point rule as the trace ring.
#[derive(Debug)]
pub struct LogRing {
    entries: VecDeque<LogEntry>,
    cap: usize,
    next_seq: u64,
}

impl Default for LogRing {
    fn default() -> Self {
        Self::new(1000)
    }
}

impl LogRing {
    /// Creates a ring holding at most `cap` entries.
    #[must_use]
    pub fn new(cap: usize) -> Self {
        Self { entries: VecDeque::new(), cap, next_seq: 1 }
    }

    /// Records one log event, scrubbing the message with the
    /// full crash-report pipeline.
    pub fn push(&mut self, level: &str, target: &str, message: &str) {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.entries.push_back(LogEntry {
            seq,
            level: level.to_ascii_lowercase(),
            target: target.to_owned(),
            message: crate::crash::scrub_secrets(message),
        });
        while self.entries.len() > self.cap {
            self.entries.pop_front();
        }
    }

    /// Entries matching a minimum severity (`None` = all) and a
    /// case-insensitive substring over target + message, oldest
    /// first, capped to the newest `limit`.
    #[must_use]
    pub fn filtered(&self, max_rank: Option<u8>, needle: &str, limit: usize) -> Vec<LogEntry> {
        let needle = needle.to_ascii_lowercase();
        let mut out: Vec<LogEntry> = self
            .entries
            .iter()
            .filter(|e| max_rank.is_none_or(|r| level_rank(&e.level) <= r))
            .filter(|e| {
                needle.is_empty()
                    || e.target.to_ascii_lowercase().contains(&needle)
                    || e.message.to_ascii_lowercase().contains(&needle)
            })
            .cloned()
            .collect();
        if out.len() > limit {
            out.drain(..out.len() - limit);
        }
        out
    }
}

/// The process-wide log ring the tracing capture layer writes and
/// the log viewer reads. Only fed in debug mode.
pub fn log_ring() -> &'static Mutex<LogRing> {
    static RING: std::sync::OnceLock<Mutex<LogRing>> = std::sync::OnceLock::new();
    RING.get_or_init(|| Mutex::new(LogRing::default()))
}

/// Inputs for a debug bundle.
pub struct BundleInputs {
    /// Timeline JSON (already body-filtered by the caller).
    pub timeline_json: String,
    /// (file name, contents) of debug logs, redacted again here.
    pub logs: Vec<(String, String)>,
    /// App/build info text (same source as the About page).
    pub build_info: String,
    /// Latest crash report (already redacted at write time).
    pub crash_report: Option<String>,
    /// Machine-readable state summary JSON (counts and mode
    /// only, no names or bodies; redacted again here).
    pub state_summary_json: String,
}

/// Something went wrong while building a debug bundle.
#[derive(Debug)]
pub enum BundleError {
    /// The zip archive could not be started, written, or
    /// finished. A failure here means there is no valid bundle:
    /// in particular a failed finish leaves the bytes without a
    /// central directory, so they must never reach the user.
    Zip(zip::result::ZipError),
    /// Writing a bundle member to the archive failed.
    Io(std::io::Error),
}

impl std::fmt::Display for BundleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Zip(e) => write!(f, "the debug bundle archive could not be built: {e}"),
            Self::Io(e) => write!(f, "writing the debug bundle failed: {e}"),
        }
    }
}

impl std::error::Error for BundleError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Zip(e) => Some(e),
            Self::Io(e) => Some(e),
        }
    }
}

impl From<zip::result::ZipError> for BundleError {
    fn from(e: zip::result::ZipError) -> Self {
        Self::Zip(e)
    }
}

impl From<std::io::Error> for BundleError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Builds the debug bundle zip in memory. Every text member is
/// passed through the full crash-report scrubber
/// (`crate::crash::scrub_secrets`: JSON-shaped secrets, Basic
/// credentials and extended assignments on top of [`redact`])
/// once more at this boundary, defense in depth for anything a
/// caller missed. The weaker [`redact`] alone would let a
/// `"api_key": "..."` member through.
///
/// # Errors
///
/// Returns [`BundleError`] when any zip step fails, including
/// finishing the archive. On error no bytes are returned, so a
/// caller can never hand the user a corrupt bundle that merely
/// looks like a successful export.
pub fn build_bundle(inputs: &BundleInputs) -> Result<Vec<u8>, BundleError> {
    let cursor = write_bundle(inputs, std::io::Cursor::new(Vec::new()))?;
    Ok(cursor.into_inner())
}

/// Writes the debug bundle zip into `sink` and returns the sink
/// once the archive is finished. This is the seam
/// [`build_bundle`] is built on: tests drive it with a failing
/// sink to prove zip failures surface as [`BundleError`] instead
/// of being discarded.
fn write_bundle<W: std::io::Write + std::io::Seek>(
    inputs: &BundleInputs,
    sink: W,
) -> Result<W, BundleError> {
    let mut zip = zip::ZipWriter::new(sink);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let add = |zip: &mut zip::ZipWriter<W>, name: &str, text: &str| -> Result<(), BundleError> {
        zip.start_file(name, opts)?;
        zip.write_all(crate::crash::scrub_secrets(text).as_bytes())?;
        Ok(())
    };
    add(&mut zip, "timeline.json", &inputs.timeline_json)?;
    add(&mut zip, "state-summary.json", &inputs.state_summary_json)?;
    add(&mut zip, "build-info.txt", &inputs.build_info)?;
    for (name, text) in &inputs.logs {
        // Member names are basenames only: a crafted log name
        // must not smuggle a traversal path into the archive a
        // recipient later extracts.
        let base = Path::new(name)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty() && n != "." && n != "..")
            .unwrap_or_else(|| "log.txt".to_owned());
        add(&mut zip, &format!("logs/{base}"), text)?;
    }
    if let Some(crash) = &inputs.crash_report {
        add(&mut zip, "crash-report.txt", crash)?;
    }
    add(
        &mut zip,
        "README.txt",
        "whatNext debug bundle. Message bodies are excluded unless the \
         exporter explicitly opted in. Attach this file manually to a \
         GitHub issue if you choose to report the problem.",
    )?;
    Ok(zip.finish()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_masks_base64_bearer_suffixes_and_newer_token_shapes() {
        let out = redact("Authorization: Bearer abc/def== end");
        assert!(!out.contains("abc/def"), "{out}");
        assert!(!out.contains("def=="), "{out}");
        let gh = redact("key github_pat_11ABCDEFG0xyz here");
        assert!(!gh.contains("11ABCDEFG0xyz"), "{gh}");
        let aws = redact("temp ASIAIOSFODNN7EXAMPLE end");
        assert!(!aws.contains("ASIAIOSFODNN7EXAMPLE"), "{aws}");
    }

    #[test]
    fn redact_masks_bearer_and_provider_tokens_fully() {
        let line = "Authorization: Bearer abcDEF123456789 tail ghp_ABCDEFGHIJ1234567890 AKIAIOSFODNN7EXAMPLE";
        let out = redact(line);
        assert!(!out.contains("abcDEF123456789"), "{out}");
        assert!(!out.contains("ghp_ABCDEFGHIJ"), "{out}");
        assert!(!out.contains("AKIAIOSFODNN7EXAMPLE"), "{out}");
        assert!(out.contains("Bearer ***"), "{out}");
    }

    #[test]
    fn redact_removes_api_keys_pair_codes_and_phones() {
        let line = "auth sk-AbC123_xYz-987654 done pair_code=ABCD2345 token=zzz \
                    from +1 555-013-4472 ok";
        let out = redact(line);
        assert!(!out.contains("sk-AbC123"), "key leaked: {out}");
        assert!(!out.contains("ABCD2345"), "pair code leaked: {out}");
        assert!(!out.contains("555-013"), "phone leaked: {out}");
        assert!(out.contains("***72"), "mask keeps last 2 digits: {out}");
    }

    #[test]
    fn redact_masks_json_and_header_secret_assignments() {
        let out = redact(r#"{"token": "abc123secret", "secret": "shh-value", "note": "kept"}"#);
        assert!(!out.contains("abc123secret"), "{out}");
        assert!(!out.contains("shh-value"), "{out}");
        assert!(out.contains("kept"), "{out}");
        let out = redact("Cookie: sessionid=xyz789; theme=dark");
        assert!(!out.contains("xyz789"), "{out}");
        let out = redact("Authorization: Basic dXNlcjpwYXNzd29yZA== end");
        assert!(!out.contains("dXNlcjpwYXNzd29yZA"), "{out}");
        assert!(out.contains("Basic ***"), "{out}");
        let out = redact("passwd=hunter2value end");
        assert!(!out.contains("hunter2value"), "{out}");
    }

    #[test]
    fn redact_masks_json_web_tokens() {
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.signaturepart";
        let out = redact(&format!("auth {jwt} done"));
        assert!(!out.contains("eyJzdWIi"), "{out}");
        assert!(!out.contains("signaturepart"), "{out}");
        assert!(out.contains("done"), "{out}");
    }

    #[test]
    fn short_digit_runs_are_not_phones() {
        assert_eq!(mask_phones("code 1234 and 42"), "code 1234 and 42");
    }

    #[test]
    fn ring_is_ordered_and_bounded() {
        let mut ring = TraceRing::new(3);
        for i in 0..5u64 {
            ring.push(i * 10, "backend", &format!("event {i}"), None, None);
        }
        let entries = ring.entries();
        assert_eq!(entries.len(), 3);
        assert!(entries.windows(2).all(|w| w[0].seq < w[1].seq));
        assert!(entries.windows(2).all(|w| w[0].at_ms <= w[1].at_ms));
        assert_eq!(entries[0].summary, "event 2");
    }

    #[test]
    fn ring_summaries_are_redacted_at_push() {
        let mut ring = TraceRing::new(10);
        ring.push(0, "backend", "key sk-SuperSecretKey123 used", None, None);
        assert!(!ring.entries()[0].summary.contains("SuperSecret"));
    }

    #[test]
    fn export_excludes_bodies_by_default() {
        let mut ring = TraceRing::new(10);
        ring.push(0, "message", "incoming text", None, Some("hello world body".to_owned()));
        let without = ring.export_json(false);
        assert!(!without.contains("hello world body"));
        let with = ring.export_json(true);
        assert!(with.contains("hello world body"));
    }

    #[test]
    fn bundle_contains_redacted_members() {
        let inputs = BundleInputs {
            timeline_json: "[{\"summary\":\"pair_code=ABCD2345\"}]".to_owned(),
            logs: vec![(
                "whatNext.log".to_owned(),
                "login sk-MySecretKey999 from 15550134472".to_owned(),
            )],
            build_info: "whatNext 0.20.0".to_owned(),
            crash_report: Some("panic at src/lib.rs".to_owned()),
            state_summary_json: "{\"screen\":\"chats\"}".to_owned(),
        };
        let bytes = build_bundle(&inputs).expect("bundle builds");
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let names: Vec<String> =
            zip.file_names().map(|n| n.expect("member name").into_owned()).collect();
        assert!(names.iter().any(|n| n == "timeline.json"));
        assert!(names.iter().any(|n| n == "build-info.txt"));
        assert!(names.iter().any(|n| n == "logs/whatNext.log"));
        assert!(names.iter().any(|n| n == "crash-report.txt"));
        assert!(names.iter().any(|n| n == "README.txt"));
        for name in &names {
            let mut f = zip.by_name(name).unwrap();
            let mut text = String::new();
            std::io::Read::read_to_string(&mut f, &mut text).unwrap();
            assert!(!text.contains("MySecretKey999"), "{name} leaked a key");
            assert!(!text.contains("ABCD2345"), "{name} leaked a pair code");
            assert!(!text.contains("15550134472"), "{name} leaked a phone");
        }
    }

    /// A zip sink that fails every write, standing in for a
    /// failing archive finish or member write. `Seek` reports
    /// success so the failure under test is the write itself.
    #[derive(Debug)]
    struct FailingSink;

    impl std::io::Write for FailingSink {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("injected bundle write failure"))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl std::io::Seek for FailingSink {
        fn seek(&mut self, _pos: std::io::SeekFrom) -> std::io::Result<u64> {
            Ok(0)
        }
    }

    #[test]
    fn bundle_write_failure_is_returned_not_swallowed() {
        let inputs = BundleInputs {
            timeline_json: "[]".to_owned(),
            logs: Vec::new(),
            build_info: "whatNext test".to_owned(),
            crash_report: None,
            state_summary_json: "{}".to_owned(),
        };
        let err = write_bundle(&inputs, FailingSink)
            .expect_err("a failing zip sink must surface as an error");
        // The zip error's own Display is terse ("i/o error"), so
        // walk the source chain for the injected failure.
        let mut text = err.to_string();
        let mut source: Option<&(dyn std::error::Error + 'static)> =
            std::error::Error::source(&err);
        while let Some(e) = source {
            text.push_str(&e.to_string());
            source = e.source();
        }
        assert!(text.contains("injected bundle write failure"), "{text}");
    }

    #[test]
    fn bundle_happy_path_round_trips_as_a_readable_zip() {
        let inputs = BundleInputs {
            timeline_json: "[]".to_owned(),
            logs: vec![("app.log".to_owned(), "hello".to_owned())],
            build_info: "whatNext test build".to_owned(),
            crash_report: None,
            state_summary_json: "{}".to_owned(),
        };
        let bytes = build_bundle(&inputs).expect("bundle builds");
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
            .expect("the built bundle is a readable zip");
        let names: Vec<String> =
            zip.file_names().map(|n| n.expect("member name").into_owned()).collect();
        assert_eq!(
            names,
            vec![
                "timeline.json",
                "state-summary.json",
                "build-info.txt",
                "logs/app.log",
                "README.txt"
            ]
        );
        let mut info = zip.by_name("build-info.txt").unwrap();
        let mut text = String::new();
        std::io::Read::read_to_string(&mut info, &mut text).unwrap();
        assert_eq!(text, "whatNext test build");
    }

    /// In-memory sink whose contents a test can inspect after
    /// writing through a [`ScrubWriter`] clone.
    #[derive(Clone, Default)]
    struct SharedBuf(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for SharedBuf {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl SharedBuf {
        fn text(&self) -> String {
            String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
        }
    }

    #[test]
    fn scrub_writer_scrubs_secrets_phones_and_auth_headers() {
        let sink = SharedBuf::default();
        let mut w = ScrubWriter::new(sink.clone());
        w.write_all(b"login from +1 555-013-4472 with sk-AbC123_xYz-987654\n").unwrap();
        w.write_all(b"Authorization: Bearer abcDEF123456789 token=zzz999888\n").unwrap();
        w.write_all(b"Authorization: Basic dXNlcjpwYXNzd29yZA==\n").unwrap();
        w.write_all(b"{\"api_key\": \"hunter2secretvalue\"}\n").unwrap();
        w.flush().unwrap();
        let out = sink.text();
        assert!(!out.contains("555-013"), "phone leaked: {out}");
        assert!(out.contains("***72"), "mask keeps last 2 digits: {out}");
        assert!(!out.contains("sk-AbC123"), "API key leaked: {out}");
        assert!(!out.contains("abcDEF123456789"), "bearer token leaked: {out}");
        assert!(!out.contains("zzz999888"), "labelled token leaked: {out}");
        assert!(!out.contains("dXNlcjpwYXNzd29yZA"), "basic token leaked: {out}");
        assert!(!out.contains("hunter2secretvalue"), "JSON secret leaked: {out}");
    }

    #[test]
    fn scrub_writer_holds_a_partial_line_until_its_newline() {
        let sink = SharedBuf::default();
        let mut w = ScrubWriter::new(sink.clone());
        w.write_all(b"secret sk-AbC123_xYz-987654 no newline yet").unwrap();
        w.flush().unwrap();
        assert_eq!(sink.text(), "", "a partial line must never be flushed raw");
        w.write_all(b"\n").unwrap();
        let out = sink.text();
        assert!(!out.contains("sk-AbC123"), "completed line leaked: {out}");
        assert!(out.ends_with('\n'), "{out}");
    }

    #[test]
    fn scrub_writer_survives_split_and_invalid_input() {
        let sink = SharedBuf::default();
        let mut w = ScrubWriter::new(sink.clone());
        // Chunks of 3 bytes split multi-byte characters and the
        // secret itself; the adapter buffers raw bytes, so the
        // assembled line is still scrubbed as a whole.
        let line = "user İrem sk-AbC123_xYz-987654 ok\n";
        for chunk in line.as_bytes().chunks(3) {
            w.write_all(chunk).unwrap();
        }
        // Invalid UTF-8 must not panic either; the token is still
        // masked after lossy decoding.
        w.write_all(b"bad \xff\xfe bytes token=zzz999888\n").unwrap();
        w.flush().unwrap();
        let out = sink.text();
        assert!(!out.contains("AbC123"), "split secret leaked: {out}");
        assert!(!out.contains("zzz999888"), "invalid-UTF8 line leaked: {out}");
    }

    #[test]
    fn scrub_writer_clones_share_one_line_buffer() {
        let sink = SharedBuf::default();
        let mut w1 = ScrubWriter::new(sink.clone());
        let mut w2 = w1.clone();
        w1.write_all(b"tok").unwrap();
        w2.write_all(b"en=zzz999888\n").unwrap();
        let out = sink.text();
        assert!(!out.contains("zzz999888"), "line split across clones leaked: {out}");
    }

    #[test]
    fn scrub_writer_redacts_the_home_prefix() {
        let sink = SharedBuf::default();
        let mut w = ScrubWriter::with_home(sink.clone(), PathBuf::from("/home/rifan"));
        w.write_all(b"open /home/rifan/whatNext/archive.db failed\n").unwrap();
        let out = sink.text();
        assert!(!out.contains("/home/rifan"), "home path leaked: {out}");
        assert!(out.contains("~/whatNext/archive.db"), "{out}");
    }

    #[test]
    fn bundle_and_rings_scrub_json_shaped_secrets() {
        let inputs = BundleInputs {
            timeline_json: "[{\"api_key\": \"hunter2secretvalue\"}]".to_owned(),
            logs: vec![(
                "../../escape.log".to_owned(),
                "secret=zzz999888 Authorization: Basic dXNlcjpwYXNzd29yZA==".to_owned(),
            )],
            build_info: "whatNext test".to_owned(),
            crash_report: None,
            state_summary_json: "{}".to_owned(),
        };
        let bytes = build_bundle(&inputs).expect("bundle builds");
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let names: Vec<String> =
            zip.file_names().map(|n| n.expect("member name").into_owned()).collect();
        assert!(names.iter().any(|n| n == "logs/escape.log"), "{names:?}");
        assert!(names.iter().all(|n| !n.contains("..")), "{names:?}");
        for name in &names {
            let mut f = zip.by_name(name).unwrap();
            let mut text = String::new();
            std::io::Read::read_to_string(&mut f, &mut text).unwrap();
            assert!(!text.contains("hunter2secretvalue"), "{name} leaked: {text}");
            assert!(!text.contains("zzz999888"), "{name} leaked: {text}");
            assert!(!text.contains("dXNlcjpwYXNzd29yZA"), "{name} leaked: {text}");
        }
        let mut ring = LogRing::new(10);
        ring.push("info", "app", "{\"token\": \"hunter2secretvalue\"}");
        assert!(!ring.filtered(None, "", 10)[0].message.contains("hunter2secretvalue"));
    }

    #[test]
    fn redact_removes_jids_dotted_phones_and_url_passwords() {
        let out = redact(
            "chat 6281234567890@s.whatsapp.net group 120207123456789@g.us \
             channel 120363123456789@newsletter call +62.812.3456.7890 \
             via https://user:hunter2secret@example.com/path end",
        );
        assert!(!out.contains("6281234567890"), "{out}");
        assert!(!out.contains("whatsapp"), "JID domain leaked: {out}");
        assert!(!out.contains("@g.us"), "group JID leaked: {out}");
        assert!(!out.contains("newsletter"), "channel JID leaked: {out}");
        assert!(!out.contains("812.3456"), "dotted phone leaked: {out}");
        assert!(!out.contains("hunter2secret"), "URL password leaked: {out}");
        assert!(out.contains("example.com/path"), "host kept: {out}");
    }

    #[test]
    fn redact_assignment_mask_survives_length_changing_lowercase() {
        // The dotted capital I lowercases to a longer byte
        // sequence; offsets taken from a lowercased copy would
        // land past the value and leak or panic.
        let out = redact("user \u{130}rem token=zzz999888 done");
        assert!(!out.contains("zzz999888"), "{out}");
        assert!(out.contains("token=***"), "{out}");
    }

    #[test]
    fn redact_masks_provider_tokens_pem_blocks_and_emails() {
        let out = redact(
            "slack xoxb-1234567890-abcdefghij gitlab glpat-abcdefghij123456 \
             stripe sk_live_abcdefghij123456 mail rifan.example+tag@mail.example.com \
             key -----BEGIN RSA PRIVATE KEY----- MIIsecretbody -----END RSA PRIVATE KEY----- end",
        );
        for leaked in [
            "1234567890-abcdefghij",
            "glpat-abcdefghij",
            "sk_live_abcdefghij",
            "rifan.example",
            "MIIsecretbody",
        ] {
            assert!(!out.contains(leaked), "{leaked} leaked: {out}");
        }
        assert!(out.contains("***@mail.example.com"), "{out}");
        assert!(out.contains("PRIVATE KEY-----***"), "{out}");
    }

    #[test]
    fn log_ring_filters_by_level_and_text_and_redacts() {
        let mut ring = LogRing::new(3);
        ring.push("info", "app::live", "connected for 6281234567890");
        ring.push("error", "backend::sync", "store locked");
        ring.push("debug", "app::live", "frame painted");
        ring.push("warn", "backend::sync", "retrying");
        // Cap holds: the oldest entry fell out.
        assert_eq!(ring.filtered(None, "", 100).len(), 3);
        // Warn+ keeps error and warn only.
        let warn_up = ring.filtered(Some(1), "", 100);
        assert_eq!(warn_up.len(), 2);
        assert!(warn_up.iter().all(|e| level_rank(&e.level) <= 1));
        // Substring matches target case-insensitively.
        assert_eq!(ring.filtered(None, "SYNC", 100).len(), 2);
        // Redaction at push: no full phone number in the ring.
        let mut ring = LogRing::new(10);
        ring.push("info", "app", "call 6281234567890 now");
        let entries = ring.filtered(None, "", 10);
        assert!(!entries[0].message.contains("6281234567890"), "{}", entries[0].message);
    }

    #[test]
    fn redact_handles_labelled_secret_spellings() {
        // The same secret in the spellings logs and JSON
        // actually use, not only the literal `key=` form.
        for line in [
            "token=abc123secret end",
            "token: abc123secret end",
            "token = abc123secret end",
            "{\"token\": \"abc123secret\"}",
            "{\"api_key\":\"abc123secret\"}",
            "PASSWORD: abc123secret end",
            "pair_code: ABCD2345 end",
        ] {
            let out = redact(line);
            assert!(!out.contains("abc123secret"), "{line} leaked: {out}");
            assert!(!out.contains("ABCD2345"), "{line} leaked: {out}");
            assert!(out.contains("***"), "{line} was not masked: {out}");
        }
        // A key name that is only a prefix of a longer word is
        // not a labelled secret and stays readable.
        assert_eq!(redact("tokens: 5 chats"), "tokens: 5 chats");
        assert_eq!(redact("token_count=5"), "token_count=5");
    }

    #[test]
    fn redact_survives_characters_whose_lowercase_is_longer() {
        // The lowercase form of this character is longer in
        // bytes than the character itself. Searching a
        // lowercased copy used to shift the value offset, which
        // leaked part of the secret and could slice mid
        // character. The secret after it must still be masked
        // whole, and the text before it kept intact.
        let out = redact("user \u{130}rem token=abc123secret end");
        assert!(out.contains("\u{130}rem"), "{out}");
        assert!(!out.contains("abc123secret"), "secret leaked: {out}");
        assert!(out.contains("token=***"), "{out}");
    }

    #[test]
    fn redact_masks_bearer_tokens_after_any_header_spacing() {
        for line in [
            "Authorization: Bearer abc123secret end",
            "Authorization: Bearer  abc123secret end",
            "Authorization: Bearer\tabc123secret end",
            "authorization: bearer abc123secret end",
        ] {
            let out = redact(line);
            assert!(!out.contains("abc123secret"), "{line:?} leaked: {out}");
        }
        // The word alone, glued to other text, is not a header
        // and must not swallow the following word.
        assert_eq!(redact("bearers of news"), "bearers of news");
    }

    #[test]
    fn mask_phones_covers_parenthesized_numbers() {
        // The area code in parentheses is part of the number;
        // masking only the tail would still publish it.
        let out = mask_phones("call (555) 013-4472 today");
        assert!(!out.contains("555"), "area code leaked: {out}");
        assert!(!out.contains("013"), "exchange leaked: {out}");
        assert!(out.contains("***72"), "mask keeps last 2 digits: {out}");
        // A short parenthesized number is not a phone number.
        assert_eq!(mask_phones("in (2026) we shipped"), "in (2026) we shipped");
    }
}
