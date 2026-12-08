//! Debug mode UI: the always-visible banner, the inspector
//! screen, trace recording, and the bundle export dialog.
//!
//! Active only with `--debug`. Everything recorded passes
//! through `core::debug::redact` at the ring's choke point;
//! bodies exist only in the local ring and leave the machine
//! solely inside an explicitly opted-in bundle.

use crate::state::{App, Notice, Screen, QA_SURFACES};
use crate::theme::{SP_1_5, SP_2, SP_2_5};
use backend::BackendEvent;
use core::debug;
use eframe::egui::{self, RichText};

/// The trace summary for one upserted message: chat and
/// sender by JID only, the body attached for the local
/// inspector (see `trace_event`).
fn trace_message_upsert(message: &backend::LiveMessage) -> (&'static str, String, Option<String>) {
    (
        "message",
        format!(
            "MessageUpsert in {} from {}",
            message.chat_jid,
            message.sender_jid.as_deref().unwrap_or(if message.from_me { "me" } else { "unknown" })
        ),
        Some(message.body.clone()),
    )
}

impl App {
    /// Records one trace entry (no-op unless debug mode is on)
    /// and mirrors it to the tracing log file.
    pub(crate) fn trace_push(&mut self, stage: &str, summary: &str, body: Option<String>) {
        if !self.shell.debug.mode {
            return;
        }
        let at_ms = self.shell.debug.flow_start.elapsed().as_millis() as u64;
        let redacted = debug::redact(summary);
        tracing::info!(stage, at_ms, "{}", redacted);
        self.shell.debug.trace.push(at_ms, stage, summary, None, body);
    }

