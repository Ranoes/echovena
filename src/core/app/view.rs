use super::*;
/// Presentation state of the terminal frontend, grouped on [`App::view`].
///
/// Everything in here is a cursor, a scroll offset, an edit buffer, a focus
/// marker, a popup flag or the terminal geometry: state that tells a frontend
/// *where the user is looking*, not what the player or the library holds. It
/// lives on `App` today so the existing handlers and draw functions keep one
/// argument, but nothing outside the TUI should depend on it. Producers that
/// replace a list (the network layer, a source dispatcher, a script effect)
/// still reset or clamp a few of these cursors directly; the
/// `view_writes_outside_tui` ratchet in `src/gates.rs` counts those writes and
/// exists to burn them down to zero. The table cursors (`track_table_index`, the
/// `search_*` fields, `recently_played_index`, `library_selected`) are reset
/// through `App` methods such as `set_track_table` and `set_search_results`,
/// so a producer never writes them.
///
/// Add a field here only when it is presentation state. A pending operation or
/// a value another frontend would also need belongs on `App` itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SyncAuthModalType {
  SpotifySpDc,
  YouTubeCookies,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StatsColumn {
  #[default]
  Tracks,
  Artists,
  Albums,
}

impl StatsColumn {
  pub fn next(self) -> Self {
    match self {
      Self::Tracks => Self::Artists,
      Self::Artists => Self::Albums,
      Self::Albums => Self::Tracks,
    }
  }

