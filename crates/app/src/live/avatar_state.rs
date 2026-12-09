//! Avatar picture-state resolution: photo, loading or known
//! absent, so surfaces paint the lazy-load skeleton while a
//! picture fetch is in flight and the native default avatar
//! only for an identity known to have no picture.

use crate::state::App;

/// One identity's picture state for painting: the photo
/// when it landed, `Loading` while its fetch is in flight
/// (the skeleton disc paints), `Absent` only when the
/// identity is known to have no picture (a fresh negative)
/// or no fetch can run. Callers run `ensure_avatar` first,
/// exactly as for [`App::live_avatar`]: a first paint arms
/// the fetch and reads `Loading` on that same frame, so a
/// picture that may still arrive never wears the default
/// avatar in the meantime.
pub(crate) fn avatar_state(app: &App, jid: &str) -> crate::widgets::AvatarPhoto {
    if let Some(tex) = app.live_avatar(jid) {
        return crate::widgets::AvatarPhoto::Photo(tex.id());
    }
    let Some(session) = &app.session.live else {
        return crate::widgets::AvatarPhoto::Absent;
    };
    if session.avatar_requested.contains(jid) {
        return crate::widgets::AvatarPhoto::Loading;
    }
    if let Some(answered_at) = session.avatar_missing.get(jid) {
        let now = i64::try_from(crate::state::now_unix()).unwrap_or(0);
        if now - answered_at < 86_400 {
            return crate::widgets::AvatarPhoto::Absent;
        }
        // A stale negative is re-asked by ensure_avatar on
        // this paint, which arms the request before this
        // reads; reaching here means the re-ask could not
        // leave, so the known-absent answer still stands.
        return crate::widgets::AvatarPhoto::Absent;
    }
    crate::widgets::AvatarPhoto::Absent
}

/// Member picture state for surfaces that paint the avatar.
pub(crate) fn member_avatar_state(
    app: &mut App,
    ctx: &egui::Context,
    jid: &str,
    label: &str,
) -> crate::widgets::AvatarPhoto {
    if app.session.live.is_some() {
        app.ensure_avatar(ctx, jid);
        avatar_state(app, jid)
    } else {
        app.demo_avatar(ctx, label).into()
    }
}

/// Chat picture state for surfaces that paint the avatar.
/// A live chat
/// whose JID is not mapped yet is still loading its
/// identity, so it reads `Loading`, never the default.
pub(crate) fn chat_avatar_state(
    app: &mut App,
    ctx: &egui::Context,
    chat: &core::model::Chat,
) -> crate::widgets::AvatarPhoto {
    chat_avatar_state_for(app, ctx, chat.id, chat.kind, &chat.title)
}

/// Chat picture state by identity, without the `Chat`.
pub(crate) fn chat_avatar_state_for(
    app: &mut App,
    ctx: &egui::Context,
    id: u64,
    kind: core::model::ChatKind,
    title: &str,
) -> crate::widgets::AvatarPhoto {
    if app.session.live.is_some() {
        let jid = app.session.live.as_ref().and_then(|s| s.jids.get(&id)).cloned();
        if let Some(jid) = jid {
            app.ensure_avatar(ctx, &jid);
            return avatar_state(app, &jid);
        }
        return crate::widgets::AvatarPhoto::Loading;
    }
    if kind == core::model::ChatKind::Dm {
        return app.demo_avatar(ctx, title).into();
    }
    crate::widgets::AvatarPhoto::Absent
}