    /// Records a backend event into the trace (stage + summary;
    /// message bodies attached for the local inspector only).
    /// Summaries identify chats and senders by JID only, never by
    /// display name or chat title: the ring is mirrored to the
    /// debug log file and exported in bundles, and
    /// `debug::redact` masks the phone digits inside JIDs but
    /// cannot mask a name.
    pub(crate) fn trace_event(&mut self, event: &BackendEvent) {
        if !self.shell.debug.mode {
            return;
        }
        self.shell.debug.event_stamps.push_back(std::time::Instant::now());
        let (stage, summary, body): (&str, String, Option<String>) = match event {
            BackendEvent::QrCode { .. } => {
                ("backend", "QrCode received (payload redacted)".to_owned(), None)
            }
            BackendEvent::QrExpired => ("backend", "QrExpired".to_owned(), None),
            BackendEvent::PairCode { .. } => {
                ("backend", "PairCode ready (code redacted)".to_owned(), None)
            }
            BackendEvent::Connected { .. } => ("backend", "Connected".to_owned(), None),
            BackendEvent::MetaAiOffered { chat_jid } => {
                ("backend", format!("MetaAiOffered {chat_jid:?}"), None)
            }
            BackendEvent::SyncProgress { percent } => ("backend", sync_progress_summary(percent), None),
            BackendEvent::SyncCompleted => ("backend", "SyncCompleted".to_owned(), None),
            BackendEvent::ChatRenamed { .. } => ("backend", "ChatRenamed".to_owned(), None),
            BackendEvent::SenderNamed { .. } => ("backend", "SenderNamed".to_owned(), None),
            BackendEvent::OwnProfile(_) => {
                ("backend", "OwnProfile received (values redacted)".to_owned(), None)
            }
            BackendEvent::OwnProfileSaveFailed { .. } => {
                ("backend", "OwnProfileSaveFailed".to_owned(), None)
            }
            BackendEvent::LoggedOut => ("backend", "LoggedOut".to_owned(), None),
            BackendEvent::TemporaryBan { code } => {
                ("backend", format!("TemporaryBan {code}"), None)
            }
            BackendEvent::AccountRestricted { restriction } => {
                ("backend", format!("AccountRestricted {restriction:?}"), None)
            }
            BackendEvent::ConnectionLost { reason } => {
                ("backend", format!("ConnectionLost: {reason}"), None)
            }
            BackendEvent::ChatUpsert(chat) => {
                ("archive", format!("ChatUpsert {}", chat.jid), None)
            }
            BackendEvent::CommunityCreated { jid, .. } => {
                ("backend", format!("CommunityCreated {jid} (name redacted)"), None)
            }
            BackendEvent::MessageUpsert(message) => trace_message_upsert(message),
            BackendEvent::MessageSent { chat_jid, .. } => {
                ("backend", format!("MessageSent to {chat_jid}"), None)
            }
            BackendEvent::Receipt { chat_jid, kind, .. } => {
                ("receipt", format!("Receipt {kind:?} for {chat_jid}"), None)
            }
            BackendEvent::ReactionUpdate { emoji, .. } => {
                ("message", format!("ReactionUpdate {emoji}"), None)
            }
            BackendEvent::ReactionFailed { message, .. } => {
                ("message", format!("ReactionFailed {message}"), None)
            }
            BackendEvent::StarFailed { message, .. } => {
                ("message", format!("StarFailed {message}"), None)
            }
            BackendEvent::PinFailed { message, .. } => {
                ("message", format!("PinFailed {message}"), None)
            }
            BackendEvent::StatusPosted { .. } => {
                ("message", "StatusPosted (text redacted)".to_owned(), None)
            }
            BackendEvent::StatusPostFailed { message, .. } => {
                ("message", format!("StatusPostFailed {message}"), None)
            }
            BackendEvent::PollVote { chat_jid, selected, .. } => (
                "message",
                format!("PollVote in {chat_jid}: {} option(s) selected", selected.len()),
                None,
            ),
            BackendEvent::MessageEdited { .. } => ("message", "MessageEdited".to_owned(), None),
            BackendEvent::MessageRevoked { .. } => ("message", "MessageRevoked".to_owned(), None),
            BackendEvent::DisappearingChanged { chat_jid, duration_secs } => {
                ("message", format!("DisappearingChanged in {chat_jid}: {duration_secs}s"), None)
            }
            BackendEvent::DefaultDisappearingTimerChanged { duration_secs } => (
                "message",
                format!("DefaultDisappearingTimerChanged: {duration_secs}s"),
                None,
            ),
            BackendEvent::LinkPreviewsChanged { enabled } => {
                ("message", format!("LinkPreviewsChanged: enabled={enabled}"), None)
            }
            BackendEvent::MuteChanged { chat_jid, muted, .. } => {
                ("message", format!("MuteChanged in {chat_jid}: muted={muted}"), None)
            }
            BackendEvent::PinChanged { chat_jid, pinned } => {
                ("message", format!("PinChanged in {chat_jid}: pinned={pinned}"), None)
            }
            BackendEvent::ArchiveChanged { chat_jid, archived } => {
                ("message", format!("ArchiveChanged in {chat_jid}: archived={archived}"), None)
            }
            BackendEvent::StarChanged { chat_jid, message_id, starred } => (
                "message",
                format!("StarChanged in {chat_jid}: {message_id} starred={starred}"),
                None,
            ),
            BackendEvent::ChatReadChanged { chat_jid, read, unread_count } => (
                "message",
                format!("ChatReadChanged in {chat_jid}: read={read} unread={unread_count}"),
                None,
            ),
            BackendEvent::ChatDeleted { chat_jid, .. } => {
                ("message", format!("ChatDeleted {chat_jid}"), None)
            }
            BackendEvent::ChatCleared { chat_jid, delete_starred, last_message_timestamp, .. } => (
                "message",
                format!(
                    "ChatCleared in {chat_jid}: delete_starred={delete_starred} bound={last_message_timestamp:?}"
                ),
                None,
            ),
            BackendEvent::MessageDeletedForMe { chat_jid, message_id, .. } => (
                "message",
                format!("MessageDeletedForMe in {chat_jid}: {message_id}"),
                None,
            ),
            BackendEvent::PrivacyState(_) => ("backend", "PrivacyState".to_owned(), None),
            BackendEvent::Blocklist(jids) => {
                ("backend", format!("Blocklist: {} contacts", jids.len()), None)
            }
            BackendEvent::Crashed { summary, restarted } => {
                ("backend", format!("Crashed (restarted={restarted}): {summary}"), None)
            }
            BackendEvent::MediaSaved { chat_jid, path, .. } => {
                ("backend", format!("MediaSaved for {chat_jid} -> {path}"), None)
            }
            BackendEvent::PhotoBytes { chat_jid, bytes, .. } => {
                ("backend", format!("PhotoBytes for {chat_jid}: {} bytes", bytes.len()), None)
            }
            BackendEvent::PhotoFetchFailed { chat_jid, message, .. } => {
                ("backend", format!("PhotoFetchFailed for {chat_jid}: {message}"), None)
            }
            BackendEvent::VoiceBytes { chat_jid, bytes, .. } => {
                ("backend", format!("VoiceBytes for {chat_jid}: {} bytes", bytes.len()), None)
            }
            BackendEvent::VoiceFetchFailed { chat_jid, message, .. } => {
                ("backend", format!("VoiceFetchFailed for {chat_jid}: {message}"), None)
            }
            BackendEvent::VideoBytes { chat_jid, bytes, .. } => {
                ("backend", format!("VideoBytes for {chat_jid}: {} bytes", bytes.len()), None)
            }
            BackendEvent::VideoReady { chat_jid, path, .. } => {
                ("backend", format!("VideoReady for {chat_jid} -> {path}"), None)
            }
            BackendEvent::VideoFetchFailed { chat_jid, message, .. } => {
                ("backend", format!("VideoFetchFailed for {chat_jid}: {message}"), None)
            }
            BackendEvent::TypingReceived { chat_jid, typing } => {
                ("backend", format!("TypingReceived {chat_jid} typing={typing}"), None)
            }
            BackendEvent::PresenceReceived { chat_jid, online, last_seen } => {
                (
                    "backend",
                    format!("PresenceReceived {chat_jid} online={online} last_seen={last_seen:?}"),
                    None,
                )
            }
            BackendEvent::GroupMembers { chat_jid, members, .. } => {
                ("backend", format!("GroupMembers {chat_jid}: {} members", members.len()), None)
            }
            BackendEvent::GroupInviteLink { chat_jid, .. } => {
                ("backend", format!("GroupInviteLink {chat_jid} (link redacted)"), None)
            }
            BackendEvent::GroupApprovalState { chat_jid, enabled } => {
                ("backend", format!("GroupApprovalState {chat_jid}: {enabled}"), None)
            }
            BackendEvent::GroupModesState { chat_jid, announce, locked } => (
                "backend",
                format!("GroupModesState {chat_jid}: announce={announce} locked={locked}"),
                None,
            ),
            BackendEvent::GroupPermissionsState { chat_jid, .. } => {
                ("backend", format!("GroupPermissionsState {chat_jid}"), None)
            }
            BackendEvent::GroupInviteInfo { title, member_count, .. } => {
                ("backend", format!("GroupInviteInfo {title}: {member_count} members"), None)
            }
            BackendEvent::GroupInviteInfoFailed { message, .. } => {
                ("backend", format!("GroupInviteInfoFailed: {message}"), None)
            }
            BackendEvent::JoinRequests { chat_jid, requests } => {
                ("backend", format!("JoinRequests {chat_jid}: {} pending", requests.len()), None)
            }
            BackendEvent::Error { message } => ("backend", format!("Error: {message}"), None),
            BackendEvent::IncomingCall { call_id, chat_jid, video, .. } => (
                "backend",
                format!("IncomingCall {call_id} from {chat_jid} (video: {video})"),
                None,
            ),
            BackendEvent::CallChanged { call_id, phase, seconds, .. } => {
                ("backend", format!("CallChanged {call_id} {phase:?} at {seconds}s"), None)
            }
            BackendEvent::CallMissed { call_id, chat_jid, at } => {
                ("backend", format!("CallMissed {call_id} from {chat_jid} at {at}"), None)
            }
            BackendEvent::CallEndedElsewhere { call_id, chat_jid, answered, at } => (
                "backend",
                format!("CallEndedElsewhere {call_id} from {chat_jid} answered={answered} at {at}"),
                None,
            ),
            // Media, avatar, sync and call-history events: the
            // trace names them without payloads (bytes and JIDs
            // stay out of the exported log).
            other => (
                "backend",
                format!("Event {:?}", std::mem::discriminant(other)),
                None,
            ),
        };
        self.trace_push(stage, &summary, body);
    }

