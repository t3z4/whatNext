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
pub(crate) use session::{AccountSlot, InteractiveAnswer, ReceiptEntry, SessionState};

mod chatlist;
mod conversation;
mod panels;
pub(crate) use chatlist::{ChatListState, RowMenuQa, RowMenuState};
pub(crate) use conversation::ConversationState;
pub(crate) use panels::PanelState;
pub(crate) use panels::PendingCommunityCreate;
pub(crate) use panels::{dock_overlays, GallerySection, DOCK_WIDTH};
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
pub(crate) use settings::{SettingsState, SettingsTabState};
pub(crate) use shell::ShellState;

pub(crate) use construct::demo_seed_chats;
mod args;
mod args_helpers;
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
mod surfaces;

pub(crate) use args::{resolve_tokens, Args, TreatmentOverride};
pub(crate) use business::{
    BusinessState, LabelPickerTarget, OwnBusinessCategoryForm, OwnBusinessField, OwnBusinessForm,
    OwnBusinessInvalid, OwnBusinessQa,
};
pub(crate) use catalog::{
    CatalogState, CatalogView, LabelForm, ListsCreateDraft, OrderDialog, OrderDialogState,
    ProductDetail, ProductImageMap, ProductImageState,
};
#[cfg(test)]
pub(crate) use composer::NOTICE_INFO_TTL;
pub(crate) use composer::{
    ComposerState, MentionPick, Notice, NoticeAction, NoticeKind, ParkedComposer, TextSelection,
};
pub(crate) use drafts::{
    CameraCapture, EventDraft, LocationDraft, LocationFetch, LocationSearchHit,
    LocationSearchState, LocationTile, PollDraft, StagedKind, StagedMedia, StagedReadResult,
    StagedSendState,
};
pub(crate) use groups::{
    GroupPermissions, GroupsState, JoinPreview, MemberRow, NewChatContact, NewChatStep, ReportedRow,
};
pub(crate) use layout::{
    composer_left, layout_mode_for_content, list_panel_width, LayoutMode, Screen, CHAT_MIN_WIDTH,
    RAIL_WIDTH,
};
#[cfg(test)]
pub(crate) use layout::{layout_mode_for_size, LIST_PANEL_MIN_WIDTH, LIST_PANEL_WIDTH};
pub(crate) use pickers::{PickerState, StickerPackView, UpdateState};
pub(crate) use presence::{
    AnimState, ContactPresence, DebugState, PhotoFetchState, VoiceFetchState,
};
pub(crate) use prompts::{
    create_lock_code, live_create_error, qa_code_entry, qa_code_prompt, qa_code_repeat,
    validate_new_code, CodeError, CodePrompt, ConfirmFocusGuard, MenuChoice, PairMode, UiConfirm,
};
pub(crate) use root::{now_unix, today_string, unread_divider_for, App, UnreadDivider};
pub(crate) use search::{
    ChatSearch, CropAspect, EditorSnapshot, EditorTool, OverlayElement, PhotoEditor,
};
pub(crate) use surfaces::QA_SURFACES;

#[cfg(test)]
mod tests;