  pub fn prev(self) -> Self {
    match self {
      Self::Tracks => Self::Albums,
      Self::Artists => Self::Tracks,
      Self::Albums => Self::Artists,
    }
  }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LibraryViewMode {
  #[default]
  Combined,
  LocalAlbum,
  MornyeOnly,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LibraryFilterMode {
  #[default]
  All,
  Tracks,
  Albums,
  Artists,
  Playlists,
}

impl LibraryFilterMode {
  pub fn next(self) -> Self {
    match self {
      Self::All => Self::Tracks,
      Self::Tracks => Self::Albums,
      Self::Albums => Self::Artists,
      Self::Artists => Self::Playlists,
      Self::Playlists => Self::All,
    }
  }

  pub fn prev(self) -> Self {
    match self {
      Self::All => Self::Playlists,
      Self::Tracks => Self::All,
      Self::Albums => Self::Tracks,
      Self::Artists => Self::Albums,
      Self::Playlists => Self::Artists,
    }
  }

  pub fn label(self) -> &'static str {
    match self {
      Self::All => "All",
      Self::Tracks => "Tracks",
      Self::Albums => "Albums",
      Self::Artists => "Artists",
      Self::Playlists => "Playlists",
    }
  }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LibraryCrudModal {
  CreatePlaylist {
    input: String,
  },
  Rename {
    target_uri: String,
    kind: &'static str,
    old_name: String,
    input: String,
  },
  EditTrack {
    source_track_id: String,
    file_path: String,
    title: String,
    artist: String,
    album: String,
    field: usize,
  },
  ConfirmDelete {
    target_uri: String,
    label: String,
    detail: String,
  },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ActivityLogFilter {
  #[default]
  All,
  Downloads,
  Playback,
  Errors,
}

impl ActivityLogFilter {
  pub fn next(self) -> Self {
    match self {
      Self::All => Self::Downloads,
      Self::Downloads => Self::Playback,
      Self::Playback => Self::Errors,
      Self::Errors => Self::All,
    }
  }
}

#[derive(Default)]
pub struct ViewState {
  /// Terminal geometry as of the last frame. The small/large search limits
  /// derive from it.
  pub size: Viewport,
  /// What the terminal can report about key presses, probed at startup and
  /// consulted when the rebind flow validates a capture.
  pub terminal_input_caps: TerminalInputCapabilities,

  // Inputs:
  // input is the string for input;
  // input_idx is the index of the cursor in terms of character;
  // input_cursor_position is the sum of the width of characters preceding the cursor.
  // Reason for this complication is due to non-ASCII characters, they may
  // take more than 1 bytes to store and more than 1 character width to display.
  pub input: Vec<char>,
  pub input_idx: usize,
  pub input_cursor_position: u16,
  pub input_context: InputContext,
  /// Horizontal scroll offset for the input box, computed during rendering.
  pub input_scroll_offset: Cell<u16>,

  // Sidebar, library and table cursors
  pub home_scroll: u16,
  pub selected_playlist_index: Option<usize>,
  pub active_playlist_index: Option<usize>,
  pub saved_album_tracks_index: usize,
  pub album_list_index: usize,
  pub artists_list_index: usize,
  pub shows_list_index: usize,
  pub episode_list_index: usize,
  pub queue_selected_index: usize,
  /// Cursor in the Local Files folder list.
  pub local_playlists_index: usize,
  /// Active tab inside the unified Library view (Combined / Local Albums / Mornye Only).
  pub library_view_mode: LibraryViewMode,
  /// Active content filter inside Library (All / Tracks / Albums / Artists / Playlists).
  pub library_filter_mode: LibraryFilterMode,
  /// Active CRUD modal inside Library (`a`, `r`, `x`/`d`).
  pub library_crud_modal: Option<LibraryCrudModal>,
  /// Inline text filter inside Library (`/`).
  pub library_filter_query: String,
  pub library_filter_editing: bool,
  /// Save-to-Library pop-out menu (`s`) visibility and selection cursor.
  pub save_menu_visible: bool,
  pub save_menu_index: usize,
  /// Activity Log screen filter and scroll offset.
  pub activity_log_filter: ActivityLogFilter,
  pub activity_log_scroll: usize,
  /// Last background playlist sync summary shown in Playlist Sync.
  pub last_playlist_sync_summary: Option<String>,
  /// Hold the last sidebar block the user was on.
  /// Defaults to [`SidebarBlock::Library`]
  pub last_sidebar_block: SidebarBlock,
  /// Block and focus state saved when the playbar takes focus.
  pub last_playbar_origin: Option<PlaybarOrigin>,

  // Table cursors. A producer that replaces a list resets or clamps these
  // through an `App` method (`set_track_table`, `set_search_results`, ...),
  // never directly.
  /// The row under the cursor in the shared track table.
  pub track_table_index: usize,
  /// First row the track table shows. Persisted across frames so the cursor
  /// can move inside the visible window without dragging the view; updated
  /// during draw, hence `Cell`.
  pub track_table_scroll_offset: Cell<usize>,
  /// The sidebar row the cursor is on, by identity.
  pub library_selected: LibraryTarget,
  /// The row under the cursor in the Recently Played table.
  pub recently_played_index: usize,
  // The search screen: one cursor per result block, plus its focus.
  pub search_selected_album_index: Option<usize>,
  pub search_selected_artists_index: Option<usize>,
  pub search_selected_playlists_index: Option<usize>,
  pub search_selected_tracks_index: Option<usize>,
  pub search_selected_shows_index: Option<usize>,
  pub search_hovered_block: SearchResultBlock,
  pub search_selected_block: SearchResultBlock,

  // The `d` device/source picker
  pub selected_device_index: Option<usize>,
  /// Cursor within the Source panel of the `d` picker (index into [`Source::picker_sources`]).
  pub source_list_index: usize,
  /// Cursor within the Download Source panel of the `d` picker.
  pub download_source_index: usize,
  /// Which panel of the `d` picker currently has focus.
  pub source_device_focus: SourceFocus,

  // Help menu
  pub help_docs_size: u32,
  pub help_menu_page: u32,
  pub help_menu_max_lines: u32,
  pub help_menu_offset: u32,
  /// Text filter applied to the rows in the Help menu.
  pub help_filter: String,
  /// Whether typed keys are currently editing [`Self::help_filter`].
  pub help_filter_editing: bool,
  /// Active Help menu category tab, cycled with `Tab`.
  pub help_category: HelpCategory,
  /// Formatted Help rows for the current width/keys/filter; `None` until the
  /// Help menu is first prepared for rendering.
  pub help_menu_model: Option<HelpMenuModel>,

  // Modal dialogs
  /// Which modal dialog is open, if any.
  pub dialog: Option<String>,
  /// The yes/no cursor of the open dialog.
  pub confirm: bool,

  /// Scroll/browse state for the lyrics view.
  pub lyrics_view: LyricsViewState,
  /// Set when `V` leaves the Spotify pitch view; cleared when the analysis screen opens.
  pub pitch_dismissed: bool,

  // Settings screen state
  pub settings_category: SettingsCategory,
  pub settings_selected_index: usize,
  pub settings_edit_mode: bool,
  pub settings_edit_buffer: String,
  /// Fuzzy filter over the current category's rows. Survives a tab switch, so
  /// one query can be walked across categories.
  pub settings_filter: String,
  /// Whether typed keys are currently editing [`Self::settings_filter`].
  pub settings_filter_editing: bool,
  pub settings_unsaved_prompt_visible: bool,
  /// Yes/no cursor of the unsaved-changes prompt. Set to `true` whenever the
  /// prompt opens; only read while the prompt is visible.
  pub settings_unsaved_prompt_save_selected: bool,
  /// Pending Storage & Cache delete/clear confirmation: `(action_id, name, description)`.
  pub settings_storage_confirm_action: Option<(String, String, String)>,
  /// Yes/no cursor of the Storage & Cache confirmation popup.
  pub settings_storage_confirm_yes_selected: bool,

  // Discover and Stats screens
  /// Selected index in the Discover view
  pub discover_selected_index: usize,
  /// Active column in the Stats screen (Tracks, Artists, Albums)
  pub stats_column: StatsColumn,
  /// Selected index in the Stats screen's Top Tracks list
  pub stats_selected_track: usize,
  /// Selected index in the Stats screen's Top Artists list
  pub stats_selected_artist: usize,
  /// Selected index in the Stats screen's Top Albums list
  pub stats_selected_album: usize,

  // Playlist sync screen and its picker
  /// Cursor in the link list.
  pub playlist_sync_selected_link: usize,
  /// Cursor in the mirror picker dialog.
  pub playlist_sync_picker_index: usize,
  /// Active tab in the sidebar Playlist panel (0: EchoVena, 1: Spotify, 2: YouTube)
  pub playlist_panel_tab: usize,

  // Sort menu state
  /// Whether the sort menu popup is visible
  pub sort_menu_visible: bool,
  /// Whether the Relay Health modal is visible
  pub relay_status_visible: bool,
  /// Whether the URL Import modal is visible (U key)
  pub url_import_visible: bool,
  /// Input buffer for the URL Import modal
  pub url_import_input: Vec<char>,
  /// Cursor position in the URL Import input
  pub url_import_cursor: usize,
  /// Status message displayed in the URL Import modal
  pub url_import_status: Option<String>,
  /// Whether an import operation is running in the background
  pub url_import_in_progress: bool,
  /// Modal dialog for configuring playlist sync credentials (Spotify sp_dc or YouTube cookies)
  pub sync_auth_modal: Option<SyncAuthModalType>,
  /// Input buffer for sync auth modal
  pub sync_auth_input: Vec<char>,
  /// Whether the Full-Screen Karaoke Stage View (K key) is visible
  pub karaoke_stage_visible: bool,
  /// Whether Romanization/translation line display is enabled (T key)
  pub karaoke_show_romanization: bool,
  /// Active KaraokeTimeline for live rendering
  pub active_karaoke_timeline: Option<crate::lyrics::KaraokeTimeline>,
  /// Currently selected sort option in the menu
  pub sort_menu_selected: usize,
  /// Current sort context (what we're sorting)
  pub sort_context: Option<SortContext>,

  // Animation
  /// Animation frame counter for the "Liked" heart flash effect (0-10)
  pub liked_song_animation_frame: Option<u8>,
  /// Global animation tick counter, incremented every tick.
  pub animation_tick: u64,

  // Listening party inputs
  /// Input buffer for the party join code
  pub party_input: Vec<char>,
  /// Cursor position in party code input
  pub party_input_idx: usize,
  /// Input buffer for the required party guest name
  pub party_join_name: Vec<char>,

  // Add-to-playlist picker dialog
  /// Selected playlist index in the add-to-playlist picker dialog
  pub playlist_picker_selected_index: usize,
  /// Folder ID the add-to-playlist picker dialog is viewing (0 = root)
  pub playlist_picker_folder_id: usize,

  // Friends screen state
  /// Cursor position in the friends list
  pub friend_selected_index: usize,
  /// Active filter (All / Online)
  pub friend_filter: FriendFilter,
  /// Inline search / filter input on the Friends screen
  pub friend_search_input: Vec<char>,
  /// Whether the "Add Friend" overlay dialog is open
  pub friend_add_dialog_visible: bool,
  /// Which tab is active inside the add-friend dialog
  pub friend_add_mode: FriendAddMode,
  /// Input buffer for the "add by friend code" text field
  pub friend_add_input: Vec<char>,
  /// Input buffer for the "search by username" text field in the add dialog
  pub friend_user_search_input: Vec<char>,
  /// Selected row in the user-search results list
  pub friend_user_search_selected: usize,

  // Create Playlist form state
  pub create_playlist_name: Vec<char>,
  pub create_playlist_name_idx: usize,
  pub create_playlist_name_cursor: u16,
  pub create_playlist_stage: CreatePlaylistStage,
  pub create_playlist_search_input: Vec<char>,
  pub create_playlist_search_idx: usize,
  pub create_playlist_search_cursor: u16,
  pub create_playlist_selected_result: usize,
  pub create_playlist_focus: CreatePlaylistFocus,

  // Plugin surfaces
  /// Vertical scroll for the focused plugin screen.
  pub plugin_screen_scroll: u16,
  /// Scroll offset for the plugin popup.
  pub plugin_popup_scroll: u16,

  pub search_tracks_scroll_offset: Cell<usize>,
  pub search_artists_scroll_offset: Cell<usize>,
  pub search_albums_scroll_offset: Cell<usize>,
  pub search_playlists_scroll_offset: Cell<usize>,
  pub search_shows_scroll_offset: Cell<usize>,
  pub live_search_scroll_offset: Cell<usize>,
  pub library_scroll_offset: Cell<usize>,
  pub playlist_scroll_offset: Cell<usize>,
  pub local_files_scroll_offset: Cell<usize>,
  pub artist_top_tracks_scroll_offset: Cell<usize>,
  pub artist_albums_scroll_offset: Cell<usize>,
  pub artist_related_artists_scroll_offset: Cell<usize>,
  pub playlist_sync_scroll_offset: Cell<usize>,

  // Manual Remap Modal state
  pub remap_modal_visible: bool,
  pub remap_input: Vec<char>,
  pub remap_track_id: Option<String>,
  pub remap_track_name: Option<String>,

  // Tree-like Playlist Dropdown state
  pub expanded_playlists: std::collections::HashSet<String>,

  // Search Results Drilldown (Album & Artist detail view in same panel)
  pub search_drilldown: SearchDrilldown,

  // Karaoke stage alignment and display mode
  pub karaoke_display_mode: LyricsDisplayMode,
  pub karaoke_alignment: KaraokeAlignment,
  pub karaoke_provider_index: usize,
  pub lyrics_line_spacing: usize,
  /// Song List grouping scope, cycled with `Tab` (Title / Artist / Album).
  pub song_list_scope: SongListScope,
  /// Expanded group keys in Artist / Album scope.
  pub song_list_expanded: std::collections::HashSet<String>,
  /// Cursor over the grouped rows (Artist / Album scope only).
  pub song_list_cursor: usize,
  /// Pending confirmation popup when deleting an entire Artist or Album in Song List.
  pub song_list_delete_confirm: Option<PendingSongListGroupDelete>,
  /// Yes/no cursor of the Song List group delete confirmation popup.
  pub song_list_delete_confirm_yes_selected: bool,
  /// Pop-out update reminder shown when a newer release is available on startup.
  pub update_prompt: Option<UpdatePromptState>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdatePromptState {
  pub current_version: String,
  pub latest_version: String,
  pub release_notes: Vec<String>,
  pub upgrade_command: String,
  pub install_source: String,
  pub release_url: String,
  pub scroll: u16,
  pub copied: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingSongListGroupDelete {
  pub scope: SongListScope,
  pub group_key: String,
  pub track_count: usize,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum SongListScope {
  #[default]
  Title,
  Artist,
  Album,
}

impl SongListScope {
  pub fn cycle(self) -> Self {
    match self {
      Self::Title => Self::Artist,
      Self::Artist => Self::Album,
      Self::Album => Self::Title,
    }
  }
  pub fn label(self) -> &'static str {
    match self {
      Self::Title => "Title",
      Self::Artist => "Artist",
      Self::Album => "Album",
    }
  }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SongListRow {
  Group { key: String, count: usize, expanded: bool },
  /// Index into `track_table.tracks`.
  Track(usize),
}

/// Returns the Artist or Album group label for a track in Song List.
pub fn song_list_group_key(
  track: &crate::core::plugin_api::TrackInfo,
  scope: SongListScope,
) -> String {
  let raw = match scope {
    SongListScope::Artist => track.artists.first().cloned().unwrap_or_default(),
    _ => track.album.clone(),
  };
  if raw.trim().is_empty() {
    "Unknown".to_string()
  } else {
    raw
  }
}

/// Flattens tracks into a tree of groups (sorted case-insensitively) with the
/// tracks of expanded groups listed beneath their header.
pub fn song_list_rows(
  tracks: &[crate::core::plugin_api::TrackInfo],
  scope: SongListScope,
  expanded: &std::collections::HashSet<String>,
) -> Vec<SongListRow> {
  if scope == SongListScope::Title {
    return (0..tracks.len()).map(SongListRow::Track).collect();
  }
  let mut groups: std::collections::BTreeMap<String, (String, Vec<usize>)> = Default::default();
  for (i, t) in tracks.iter().enumerate() {
    let key = song_list_group_key(t, scope);
    groups.entry(key.to_lowercase()).or_insert_with(|| (key.clone(), Vec::new())).1.push(i);
  }
  let mut rows = Vec::new();
  for (_, (key, idxs)) in groups {
    let is_open = expanded.contains(&key);
    rows.push(SongListRow::Group { key, count: idxs.len(), expanded: is_open });
    if is_open {
      rows.extend(idxs.into_iter().map(SongListRow::Track));
    }
  }
  rows
}

pub const LYRIC_PROVIDERS: [&str; 6] = [
  "Auto",
  "Embedded TTML",
  "Lastwave TTML",
  "AMLL TTML",
  "Synced",
  "Static",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LyricsDisplayMode {
  #[default]
  Original,
  Romanized,
  Both,
}

impl LyricsDisplayMode {
  pub fn cycle(self) -> Self {
    match self {
      Self::Original => Self::Romanized,
      Self::Romanized => Self::Both,
      Self::Both => Self::Original,
    }
  }

  pub fn label(&self) -> &'static str {
    match self {
      Self::Original => "Orig",
      Self::Romanized => "Rom",
      Self::Both => "Both",
    }
  }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum KaraokeAlignment {
  Left,
  #[default]
  Center,
  Right,
}

impl KaraokeAlignment {
  pub fn cycle(self) -> Self {
    match self {
      Self::Left => Self::Center,
      Self::Center => Self::Right,
      Self::Right => Self::Left,
    }
  }

  pub fn label(&self) -> &'static str {
    match self {
      Self::Left => "L",
      Self::Center => "C",
      Self::Right => "R",
    }
  }

  pub fn to_ratatui(self) -> ratatui::layout::Alignment {
    match self {
      Self::Left => ratatui::layout::Alignment::Left,
      Self::Center => ratatui::layout::Alignment::Center,
      Self::Right => ratatui::layout::Alignment::Right,
    }
  }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum SearchDrilldown {
  #[default]
  None,
  AlbumDetail {
    album_id: String,
    title: String,
    artist: String,
    year: Option<String>,
    cover_art_url: Option<String>,
    tracks: Vec<crate::core::plugin_api::TrackInfo>,
    selected_index: usize,
    from_artist: Option<Box<SearchDrilldown>>,
  },
  ArtistDetail {
    artist_id: String,
    name: String,
    albums: Vec<AlbumDetailHeader>,
    top_songs: Vec<crate::core::plugin_api::TrackInfo>,
    focus_section: ArtistDetailSection,
    selected_index: usize,
  },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ArtistDetailSection {
  #[default]
  TopSongs,
  Albums,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AlbumDetailHeader {
  pub id: String,
  pub title: String,
  pub year: Option<String>,
  pub track_count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaybarOrigin {
  pub route: RouteId,
  pub block: ActiveBlock,
  pub was_focused: bool,
}