    /// Deterministic extra entries for the FakeBackend debug
    /// screenshot: gate decisions and one memory retrieval,
    /// clearly labeled as scripted.
    pub(crate) fn trace_fake_script(&mut self) {
        if !self.shell.debug.mode {
            return;
        }
        self.trace_push(
            "gate",
            "(fake script) send_message -> NeedsConfirmation -> confirmed by user",
            None,
        );
        self.trace_push(
            "gate",
            "(fake script) summarize_chat -> Allow (capability read-chat)",
            None,
        );
        self.trace_push(
            "memory",
            "(fake script) retrieval: 2 hits, m1717 score 0.61, m1718 score 0.44",
            None,
        );
    }

    /// The DEBUG banner strip (top of the window, always visible
    /// while debug mode is on) with inspector + export actions.
    pub(crate) fn draw_debug_banner(&mut self, root: &mut egui::Ui) {
        let t = self.shell.tokens;
        let mut open_inspector = false;
        let mut open_export = false;
        let mut toggle_overlay = false;
        egui::Panel::top("debug_banner")
            .exact_size(30.0)
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    // A painted dot, not a text bullet glyph.
                    let (dot, _) = ui.allocate_exact_size(
                        egui::Vec2::splat(8.0),
                        egui::Sense::hover(),
                    );
                    ui.painter().circle_filled(
                        dot.center(),
                        4.0,
                        egui::Color32::from_rgb(0xE0, 0x6C, 0x50),
                    );
                    ui.label(
                        RichText::new("Debug mode")
                            .size(12.0)
                            .strong()
                            .color(egui::Color32::from_rgb(0xE0, 0x6C, 0x50)),
                    );
                    ui.label(
                        RichText::new(
                            "tracing to data dir debug/ · bodies stay local unless exported with opt-in",
                        )
                        .size(10.0),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::widgets::button(ui, t, "Export bundle…", crate::widgets::Btn::Primary).clicked() {
                            open_export = true;
                        }
                        if crate::widgets::button(ui, t, "Inspector", crate::widgets::Btn::Secondary).clicked() {
                            open_inspector = true;
                        }
                        if crate::widgets::button(ui, t, "Overlay (F9)", crate::widgets::Btn::Secondary).clicked() {
                            toggle_overlay = true;
                        }
                    });
                });
            });
        if toggle_overlay {
            self.shell.debug.overlay = !self.shell.debug.overlay;
        }
        if open_inspector {
            self.shell.screen = Screen::Debug;
        }
        if open_export {
            self.shell.debug.export_open = true;
        }
        if self.shell.debug.export_open {
            self.draw_debug_export(root);
        }
    }


    /// Records one frame duration for the overlay and answers the
    /// F9 toggle. Only called in debug mode, so a normal session
    /// pays nothing for the overlay.
    pub(crate) fn record_debug_frame(&mut self, ctx: &egui::Context, cpu_usage: Option<f32>) {
        if ctx.input(|i| i.key_pressed(egui::Key::F9)) {
            self.shell.debug.overlay = !self.shell.debug.overlay;
        }
        let now = std::time::Instant::now();
        // CPU time of the previous frame (eframe), not the wall
        // interval between frames: an idle app repainting at the
        // overlay cadence would otherwise read as a 100 ms frame.
        if let Some(cpu) = cpu_usage {
            let ms = cpu * 1000.0;
            if ms < 1000.0 {
                self.shell.debug.frame_ms.push_back(ms);
                while self.shell.debug.frame_ms.len() > 180 {
                    self.shell.debug.frame_ms.pop_front();
                }
            }
        }
        let cutoff = now - std::time::Duration::from_secs(5);
        while self
            .shell
            .debug
            .event_stamps
            .front()
            .is_some_and(|t| *t < cutoff)
        {
            self.shell.debug.event_stamps.pop_front();
        }
        if self.shell.debug.overlay {
            // The overlay is a live readout; keep frames coming
            // while it is up, at a bounded cadence.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// The live performance overlay: frame-time graph with the
    /// 16.7 ms budget line, FPS and p95 from the same ring,
    /// resident memory, archive size, backend event rate and the
    /// pending event queue depth. Every number is measured;
    /// a value the platform cannot give reads "n/a", never a
    /// placeholder.
    pub(crate) fn draw_debug_overlay(&mut self, root: &mut egui::Ui) {
        let frames: Vec<f32> = self.shell.debug.frame_ms.iter().copied().collect();
        let (fps, p95) = frame_stats(&frames);
        let rss = resident_bytes();
        let store = self
            .session
            .archive_reopen
            .as_ref()
            .map(|(path, _)| file_family_bytes(path));
        let event_rate = self.shell.debug.event_stamps.len() as f32 / 5.0;
        let queued = self.session.event_queue.len();
        egui::Window::new("Performance")
            .id(egui::Id::unique("debug_overlay"))
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .anchor(egui::Align2::RIGHT_TOP, egui::Vec2::new(-12.0, 42.0))
            .show(root.ctx(), |ui| {
                ui.set_width(240.0);
                ui.label(RichText::new("Performance (F9)").size(12.0).strong());
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::new(240.0, 56.0), egui::Sense::hover());
                let painter = ui.painter_at(rect);
                let budget_y = rect.bottom() - (16.7 / 50.0) * rect.height();
                painter.line_segment(
                    [egui::pos2(rect.left(), budget_y), egui::pos2(rect.right(), budget_y)],
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(0xE0, 0x6C, 0x50)),
                );
                if frames.len() > 1 {
                    let step = rect.width() / (frames.len() - 1) as f32;
                    let points: Vec<egui::Pos2> = frames
                        .iter()
                        .enumerate()
                        .map(|(i, ms)| {
                            let y = rect.bottom()
                                - (ms.min(50.0) / 50.0) * rect.height();
                            egui::pos2(rect.left() + step * i as f32, y)
                        })
                        .collect();
                    painter.add(egui::Shape::line(
                        points,
                        egui::Stroke::new(1.5, egui::Color32::from_rgb(0x2E, 0xA6, 0x6E)),
                    ));
                }
                ui.label(
                    RichText::new(format!(
                        "frame p95 {p95:.1} ms · {fps:.0} fps · budget 16.7 ms"
                    ))
                    .size(11.0),
                );
                ui.label(
                    RichText::new(format!(
                        "memory {} · archive {}",
                        rss.map_or_else(|| "n/a".to_owned(), format_bytes),
                        store.map_or_else(|| "n/a".to_owned(), format_bytes),
                    ))
                    .size(11.0),
                );
                ui.label(
                    RichText::new(format!(
                        "backend events {event_rate:.1}/s · queued {queued}"
                    ))
                    .size(11.0),
                );
            });
    }

    /// The inspector screen: connection, event stream, message
    /// timeline, gate decisions, scheduler, memory hits, each
    /// with ms-since-start timing from the shared trace ring.
    pub(crate) fn draw_debug_screen(&mut self, root: &mut egui::Ui) {
        egui::CentralPanel::default().show(root, |ui| {
            crate::widgets::show_scroll_area(
                ui,
                "debug_inspector",
                egui::ScrollArea::vertical(),
                |ui| {
                    ui.heading("Debug inspector");
                    let status = if self.session.live_mode {
                        match &self.session.live {
                            Some(s) => format!("live · {:?}", s.status),
                            None => "live · starting".to_owned(),
                        }
                    } else {
                        "demo mode".to_owned()
                    };
                    ui.label(RichText::new(format!("Connection: {status}")).size(12.0));
                    let animating = usize::from(self.shell.anim.picker.is_some());
                    ui.label(
                        RichText::new(format!(
                            "Motion: {} animations started this session, {animating} running now. \
                         Idle frames request no repaints.",
                            self.shell.anim.started
                        ))
                        .size(12.0),
                    );
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Reveal message bodies (local only)").size(12.0));
                        let mut v = self.shell.debug.reveal_bodies;
                        if ui.checkbox(&mut v, "").changed() {
                            self.shell.debug.reveal_bodies = v;
                        }
                    });
                    ui.add_space(SP_2_5);
                    self.trace_section(ui, "Event stream", &["backend", "archive", "ui"]);
                    self.trace_section(ui, "Messages & receipts", &["message", "receipt"]);
                    self.trace_section(ui, "Gate & tool calls", &["gate"]);
                    self.trace_section(ui, "Scheduler", &["scheduler"]);
                    self.trace_section(ui, "Memory retrieval", &["memory"]);
                    self.draw_log_viewer(ui);
                },
            );
        });
    }


    /// Live log viewer: structured records captured from tracing
    /// (see the capture layer in main), filterable by minimum
    /// severity and a substring over module target + message.
    /// Newest first, capped, monospace; empty state says so.
    fn draw_log_viewer(&mut self, ui: &mut egui::Ui) {
        ui.add_space(SP_2_5);
        ui.label(RichText::new("Live logs").size(12.0).strong());
        ui.horizontal(|ui| {
            for (label, rank) in [
                ("All", None),
                ("Error", Some(0u8)),
                ("Warn+", Some(1)),
                ("Info+", Some(2)),
                ("Debug+", Some(3)),
            ] {
                let selected = self.shell.debug.log_max_rank == rank;
                if ui.selectable_label(selected, label).clicked() {
                    self.shell.debug.log_max_rank = rank;
                }
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.shell.debug.log_filter)
                    .hint_text("filter module or text")
                    .desired_width(180.0),
            );
        });
        let entries = core::debug::log_ring()
            .lock()
            .map(|ring| {
                ring.filtered(
                    self.shell.debug.log_max_rank,
                    &self.shell.debug.log_filter,
                    100,
                )
            })
            .unwrap_or_default();
        if entries.is_empty() {
            ui.label(RichText::new("(no log entries match)").size(10.0));
        }
        for entry in entries.iter().rev() {
            ui.label(
                RichText::new(format!(
                    "#{} {:<5} {} {}",
                    entry.seq, entry.level, entry.target, entry.message
                ))
                .size(10.0)
                .monospace(),
            );
        }
    }

    fn trace_section(&self, ui: &mut egui::Ui, title: &str, stages: &[&str]) {
        ui.label(RichText::new(title).size(12.0).strong());
        let mut shown = 0;
        for entry in self.shell.debug.trace.entries().iter().rev() {
            if stages.contains(&entry.stage.as_str()) {
                shown += 1;
                if shown > 30 {
                    break;
                }
                let mut line = format!(
                    "#{} +{}ms [{}] {}",
                    entry.seq, entry.at_ms, entry.stage, entry.summary
                );
                if let Some(d) = entry.duration_ms {
                    line.push_str(&format!(" ({d}ms)"));
                }
                ui.label(RichText::new(line).size(10.0));
                if self.shell.debug.reveal_bodies {
                    if let Some(body) = &entry.body {
                        ui.label(RichText::new(format!("    body: {body}")).size(10.0));
                    }
                }
            }
        }
        if shown == 0 {
            ui.label(RichText::new("(no entries yet)").size(10.0));
        }
        ui.add_space(SP_2);
    }

    /// The export-bundle dialog: states exactly what is included,
    /// bodies opt-in via a separate checkbox with a warning, and
    /// never uploads anything anywhere.
    fn draw_debug_export(&mut self, root: &mut egui::Ui) {
        let t = self.shell.tokens;
        let mut close = false;
        let mut do_export = false;
        egui::Window::new("Export debug bundle")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(root.ctx(), |ui| {
                ui.set_width(430.0);
                ui.label(
                    "The bundle contains: the redacted debug logs, the event \
                     timeline (JSON), a state summary (counts and mode only, \
                     no names or bodies), app/build info, and the latest crash \
                     report if one exists. It is written to the app data \
                     dir under debug/, nothing is uploaded anywhere; attach \
                     it to a GitHub issue yourself if you want to share it.",
                );
                ui.add_space(SP_1_5);
                let mut include = self.shell.debug.include_bodies;
                if ui.checkbox(&mut include, "Include message bodies in the timeline").changed() {
                    self.shell.debug.include_bodies = include;
                }
                if include {
                    ui.label(
                        RichText::new(
                            "Warning: bodies are your private conversations. \
                             Only include them for your own debugging.",
                        )
                        .size(12.0)
                        .color(egui::Color32::from_rgb(0xE0, 0x6C, 0x50)),
                    );
                }
                ui.horizontal(|ui| {
                    if crate::widgets::button(ui, t, "Export bundle", crate::widgets::Btn::Primary)
                        .clicked()
                    {
                        do_export = true;
                    }
                    if crate::widgets::button(ui, t, "Cancel", crate::widgets::Btn::Secondary)
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
        if do_export {
            self.export_debug_bundle();
            close = true;
        }
        if close {
            self.shell.debug.export_open = false;
            self.shell.debug.include_bodies = false;
        }
    }

    /// The machine-readable state dump (RIF-272): mode,
    /// screen, link status and counts only. Never names,
    /// titles, JIDs, phone numbers or message bodies, so the
    /// dump is safe to attach to a bug report or feed an
    /// agent. Schema versioned; see FOR_YOUR_AGENT.md.
    pub(crate) fn state_dump_json(&self) -> String {
        let link = match &self.session.live {
            Some(session) => format!("{:?}", session.status),
            None if self.session.live_mode => "starting".to_owned(),
            None => "demo".to_owned(),
        };
        let fake = self.session.live.as_ref().is_some_and(|s| s.fake);
        let unread: u64 = self.chatlist.chats.iter().map(|c| u64::from(c.unread)).sum();
        let dump = serde_json::json!({
            "schema": 1,
            "app": "whatNext",
            "version": env!("CARGO_PKG_VERSION"),
            "git": env!("WHATNEXT_GIT_HASH"),
            "target": env!("WHATNEXT_TARGET"),
            "screen": self.shell.screen.name(),
            "theme": format!("{:?}", self.shell.theme_choice),
            "single_pane": self.shell.single_pane,
            "portrait": self.shell.portrait,
            "conversation_open": self.shell.conversation_open,
            "live_mode": self.session.live_mode,
            "fake_backend": fake,
            "link_status": link,
            "logged_out": self.session.logged_out,
            "debug_mode": self.shell.debug.mode,
            "dev_protocol": self.shell.debug.dev_protocol,
            "chats": self.chatlist.chats.len(),
            "unread_total": unread,
            "selected_chat": self.chatlist.selected_chat,
            "conversation_messages_loaded": self.conversation.conversation.len(),
            "notice_present": self.shell.notice.is_some(),
            "trace_entries": self.shell.debug.trace.entries().len(),
            "surfaces": QA_SURFACES,
        });
        serde_json::to_string_pretty(&dump).unwrap_or_else(|_| "{}".to_owned())
    }

    /// First-frame consumers for the one-shot dev flags
    /// (--state-dump, --diagnostic-bundle), called from the
    /// shell logic pass so they also run while hidden.
    pub(crate) fn consume_pending_dev_actions(&mut self) {
        if let Some(path) = self.shell.debug.pending_state_dump.take() {
            let dump = self.state_dump_json();
            match write_private(&path, dump.as_bytes()) {
                Ok(()) => self.trace_push("ui", "state dump written", None),
                Err(e) => {
                    self.shell.notice = Some(Notice::error(format!("State dump failed: {e}")));
                }
            }
        }
        if std::mem::take(&mut self.shell.debug.pending_bundle) {
            // One-click means no dialog and no bodies, ever.
            self.shell.debug.include_bodies = false;
            self.export_debug_bundle();
        }
    }

    /// The dev-agent protocol (RIF-273): a local file channel
    /// under `<data dir>/dev-protocol/`, active only with
    /// --dev-protocol. The agent writes `request.json`
    /// (`{"id": "...", "action": "...", ...}`); the app
    /// answers in `response.json` and consumes the request.
    /// Actions: state, surfaces, navigate (screen),
    /// select_chat (chat_id), export_bundle, screenshot.
    /// See FOR_YOUR_AGENT.md for the full contract.
    pub(crate) fn poll_dev_protocol(&mut self, ctx: &egui::Context) {
        if !self.shell.debug.dev_protocol {
            return;
        }
        // Keep polling while the window would otherwise idle.
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let dir = dev_protocol_dir();
        let request_path = dir.join("request.json");
        let Ok(text) = std::fs::read_to_string(&request_path) else {
            return;
        };
        let parsed: Result<serde_json::Value, _> = serde_json::from_str(&text);
        let (id, response) = match parsed {
            Ok(req) => {
                let id = req["id"].as_str().unwrap_or("").to_owned();
                if !id.is_empty() && self.shell.debug.last_dev_request.as_deref() == Some(&id) {
                    return;
                }
                self.shell.debug.last_dev_request = Some(id.clone());
                let action = req["action"].as_str().unwrap_or("");
                let result = self.dev_action(ctx, action, &req);
                let response = match result {
                    Ok(value) => serde_json::json!({"id": id, "ok": true, "result": value}),
                    Err(message) => {
                        serde_json::json!({"id": id, "ok": false, "error": message})
                    }
                };
                (id, response)
            }
            Err(e) => (
                String::new(),
                serde_json::json!({"id": "", "ok": false, "error": format!("bad request json: {e}")}),
            ),
        };
        let _ = id;
        let _ = std::fs::create_dir_all(&dir);
        let tmp = dir.join("response.json.tmp");
        if write_private(&tmp, response.to_string().as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join("response.json"));
        }
        let _ = std::fs::remove_file(&request_path);
    }

    fn dev_action(
        &mut self,
        ctx: &egui::Context,
        action: &str,
        req: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        match action {
            "state" => serde_json::from_str(&self.state_dump_json())
                .map_err(|e| format!("state dump did not round-trip: {e}")),
            "surfaces" => Ok(serde_json::json!({"surfaces": QA_SURFACES})),
            "navigate" => {
                let name = req["screen"].as_str().ok_or("navigate needs a screen name")?;
                let screen = Screen::parse(name)
                    .ok_or_else(|| format!("unknown screen {name}; see surfaces"))?;
                self.shell.screen = screen;
                Ok(serde_json::json!({"screen": screen.name()}))
            }
            "select_chat" => {
                let chat_id = req["chat_id"].as_u64().ok_or("select_chat needs a chat_id")?;
                if !self.chatlist.chats.iter().any(|c| c.id == chat_id) {
                    return Err(format!("no chat with id {chat_id} in the list"));
                }
                self.chatlist.selected_chat = chat_id;
                self.shell.conversation_open = true;
                Ok(serde_json::json!({"selected_chat": chat_id}))
            }
            "export_bundle" => {
                self.shell.debug.include_bodies = false;
                self.export_debug_bundle();
                Ok(serde_json::json!({
                    "bundle": backend::data_dir().join("debug").join("whatNext-debug-bundle.zip").display().to_string()
                }))
            }
            "screenshot" => {
                let path = dev_protocol_dir().join("screenshot.png");
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                    egui::ScreenshotCallback::new(move |image| {
                        if let Some(png) = encode_png(&image) {
                            let _ = write_private(&path, &png);
                        }
                    }),
                ));
                Ok(serde_json::json!({
                    "screenshot": dev_protocol_dir().join("screenshot.png").display().to_string(),
                    "note": "written on the next frame"
                }))
            }
            other => Err(format!(
                "unknown action {other}; actions: state, surfaces, navigate, select_chat, export_bundle, screenshot"
            )),
        }
    }

    fn export_debug_bundle(&mut self) {
        let dir = backend::data_dir().join("debug");
        let _ = std::fs::create_dir_all(&dir);
        // Current debug logs (contents redacted again in builder).
        let mut logs: Vec<(String, String)> = Vec::new();
        if let Ok(read) = std::fs::read_dir(&dir) {
            for entry in read.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.ends_with(".log") {
                    if let Ok(text) = std::fs::read_to_string(entry.path()) {
                        logs.push((name, text));
                    }
                }
            }
        }
        // Latest crash report, if any.
        let mut crash: Option<String> = None;
        let crashes = backend::data_dir().join("crashes");
        if let Ok(read) = std::fs::read_dir(&crashes) {
            let mut files: Vec<std::path::PathBuf> = read.flatten().map(|e| e.path()).collect();
            files.sort();
            if let Some(last) = files.last() {
                crash = std::fs::read_to_string(last).ok();
            }
        }
        let build_info = format!(
            "whatNext {}\ngit: {}\ntarget: {}\ndebug mode bundle",
            env!("CARGO_PKG_VERSION"),
            env!("WHATNEXT_GIT_HASH"),
            env!("WHATNEXT_TARGET"),
        );
        let inputs = debug::BundleInputs {
            timeline_json: self.shell.debug.trace.export_json(self.shell.debug.include_bodies),
            logs,
            build_info,
            crash_report: crash,
            state_summary_json: self.state_dump_json(),
        };
        let bytes = match debug::build_bundle(&inputs) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.shell.notice = Some(Notice::error(format!("Bundle export failed: {e}")));
                return;
            }
        };
        let path = dir.join("whatNext-debug-bundle.zip");
        match crate::extras::write_file_atomic(&path, &bytes) {
            Ok(()) => {
                // The bundle can hold redacted message bodies
                // (only with the user's opt-in above) and sits at
                // this fixed path until the next export: make it
                // owner-only on Unix instead of leaving it at
                // default permissions.
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
                }
                self.shell.notice =
                    Some(Notice::info(format!("Debug bundle written to {}", path.display())));
                self.trace_push("ui", "debug bundle exported", None);
            }
            Err(e) => {
                self.shell.notice = Some(Notice::error(format!("Bundle export failed: {e}")));
            }
        }
    }
}

