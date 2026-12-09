//! The community view's behavior, painted end to end: the
//! overview panel's hierarchy and navigation, the home's
//! section structure, and the create flow's payload.
//! Split out of `communities.rs` (module-fence size rule);
//! the module is wired in there.

#[cfg(test)]
#[allow(clippy::module_inception)]
mod community_view_tests {
    use crate::live::{LinkStatus, LiveSession};
    use crate::state::{App, Args};
    use std::collections::{HashMap, HashSet};

    fn demo_app(ctx: &egui::Context) -> App {
        crate::theme::install_fonts(ctx);
        let mut app = App::new(Args::for_test(), ctx);
        app.session.live = None;
        app.session.live_mode = false;
        app.chatlist.chats = core::model::demo_chats();
        app
    }

    fn run_panel(
        app: &mut App,
        ctx: &egui::Context,
        frame: &mut u32,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        *frame += 1;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1440.0, 900.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(*frame) * 0.05),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("community_panel_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_communities_panel(&mut root);
        });
        out.textures_delta.clear();
        out
    }

    fn run_home(
        app: &mut App,
        ctx: &egui::Context,
        frame: &mut u32,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        *frame += 1;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1180.0, 760.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(*frame) * 0.05),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("community_home_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_community_home(&mut root);
        });
        out.textures_delta.clear();
        out
    }

    fn settle_panel(app: &mut App, ctx: &egui::Context, frame: &mut u32) -> egui::FullOutput {
        let mut out = run_panel(app, ctx, frame, Vec::new());
        for _ in 0..3 {
            out = run_panel(app, ctx, frame, Vec::new());
        }
        out
    }

    fn settle_home(app: &mut App, ctx: &egui::Context, frame: &mut u32) -> egui::FullOutput {
        let mut out = run_home(app, ctx, frame, Vec::new());
        for _ in 0..3 {
            out = run_home(app, ctx, frame, Vec::new());
        }
        out
    }

    fn text_rect(out: &egui::FullOutput, needle: &str) -> Option<egui::Rect> {
        out.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(galley) if galley.galley.job.text.contains(needle) => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
    }

    /// The same lookup with an exact whole-job match: for row
    /// titles that also appear inside longer prose on the same
    /// surface (the demo community's description mentions its
    /// Announcements group by name).
    fn text_rect_exact(out: &egui::FullOutput, needle: &str) -> Option<egui::Rect> {
        out.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(galley) if galley.galley.job.text.trim() == needle => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
    }

    fn click_panel(app: &mut App, ctx: &egui::Context, frame: &mut u32, pos: egui::Pos2) {
        run_panel(app, ctx, frame, vec![egui::Event::PointerMoved(pos)]);
        let button = |pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run_panel(app, ctx, frame, vec![button(true)]);
        run_panel(app, ctx, frame, vec![button(false)]);
    }

    /// The header row is the way into the community: clicking
    /// it opens the community's home (before this lane it only
    /// toggled the inline expansion, and no production click
    /// reached the home at all).
    #[test]
    fn panel_header_click_opens_the_community_home() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let mut frame = 0;
        let out = settle_panel(&mut app, &ctx, &mut frame);
        let name = text_rect(&out, "Downtown Community").expect("the community header paints");
        click_panel(&mut app, &ctx, &mut frame, name.center());
        settle_panel(&mut app, &ctx, &mut frame);
        assert_eq!(app.panels.open_community, Some(1), "the header opens the home");
        assert!(app.panels.community_home_from_overview);
    }

    /// The hierarchy treatment: the announcement row sits
    /// indented under its community's header, on a connector
    /// line, instead of flush with it as a peer row.
    #[test]
    fn panel_children_sit_indented_on_a_connector() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let mut frame = 0;
        let out = settle_panel(&mut app, &ctx, &mut frame);
        let name = text_rect(&out, "Downtown Community").expect("the header paints");
        let announcement =
            text_rect_exact(&out, "Announcements").expect("the announcement row paints");
        assert!(
            announcement.left() > name.left() + 20.0,
            "the announcement row is indented under the header: name {:?}, announcement {:?}",
            name,
            announcement
        );
        let connector = out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::LineSegment { points, .. } => {
                (points[0].x - points[1].x).abs() < 0.5
                    && (points[1].y - points[0].y) > 40.0
                    && points[0].x < announcement.left()
            }
            _ => false,
        });
        assert!(connector, "a vertical connector runs through the children block");
    }

    /// The home files the announcement group inside Your
    /// groups (with the chat-list caption), not in a section
    /// of its own above them.
    #[test]
    fn home_files_the_announcement_under_your_groups() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        app.panels.open_community = Some(1);
        let mut frame = 0;
        let out = settle_home(&mut app, &ctx, &mut frame);
        let label = text_rect(&out, "Groups you're in").expect("the section paints");
        let caption =
            text_rect(&out, "Shown together in the chat list").expect("the caption paints");
        let announcement = text_rect_exact(&out, "Announcements").expect("the row paints");
        assert!(caption.top() > label.bottom() - 1.0, "the caption rides under the label");
        assert!(
            announcement.top() > label.bottom(),
            "the announcement row follows the Your groups label: label {:?}, row {:?}",
            label,
            announcement
        );
    }

    /// Archived subgroups leave the Your groups list and sit
    /// behind the See archive expander until it opens.
    #[test]
    fn home_parks_archived_groups_behind_see_archive() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let archived_title = {
            let chat = app.chatlist.chats.iter_mut().find(|c| c.id == 1).expect("group 1 exists");
            chat.archived = true;
            chat.title.clone()
        };
        app.panels.open_community = Some(1);
        let mut frame = 0;
        let out = settle_home(&mut app, &ctx, &mut frame);
        assert!(text_rect(&out, "See archive").is_some(), "the expander paints");
        assert!(
            text_rect(&out, &archived_title).is_none(),
            "the archived group stays hidden while collapsed"
        );
        app.panels.community_archive_open = Some(1);
        let out = settle_home(&mut app, &ctx, &mut frame);
        assert!(
            text_rect(&out, &archived_title).is_some(),
            "the archived group shows once the expander opens"
        );
    }

    /// A demo creation files the description the form
    /// collected on the new community.
    #[test]
    fn demo_create_stores_the_description() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        app.panels.community_create_name = "Harbor Lights".to_owned();
        app.panels.community_create_description = "For the harbor crew.".to_owned();
        assert!(crate::community::community_create::do_create_community(&mut app));
        let created = app
            .communities_real()
            .into_iter()
            .find(|c| c.name == "Harbor Lights")
            .expect("the community registered");
        assert_eq!(created.description.as_deref(), Some("For the harbor crew."));
    }

    fn live_session(
        cmd_tx: std::sync::mpsc::Sender<backend::BackendCommand>,
        evt_rx: std::sync::mpsc::Receiver<backend::BackendEvent>,
    ) -> LiveSession {
        LiveSession {
            saved_contacts: HashMap::new(),
            saved_contact_forms: HashMap::new(),
            retired_contact_forms: HashMap::new(),
            saved_contacts_report_step: 0,
            orphaned_contact_forms: HashSet::new(),
            chat_positions: HashMap::new(),
            pending_archive: None,
            channels: backend::BackendChannels { commands: cmd_tx, events: evt_rx },
            status: LinkStatus::Linked,
            qr: None,
            qr_expires_at: None,
            pair_code: None,
            pair_code_at: None,
            passkey: None,
            passkey_ceremony: Default::default(),
            account: String::new(),
            meta_ai_jid: None,
            connected_at: None,
            syncing: false,
            sync_paused: false,
            sync_last_activity: None,
            synced_once: false,
            roster_generation: 0,
            archive_starred_generation: 0,
            seeded_unread: HashSet::new(),
            msg_index: HashMap::new(),
            msg_index_complete: HashSet::new(),
            ephemeral_index: std::collections::BTreeMap::new(),
            store: None,
            jids: HashMap::new(),
            messages: HashMap::new(),
            times: HashMap::new(),
            fake: true,
            logout_requested: false,
            flags: HashMap::new(),
            engaged_chats: HashSet::new(),
            photo_refs: HashMap::new(),
            voice_refs: HashMap::new(),
            video_refs: HashMap::new(),
            video_thumbs: HashMap::new(),
            poster_refs: HashMap::new(),
            video_dims: HashMap::new(),
            document_refs: HashMap::new(),
            gif_videos: HashSet::new(),
            sticker_anim: HashMap::new(),
            sticker_thumbs: HashMap::new(),
            document_thumbs: HashMap::new(),
            location_thumbs: HashMap::new(),
            preview_thumbs: HashMap::new(),
            view_once_ids: HashSet::new(),
            verified_names: HashMap::new(),
            verified_levels: HashMap::new(),
            verified_checked: HashSet::new(),
            sticker_refs: HashMap::new(),
            photo_thumbs: HashMap::new(),
            message_mentions: HashMap::new(),
            names: HashMap::new(),
            avatar_bytes: HashMap::new(),
            media_thumb_budget: crate::live::ByteBudget::default(),
            avatar_byte_budget: crate::live::ByteBudget::default(),
            avatar_missing: HashMap::new(),
            avatar_requested: HashSet::new(),
            history: HashMap::new(),
            channel_meta: HashMap::new(),
            channel_infos: HashMap::new(),
            server_ids: HashMap::new(),
            channel_history: HashMap::new(),
            pending_channel_votes: HashMap::new(),
            channels_list_requested: false,
            channel_info_requested: HashSet::new(),
            history_armed: HashSet::new(),
            paged_chats: HashSet::new(),
            paged_to_start: HashSet::new(),
            history_boundary: HashSet::new(),
            poll_ballots: HashMap::new(),
            event_ballots: HashMap::new(),
        }
    }

    /// A live creation sends the description with the create
    /// command, and when the creation lands, the description
    /// is filed on the community and the picked picture goes
    /// out as its group picture.
    #[test]
    fn live_create_sends_description_and_applies_the_picture_on_created() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = App::new(Args::for_test(), &ctx);
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<backend::BackendCommand>();
        let (_evt_tx, evt_rx) = std::sync::mpsc::channel::<backend::BackendEvent>();
        app.session.live = Some(live_session(cmd_tx, evt_rx));
        app.session.live_mode = true;
        let tex = ctx.load_texture(
            "create-proof",
            egui::ColorImage::new([4, 4], vec![egui::Color32::RED; 16]),
            egui::TextureOptions::default(),
        );
        app.panels.community_create_name = "Harbor Lights".to_owned();
        app.panels.community_create_description = "For the harbor crew.".to_owned();
        app.panels.community_create_picture = Some((vec![9, 8, 7], tex));
        assert!(
            crate::community::community_create::do_create_community(&mut app),
            "the create dispatches"
        );
        match cmd_rx.try_recv() {
            Ok(backend::BackendCommand::CreateCommunity { name, description }) => {
                assert_eq!(name, "Harbor Lights");
                assert_eq!(description.as_deref(), Some("For the harbor crew."));
            }
            other => panic!("the first command is the create: {other:?}"),
        }
        crate::community::community_create::register_created_community(
            &mut app,
            "3000000001@g.us",
            "Harbor Lights",
        );
        let created = app
            .session
            .session_communities
            .iter()
            .find(|c| c.name == "Harbor Lights")
            .expect("the community registered");
        assert_eq!(created.description.as_deref(), Some("For the harbor crew."));
        match cmd_rx.try_recv() {
            Ok(backend::BackendCommand::SetGroupPicture { chat_jid, image }) => {
                assert_eq!(chat_jid, "3000000001@g.us");
                assert_eq!(image, Some(vec![9, 8, 7]));
            }
            other => panic!("the picture follows the creation: {other:?}"),
        }
    }

    /// Two communities may share a name: the second
    /// creation registers under its own JID with its
    /// description and picture, instead of being dropped
    /// as a name duplicate (which also stranded the Busy
    /// card). The same community reported twice registers
    /// once.
    #[test]
    fn a_second_community_with_the_same_name_still_registers() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = App::new(Args::for_test(), &ctx);
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<backend::BackendCommand>();
        let (_evt_tx, evt_rx) = std::sync::mpsc::channel::<backend::BackendEvent>();
        app.session.live = Some(live_session(cmd_tx, evt_rx));
        app.session.live_mode = true;
        crate::community::community_create::register_created_community(
            &mut app,
            "3000000001@g.us",
            "Harbor Lights",
        );
        app.panels.pending_community_create = Some(crate::state::PendingCommunityCreate {
            name: "Harbor Lights".to_owned(),
            description: Some("The second harbor.".to_owned()),
            picture: Some(vec![4, 5, 6]),
        });
        app.shell.notice = Some(crate::state::Notice::busy("Creating".to_owned()));
        crate::community::community_create::register_created_community(
            &mut app,
            "3000000002@g.us",
            "Harbor Lights",
        );
        let same_name: Vec<_> = app
            .session
            .session_communities
            .iter()
            .filter(|c| c.name == "Harbor Lights")
            .collect();
        assert_eq!(same_name.len(), 2, "both same-name communities register");
        assert!(
            same_name.iter().any(|c| c.description.as_deref() == Some("The second harbor.")),
            "the second community keeps its description"
        );
        assert!(app.shell.notice.is_none(), "the Busy card clears");
        match cmd_rx.try_recv() {
            Ok(backend::BackendCommand::SetGroupPicture { chat_jid, image }) => {
                assert_eq!(chat_jid, "3000000002@g.us");
                assert_eq!(image, Some(vec![4, 5, 6]));
            }
            other => panic!("the second picture goes out: {other:?}"),
        }
        // The same JID reported again is one community.
        crate::community::community_create::register_created_community(
            &mut app,
            "3000000002@g.us",
            "Harbor Lights",
        );
        assert_eq!(
            app.session
                .session_communities
                .iter()
                .filter(|c| c.name == "Harbor Lights")
                .count(),
            2,
            "a repeated report of one community registers once"
        );
    }

    /// A pending create payload is claimed only by its own
    /// community's event: an earlier create landing after a
    /// second was dispatched registers plain, and the
    /// second create's description and picture stay pending
    /// for its own event.
    #[test]
    fn a_pending_community_payload_waits_for_its_own_event() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = App::new(Args::for_test(), &ctx);
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<backend::BackendCommand>();
        let (_evt_tx, evt_rx) = std::sync::mpsc::channel::<backend::BackendEvent>();
        app.session.live = Some(live_session(cmd_tx, evt_rx));
        app.session.live_mode = true;
        app.panels.pending_community_create = Some(crate::state::PendingCommunityCreate {
            name: "Second Harbor".to_owned(),
            description: Some("For the second harbor.".to_owned()),
            picture: Some(vec![7, 8, 9]),
        });
        crate::community::community_create::register_created_community(
            &mut app,
            "3000000001@g.us",
            "First Harbor",
        );
        let first = app
            .session
            .session_communities
            .iter()
            .find(|c| c.name == "First Harbor")
            .expect("the earlier community registers");
        assert!(first.description.is_none(), "it does not claim the second payload");
        assert!(
            app.panels.pending_community_create.is_some(),
            "the second payload stays pending"
        );
        assert!(cmd_rx.try_recv().is_err(), "no picture is sent for the wrong community");
        crate::community::community_create::register_created_community(
            &mut app,
            "3000000002@g.us",
            "Second Harbor",
        );
        let second = app
            .session
            .session_communities
            .iter()
            .find(|c| c.name == "Second Harbor")
            .expect("the second community registers");
        assert_eq!(second.description.as_deref(), Some("For the second harbor."));
        assert!(app.panels.pending_community_create.is_none(), "its own event consumes it");
    }
}
