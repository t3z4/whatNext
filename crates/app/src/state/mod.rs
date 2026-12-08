//! Application state: CLI arguments, screens, and the root app struct.
//! No drawing happens here beyond construction.

use crate::theme::apply_visuals;
use core::filter::ChatFilter;
use core::model::{Chat, Message};
use core::theme::{ThemeId, Tokens};
use eframe::egui::{self};

mod new_chat;
mod services;
mod session;
pub(crate) use new_chat::NewChatState;
pub(crate) use services::Services;
pub(crate) use session::{InteractiveAnswer, ReceiptEntry, SessionState};

mod chatlist;
mod conversation;
mod panels;
pub(crate) use chatlist::{ChatListState, RowMenuState};
pub(crate) use conversation::ConversationState;
pub(crate) use panels::PanelState;
pub(crate) use panels::PendingCommunityCreate;
pub(crate) use panels::{dock_overlays, ChannelFindFilter, GallerySection, DOCK_WIDTH};
pub(crate) use panels::{
    insert_decode_negative, upsert_status, StagedStatusMedia, StatusEntry, StatusViewer,
    UpdatesState,
};

mod calls;
mod media;
mod settings;
mod shell;
pub(crate) use calls::{CallDialState, CallState};
pub(crate) use media::MediaState;
pub(crate) use settings::SettingsState;
pub(crate) use shell::ShellState;

mod args;
mod business;
mod catalog;
mod composer;
mod construct;
mod drafts;
mod groups;
mod layout;
mod pickers;
mod presence;
mod prompts;
mod root;
mod search;

pub(crate) use args::{resolve_tokens, Args, TreatmentOverride};
pub(crate) use business::{
    BusinessState, LabelPickerTarget, OwnBusinessCategoryForm, OwnBusinessField,
    OwnBusinessForm,
};
pub(crate) use catalog::{
    CatalogState, LabelForm, ListsCreateDraft, OrderDialog, OrderDialogState, ProductDetail,
    ProductImageMap, ProductImageState,
};
pub(crate) use composer::{
    ComposerState, MentionPick, Notice, NoticeAction, NoticeKind, ParkedComposer, TextSelection,
    NOTICE_INFO_TTL,
};
pub(crate) use drafts::{
    CameraCapture, EventDraft, LocationDraft, PollDraft, StagedKind, StagedMedia, StagedSendState,
};
pub(crate) use groups::{
    GroupPermissions, GroupsState, MemberRow, NewChatContact, NewChatStep, ReportedRow,
};
pub(crate) use layout::{
    composer_left, effective_pixels_per_point, layout_mode_for_content, layout_mode_for_size,
    list_panel_width, LayoutMode, Screen, CHAT_MIN_WIDTH, LIST_PANEL_MIN_WIDTH, LIST_PANEL_WIDTH,
    RAIL_WIDTH,
};
pub(crate) use pickers::{PickerState, StickerPackView, UpdateState};
pub(crate) use presence::{
    AnimState, ContactPresence, DebugState, PhotoFetchState, VoiceFetchState,
};
pub(crate) use prompts::{
<<<<<<< HEAD
    CodeError, CodePrompt, ConfirmFocusGuard, MenuChoice, PairMode, UiConfirm,
    live_create_error, qa_code_entry, qa_code_prompt, qa_code_repeat, validate_new_code,
=======
    live_create_error, qa_code_entry, qa_code_prompt, qa_code_repeat, validate_new_code, CodeError,
    CodePrompt, ConfirmFocusFrame, ConfirmFocusGuard, MenuChoice, PairMode, UiConfirm,
>>>>>>> origin/style/toolchain-fmt-drift
};
pub(crate) use root::{now_unix, today_string, unread_divider_for, App, UnreadDivider};
pub(crate) use search::{ChatSearch, CropAspect, GlobalHit, GlobalSearch, PhotoEditor, SearchHit};

#[cfg(test)]
mod tests;