/// The dev-protocol channel directory in the app data dir.
fn dev_protocol_dir() -> std::path::PathBuf {
    backend::data_dir().join("dev-protocol")
}

/// Writes a file owner-only on Unix (state dumps and protocol
/// responses carry session shape; screenshots carry pixels).
fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Encodes an egui screenshot as PNG bytes.
fn encode_png(image: &egui::ColorImage) -> Option<Vec<u8>> {
    let [width, height] = image.size;
    let mut rgba = Vec::with_capacity(width * height * 4);
    for pixel in &image.pixels {
        rgba.extend_from_slice(&pixel.to_array());
    }
    let mut png = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png);
    image::ImageEncoder::write_image(
        encoder,
        &rgba,
        width as u32,
        height as u32,
        image::ExtendedColorType::Rgba8,
    )
    .ok()?;
    Some(png)
}

/// FPS (from the mean) and p95 frame time in ms over the ring.
/// Empty ring reads (0, 0): no frames measured yet.
fn frame_stats(frames: &[f32]) -> (f32, f32) {
    if frames.is_empty() {
        return (0.0, 0.0);
    }
    let mean = frames.iter().sum::<f32>() / frames.len() as f32;
    let fps = if mean > 0.0 { 1000.0 / mean } else { 0.0 };
    let mut sorted = frames.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((sorted.len() as f32 * 0.95).ceil() as usize).saturating_sub(1);
    (fps, sorted[idx.min(sorted.len() - 1)])
}

/// Human bytes for the overlay: B, KiB, MiB, GiB at one decimal.
fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Size of a database file plus its `-wal`/`-shm` sidecars.
fn file_family_bytes(path: &std::path::Path) -> u64 {
    let mut total = std::fs::metadata(path).map_or(0, |m| m.len());
    for suffix in ["-wal", "-shm"] {
        let side = path.with_file_name(format!(
            "{}{suffix}",
            path.file_name().unwrap_or_default().to_string_lossy()
        ));
        total += std::fs::metadata(side).map_or(0, |m| m.len());
    }
    total
}

/// Resident set size of this process. Linux reads VmRSS from
/// /proc; other platforms report `None` and the overlay shows
/// "n/a" instead of inventing a number.
fn resident_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        parse_vmrss(&status)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Parses the VmRSS line (kB) out of /proc/self/status text.
#[cfg(any(target_os = "linux", test))]
fn parse_vmrss(status: &str) -> Option<u64> {
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb * 1024);
        }
    }
    None
}

/// Trace summary for a sync progress report.
fn sync_progress_summary(percent: &Option<u32>) -> String {
    match percent {
        Some(p) => format!("SyncProgress {p}%"),
        None => "SyncProgress".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Args;
    use backend::{LiveChat, LiveChatKind, LiveMessage};

    fn debug_app() -> App {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = App::new(Args::from_env(), &ctx);
        app.shell.debug.mode = true;
        app
    }

    /// Trace summaries are mirrored to the
    /// debug log file and exported in bundles, so they must not
    /// carry contact names or group titles. Chats and senders
    /// are identified by JID only, whose phone digits the ring's
    /// redaction masks.
    #[test]
    fn frame_stats_and_byte_formatting_are_measured_not_invented() {
        assert_eq!(frame_stats(&[]), (0.0, 0.0));
        let (fps, p95) = frame_stats(&[10.0; 20]);
        assert!((fps - 100.0).abs() < 0.01, "{fps}");
        assert_eq!(p95, 10.0);
        let (_, p95) = frame_stats(&(1..=100).map(|n| n as f32).collect::<Vec<_>>());
        assert_eq!(p95, 95.0);
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KiB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MiB");
        assert_eq!(parse_vmrss("Name:\tx\nVmRSS:\t  2048 kB\n"), Some(2048 * 1024));
        assert_eq!(parse_vmrss("Name:\tx\n"), None);
    }

    #[test]
    fn trace_summaries_carry_no_names() {
        let mut app = debug_app();
        app.trace_event(&BackendEvent::ChatUpsert(LiveChat {
            jid: "6281234567890@s.whatsapp.net".to_owned(),
            title: "Alice Johnson".to_owned(),
            kind: LiveChatKind::Dm,
            preview: "hi".to_owned(),
            preview_sender: None,
            timestamp: 1_700_000_000,
            unread: 0,
            unread_reported: false,
            archived: false,
            locked: false,
            pinned: false,
            ephemeral_secs: 0,
            muted: false,
            mute_until: 0,
            parent_jid: None,
            is_parent: false,
            from_history: false,
        }));
        let mut msg = LiveMessage::text(
            "m1",
            "6281234567890@s.whatsapp.net",
            Some("Alice Johnson".to_owned()),
            "hello".to_owned(),
            1_700_000_000,
            false,
        );
        msg.sender_jid = Some("6281234567890@s.whatsapp.net".to_owned());
        app.trace_event(&BackendEvent::MessageUpsert(msg));

        let entries = app.shell.debug.trace.entries();
        assert_eq!(entries.len(), 2);
        for entry in &entries {
            assert!(
                !entry.summary.contains("Alice Johnson"),
                "a display name reached the trace: {}",
                entry.summary
            );
            assert!(
                !entry.summary.contains("6281234567890"),
                "an unmasked phone number reached the trace: {}",
                entry.summary
            );
        }
        assert!(entries[0].summary.starts_with("ChatUpsert "), "{}", entries[0].summary);
        assert!(entries[1].summary.contains("from ***90@s.whatsapp.net"), "{}", entries[1].summary);
    }

    /// The state dump is counts and mode only: no chat title
    /// from the demo dataset may appear in it, and it must
    /// parse as JSON with the documented schema fields.
    #[test]
    fn state_dump_carries_counts_not_content() {
        let app = debug_app();
        let dump = app.state_dump_json();
        let value: serde_json::Value = serde_json::from_str(&dump).expect("dump is JSON");
        assert_eq!(value["schema"], 1);
        assert_eq!(value["screen"], app.shell.screen.name());
        assert!(value["chats"].as_u64().is_some());
        assert!(value["surfaces"].as_array().is_some_and(|s| !s.is_empty()));
        for chat in &app.chatlist.chats {
            if chat.title.len() > 3 {
                assert!(!dump.contains(&chat.title), "chat title leaked: {}", chat.title);
            }
        }
    }

    /// Protocol actions navigate and reject unknown input
    /// with a named error instead of panicking.
    #[test]
    fn dev_actions_navigate_and_reject_unknown() {
        let mut app = debug_app();
        let ctx = egui::Context::default();
        let ok = app
            .dev_action(&ctx, "navigate", &serde_json::json!({"screen": "settings"}))
            .expect("navigate works");
        assert_eq!(ok["screen"], "settings");
        assert_eq!(app.shell.screen, Screen::Settings);
        assert!(app.dev_action(&ctx, "navigate", &serde_json::json!({"screen": "nope"})).is_err());
        assert!(app.dev_action(&ctx, "bogus", &serde_json::json!({})).is_err());
        assert!(app
            .dev_action(&ctx, "select_chat", &serde_json::json!({"chat_id": 999_999}))
            .is_err());
        let state = app.dev_action(&ctx, "state", &serde_json::json!({})).expect("state works");
        assert_eq!(state["screen"], "settings");
    }
}
