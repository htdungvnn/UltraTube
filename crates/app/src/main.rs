use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use slint::{ComponentHandle, Model, ModelRc, VecModel};
use ultratube_auth::youtube as account_api;
use ultratube_auth::{AuthError, AuthResult, TokenManager};
use ultratube_core::config::{Config, PerformanceMode};
use ultratube_core::models::{Category, Video, format_duration, validate_video_id};
use ultratube_core::privacy::PrivacyFilter;
use ultratube_core::recommend::{self, PreferenceProfile, RankConfig};
use ultratube_discovery::client::Client;
use ultratube_discovery::{ExploreParams, SearchParams, explore, search};
use ultratube_playback::engine::PlayerCommand;
use ultratube_resolver::{
    MediaSource, ResolveError, ResolvedSource, SourceResolver, YtDlpResolver,
};
use ultratube_storage::Database;
use ultratube_storage::cache::{BoundedDiskCache, cache_key};
use ultratube_storage::history::HistoryEntry;

#[cfg(feature = "native-playback")]
use ultratube_playback::engine::{PlaybackState, PlayerEvent, stats_label};
#[cfg(feature = "native-playback")]
use ultratube_playback::mpv::MpvEngine;

slint::include_modules!();

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum ListKind {
    Home,
    Search,
    History,
    Favorites,
    ChannelVideos,
    PlaylistVideos,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PlaybackMode {
    Video,
    Music,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum RepeatMode {
    #[default]
    Off,
    One,
    All,
}

/// The queue is the visible list at open time, bounded to keep memory flat
/// (spec: minimal in-memory queue).
const QUEUE_CAP: usize = 200;

/// mpv reports `time-pos` on every decoded frame (24-60+/s). Repainting the
/// progress bar/text at frame rate forces the Slint surface to redraw that
/// often for no visible benefit, so position events reach the UI at most
/// this often (GOALS.md UI: avoid excessive redraws).
#[cfg(feature = "native-playback")]
const POSITION_UI_INTERVAL: std::time::Duration = std::time::Duration::from_millis(200);

/// Where an async-loaded thumbnail lands: a video list or one of the
/// account lists (subscriptions / playlists).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ThumbTarget {
    Videos(ListKind),
    Channels,
    Playlists,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
    static HOME_MODEL: RefCell<Option<Rc<VecModel<VideoItem>>>> = const { RefCell::new(None) };
    static SEARCH_MODEL: RefCell<Option<Rc<VecModel<VideoItem>>>> = const { RefCell::new(None) };
    static HISTORY_MODEL: RefCell<Option<Rc<VecModel<VideoItem>>>> = const { RefCell::new(None) };
    static FAVORITES_MODEL: RefCell<Option<Rc<VecModel<VideoItem>>>> = const { RefCell::new(None) };
    static HOME_ROWS: RefCell<Option<Rc<VecModel<VideoRow>>>> = const { RefCell::new(None) };
    static SEARCH_ROWS: RefCell<Option<Rc<VecModel<VideoRow>>>> = const { RefCell::new(None) };
    static SUBSCRIPTIONS_MODEL: RefCell<Option<Rc<VecModel<ChannelItem>>>> = const { RefCell::new(None) };
    static PLAYLISTS_MODEL: RefCell<Option<Rc<VecModel<PlaylistItem>>>> = const { RefCell::new(None) };
    static CHANNEL_VIDEOS_MODEL: RefCell<Option<Rc<VecModel<VideoItem>>>> = const { RefCell::new(None) };
    static PLAYLIST_VIDEOS_MODEL: RefCell<Option<Rc<VecModel<VideoItem>>>> = const { RefCell::new(None) };
}

fn model_slot(
    kind: ListKind,
) -> &'static std::thread::LocalKey<RefCell<Option<Rc<VecModel<VideoItem>>>>> {
    match kind {
        ListKind::Home => &HOME_MODEL,
        ListKind::Search => &SEARCH_MODEL,
        ListKind::History => &HISTORY_MODEL,
        ListKind::Favorites => &FAVORITES_MODEL,
        ListKind::ChannelVideos => &CHANNEL_VIDEOS_MODEL,
        ListKind::PlaylistVideos => &PLAYLIST_VIDEOS_MODEL,
    }
}

type RowsSlot = &'static std::thread::LocalKey<RefCell<Option<Rc<VecModel<VideoRow>>>>>;

fn rows_slot(kind: ListKind) -> Option<RowsSlot> {
    match kind {
        ListKind::Home => Some(&HOME_ROWS),
        ListKind::Search => Some(&SEARCH_ROWS),
        _ => None,
    }
}

fn with_app(f: impl FnOnce(&App)) {
    APP.with(|app| {
        if let Some(app) = app.borrow().as_ref() {
            f(app);
        }
    });
}

struct PlayerCore {
    resolve_cancel: Option<tokio::sync::oneshot::Sender<()>>,
    /// Current resolved stream, kept in memory only so Music Mode can restart
    /// the track on repeat-one without a second resolver round-trip.
    last_source: Option<ResolvedSource>,
    #[cfg(feature = "native-playback")]
    engine: Option<MpvEngine>,
}

impl PlayerCore {
    fn new() -> Self {
        Self {
            resolve_cancel: None,
            last_source: None,
            #[cfg(feature = "native-playback")]
            engine: None,
        }
    }
}

struct App {
    config: Config,
    rt: Rc<tokio::runtime::Runtime>,
    client: Client,
    ytdlp: Arc<YtDlpResolver>,
    db: Database,
    cache: Arc<BoundedDiskCache>,
    ui: slint::Weak<AppWindow>,
    region: RefCell<String>,
    current_category: RefCell<Option<String>>,
    categories: RefCell<Vec<Category>>,
    next_tokens: RefCell<HashMap<ListKind, Option<String>>>,
    search_text: RefCell<String>,
    search_cancel: RefCell<Option<tokio::sync::oneshot::Sender<()>>>,
    debounce_timer: slint::Timer,
    player: RefCell<PlayerCore>,
    current_video: RefCell<Option<Video>>,
    home_source: RefCell<Vec<Video>>,
    playback_mode: RefCell<PlaybackMode>,
    queue: RefCell<Vec<Video>>,
    queue_pos: RefCell<Option<usize>>,
    repeat: RefCell<RepeatMode>,
    /// Bumped on every playback_start/playback_stop. A resolve-completion
    /// callback carries the generation it was spawned with and is ignored
    /// when it is no longer current, so a stopped or superseded video never
    /// touches the engine (the oneshot cancel only covers the awaiting side).
    playback_generation: std::cell::Cell<u64>,
    performance_mode: RefCell<PerformanceMode>,
    personalization_enabled: std::cell::Cell<bool>,
    diagnostics_enabled: std::cell::Cell<bool>,
    diagnostics_timer: slint::Timer,
    hide_timer: slint::Timer,
    auth: TokenManager,
    auth_busy: std::cell::Cell<bool>,
    sign_in_cancel: RefCell<Option<Arc<std::sync::atomic::AtomicBool>>>,
    current_channel_id: RefCell<Option<String>>,
    current_playlist_id: RefCell<Option<String>>,
    subs_token: RefCell<Option<String>>,
    playlists_token: RefCell<Option<String>>,
    channel_token: RefCell<Option<String>>,
    playlist_token: RefCell<Option<String>>,
    /// Last time the player progress UI was repainted (see [`POSITION_UI_INTERVAL`]).
    #[cfg(feature = "native-playback")]
    last_position_paint: std::cell::Cell<std::time::Instant>,
}

fn to_ui_item(v: &Video) -> VideoItem {
    VideoItem {
        video_id: v.id.clone().into(),
        title: v.title.clone().into(),
        channel: v.channel_title.clone().into(),
        duration: v
            .duration_secs
            .map(format_duration)
            .unwrap_or_default()
            .into(),
        duration_secs: v
            .duration_secs
            .map(|d| d.min(i32::MAX as u64) as i32)
            .unwrap_or(0),
        published: published_label(v.published_at.as_deref()).into(),
        thumbnail_url: v.thumbnail_url.clone().unwrap_or_default().into(),
        thumbnail: slint::Image::default(),
    }
}

fn published_label(published_at: Option<&str>) -> String {
    published_at
        .and_then(|ts| ts.split('T').next())
        .unwrap_or("")
        .to_string()
}

fn video_from_item(item: &VideoItem) -> Video {
    Video {
        id: item.video_id.to_string(),
        title: item.title.to_string(),
        channel_title: item.channel.to_string(),
        duration_secs: if item.duration_secs > 0 {
            Some(item.duration_secs as u64)
        } else {
            None
        },
        thumbnail_url: if item.thumbnail_url.is_empty() {
            None
        } else {
            Some(item.thumbnail_url.to_string())
        },
        ..Default::default()
    }
}

fn set_model(kind: ListKind, items: Vec<VideoItem>) -> Rc<VecModel<VideoItem>> {
    let model = Rc::new(VecModel::from(items));
    model_slot(kind).with(|slot| *slot.borrow_mut() = Some(model.clone()));
    model
}

fn existing_model(kind: ListKind) -> Option<Rc<VecModel<VideoItem>>> {
    model_slot(kind).with(|slot| slot.borrow().as_ref().cloned())
}

/// Rebuild the responsive grid row chunks (spec section 6) from the flat
/// models. Called after any model change and whenever the column count
/// changes with the window size.
fn sync_grid_rows(app: &App) {
    let Some(ui) = app.ui.upgrade() else { return };
    let cols = (ui.get_grid_columns() as usize).max(1);
    for (kind, home) in [(ListKind::Home, true), (ListKind::Search, false)] {
        let Some(slot) = rows_slot(kind) else {
            continue;
        };
        let rows: Vec<VideoRow> = model_slot(kind).with(|flat| {
            let flat_ref = flat.borrow();
            let Some(model) = flat_ref.as_ref() else {
                return Vec::new();
            };
            let count = model.row_count();
            (0..count)
                .step_by(cols)
                .map(|start| VideoRow {
                    items: ModelRc::from(Rc::new(VecModel::from(
                        (start..(start + cols).min(count))
                            .filter_map(|i| model.row_data(i))
                            .collect::<Vec<_>>(),
                    ))),
                })
                .collect()
        });
        let model = Rc::new(VecModel::from(rows));
        slot.with(|s| *s.borrow_mut() = Some(model.clone()));
        if home {
            ui.set_explore_rows(ModelRc::from(model));
        } else {
            ui.set_search_rows(ModelRc::from(model));
        }
    }
}

/// Apply a downloaded thumbnail either to a flat list row (history,
/// favorites) or by rebuilding the affected grid row (home, search). The
/// `expected_id` guard drops results that land after the list was replaced
/// or re-ordered: without it a stale download would paint the previous
/// video's thumbnail onto whatever row now holds that index.
fn install_thumbnail(target: ThumbTarget, flat_idx: usize, expected_id: &str, image: slint::Image) {
    if !matches!(target, ThumbTarget::Videos(_)) {
        match target {
            ThumbTarget::Channels => SUBSCRIPTIONS_MODEL.with(|slot| {
                if let Some(model) = slot.borrow().as_ref()
                    && let Some(mut item) = model.row_data(flat_idx)
                    && item.channel_id.as_str() == expected_id
                {
                    item.thumbnail = image;
                    model.set_row_data(flat_idx, item);
                }
            }),
            ThumbTarget::Playlists => PLAYLISTS_MODEL.with(|slot| {
                if let Some(model) = slot.borrow().as_ref()
                    && let Some(mut item) = model.row_data(flat_idx)
                    && item.playlist_id.as_str() == expected_id
                {
                    item.thumbnail = image;
                    model.set_row_data(flat_idx, item);
                }
            }),
            ThumbTarget::Videos(_) => unreachable!("handled below"),
        }
        return;
    }
    let ThumbTarget::Videos(kind) = target else {
        return;
    };
    if let Some(slot) = rows_slot(kind) {
        slot.with(|rows| {
            let rows_ref = rows.borrow();
            let Some(rows) = rows_ref.as_ref() else {
                return;
            };
            model_slot(kind).with(|flat| {
                let flat_ref = flat.borrow();
                let Some(flat) = flat_ref.as_ref() else {
                    return;
                };
                let cols = APP.with(|app| {
                    app.borrow()
                        .as_ref()
                        .and_then(|app| app.ui.upgrade())
                        .map_or(3, |ui| (ui.get_grid_columns() as usize).max(1))
                });
                let row_idx = flat_idx / cols;
                if row_idx >= rows.row_count() {
                    return;
                }
                let start = row_idx * cols;
                let end = (start + cols).min(flat.row_count());
                let mut items: Vec<VideoItem> =
                    (start..end).filter_map(|i| flat.row_data(i)).collect();
                let offset = flat_idx - start;
                if offset < items.len() && items[offset].video_id.as_str() == expected_id {
                    items[offset].thumbnail = image;
                    // Keep the flat model authoritative for thumbnails: the
                    // next row rebuild (or a second image landing in this row)
                    // re-reads it, so a missing write-back would erase this
                    // image and force personalized refreshes to re-decode.
                    flat.set_row_data(flat_idx, items[offset].clone());
                } else {
                    return;
                }
                rows.set_row_data(
                    row_idx,
                    VideoRow {
                        items: ModelRc::from(Rc::new(VecModel::from(items))),
                    },
                );
            });
        });
        return;
    }
    model_slot(kind).with(|slot| {
        if let Some(model) = slot.borrow().as_ref()
            && let Some(mut item) = model.row_data(flat_idx)
            && item.video_id.as_str() == expected_id
        {
            item.thumbnail = image;
            model.set_row_data(flat_idx, item);
        }
    });
}

fn set_status(ui: &AppWindow, text: &str) {
    ui.set_status_text(text.into());
}

/// (flat index, owner id, thumbnail url) per video: the id travels with the
/// download so a result that lands after the list was replaced can be
/// recognized as stale and dropped instead of painting the wrong row.
fn thumbnail_urls(videos: &[Video]) -> Vec<(usize, String, String)> {
    videos
        .iter()
        .enumerate()
        .filter_map(|(idx, v)| v.thumbnail_url.clone().map(|url| (idx, v.id.clone(), url)))
        .collect()
}

fn queue_thumbnails(app: &App, target: ThumbTarget, urls: Vec<(usize, String, String)>) {
    if urls.is_empty() {
        return;
    }
    let mode = *app.performance_mode.borrow();
    // Ultra Eco skips new thumbnail downloads while the player page is
    // visible (thumbnails are only queued from Home refreshes, so this
    // guards programmatic refreshes during playback).
    if mode == PerformanceMode::UltraEco
        && app
            .ui
            .upgrade()
            .map(|ui| ui.get_current_page() == Page::Player)
            .unwrap_or(false)
    {
        return;
    }
    let sem = Arc::new(tokio::sync::Semaphore::new(mode.thumbnail_concurrency()));
    for (idx, id, url) in urls {
        let sem = sem.clone();
        let client = app.client.clone();
        let cache = app.cache.clone();
        let rt = app.rt.clone();
        rt.spawn(async move {
            let _permit = sem.acquire().await;
            let key = cache_key(&url);
            let path = match cache.get(&key) {
                Some(path) => Some(path),
                None => match client.download_bytes(&url).await {
                    Ok(bytes) => match cache.put(&key, &bytes) {
                        Ok(stored) => stored,
                        Err(e) => {
                            tracing::debug!(error = %e, "thumbnail cache write failed");
                            None
                        }
                    },
                    Err(e) => {
                        tracing::debug!(error = %e, "thumbnail download failed");
                        None
                    }
                },
            };
            let _ = slint::invoke_from_event_loop(move || {
                let Some(path) = path else { return };
                match slint::Image::load_from_path(&path) {
                    Ok(image) => install_thumbnail(target, idx, &id, image),
                    Err(e) => tracing::debug!(error = %e, "thumbnail decode failed"),
                }
            });
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .without_time()
        .with_target(false)
        .init();

    let config = Config::load();
    config.ensure_dirs()?;
    let rt = Rc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?,
    );
    let db = Database::open(&config.data_dir.join("ultratube.db"))?;
    let diagnostics_on_startup = db
        .settings_get("diagnostics_enabled")
        .ok()
        .flatten()
        .map(|v| v == "on")
        .unwrap_or(false);
    let personalization_on_startup = db
        .settings_get("personalization")
        .ok()
        .flatten()
        .map(|v| v != "off")
        .unwrap_or(true);
    // Persisted performance mode selects the static budgets (ADR-007).
    let performance_mode = db
        .settings_get("performance_mode")
        .ok()
        .flatten()
        .and_then(|value| PerformanceMode::from_str_label(&value))
        .unwrap_or_default();
    let cache = Arc::new(BoundedDiskCache::open(
        config.cache_dir.join("thumbnails"),
        performance_mode.thumbnail_cache_bytes(),
    )?);
    let stored_key = db.settings_get("api_key")?;
    let region = config.region_code.clone();
    let api_key = config.api_key.clone().or(stored_key);
    let privacy = PrivacyFilter::new();
    // Stored preference wins over the env default so the Settings toggle sticks.
    match db.settings_get("privacy_filter").ok().flatten() {
        Some(value) => privacy.set_enabled(value != "off"),
        None => privacy.set_enabled(config.privacy_filter),
    }
    let client = Client::new(api_key, config.http_timeout, config.quota_limit, privacy)?;
    let ytdlp = Arc::new(YtDlpResolver::new());
    // Lazy authentication (login spec PART 5.1): constructing the manager is
    // allocation only - no keyring access, no OAuth state, no network.
    let auth = TokenManager::new(Arc::new(ultratube_auth::KeyringStore::new()))
        .map_err(|e| format!("auth init: {e}"))?;
    if let Ok(id) = std::env::var("ULTRATUBE_GOOGLE_CLIENT_ID") {
        auth.set_client_id(&id);
    } else if let Some(id) = db
        .settings_get("google_client_id")?
        .filter(|v| !v.trim().is_empty())
    {
        auth.set_client_id(&id);
    }

    let ui = AppWindow::new()?;
    // Force the dark color scheme for the standard widgets (spec: dark mode
    // is mandatory). Slint 1.19 has no stable setter, so use the re-exported
    // core enum the generated globals use.
    use slint::private_unstable_api::re_exports::ColorScheme;
    ui.global::<Palette>().set_color_scheme(ColorScheme::Dark);
    ui.set_region_code(region.clone().into());
    ui.set_has_api_key(client.has_api_key());
    ui.set_player_volume(1.0);
    ui.set_settings_version(env!("CARGO_PKG_VERSION").into());

    let app = Rc::new(App {
        config: config.clone(),
        rt: rt.clone(),
        client,
        ytdlp,
        db,
        cache,
        ui: ui.as_weak(),
        region: RefCell::new(region.clone()),
        current_category: RefCell::new(None),
        categories: RefCell::new(Vec::new()),
        next_tokens: RefCell::new(HashMap::new()),
        search_text: RefCell::new(String::new()),
        search_cancel: RefCell::new(None),
        debounce_timer: slint::Timer::default(),
        player: RefCell::new(PlayerCore::new()),
        current_video: RefCell::new(None),
        home_source: RefCell::new(Vec::new()),
        playback_mode: RefCell::new(PlaybackMode::Video),
        queue: RefCell::new(Vec::new()),
        queue_pos: RefCell::new(None),
        repeat: RefCell::new(RepeatMode::Off),
        playback_generation: std::cell::Cell::new(0),
        performance_mode: RefCell::new(performance_mode),
        personalization_enabled: std::cell::Cell::new(personalization_on_startup),
        diagnostics_enabled: std::cell::Cell::new(diagnostics_on_startup),
        diagnostics_timer: slint::Timer::default(),
        hide_timer: slint::Timer::default(),
        auth,
        auth_busy: std::cell::Cell::new(false),
        sign_in_cancel: RefCell::new(None),
        current_channel_id: RefCell::new(None),
        current_playlist_id: RefCell::new(None),
        subs_token: RefCell::new(None),
        playlists_token: RefCell::new(None),
        channel_token: RefCell::new(None),
        playlist_token: RefCell::new(None),
        #[cfg(feature = "native-playback")]
        last_position_paint: std::cell::Cell::new(std::time::Instant::now()),
    });
    APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));

    wire_home(&app);
    wire_search(&app);
    wire_player(&app);
    wire_settings(&app);
    wire_account(&app);

    if app.client.has_api_key() {
        refresh_categories(&app);
        refresh_home(&app);
    } else {
        set_status(
            &ui,
            "Paste a YouTube Data API key below to enable Search and Explore.",
        );
    }

    // Session restore is local keyring I/O only (no network, no OAuth); it
    // runs in the background so guest startup stays immediate.
    restore_session(&app);

    ui.run()?;
    Ok(())
}

fn wire_home(app: &Rc<App>) {
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_refresh_home(move || refresh_home(&app));
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_columns_changed(move |_| {
                with_app(sync_grid_rows);
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_load_more_home(move || {
                let token = app
                    .next_tokens
                    .borrow()
                    .get(&ListKind::Home)
                    .cloned()
                    .flatten();
                if let Some(token) = token {
                    refresh_home_with_token(&app, Some(token), true);
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_category_changed(move |index| {
                let id = {
                    let cats = app.categories.borrow();
                    if index == 0 || (index as usize) > cats.len() {
                        None
                    } else {
                        Some(cats[index as usize - 1].id.clone())
                    }
                };
                *app.current_category.borrow_mut() = id;
                if app.client.has_api_key() {
                    refresh_home(&app);
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_open_video(move |item| open_video(&app, &item));
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_dismiss_video(move |item| {
                let db = app.db.clone();
                let video = video_from_item(&item);
                let id = video.id.clone();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let result = tokio::task::spawn_blocking(move || {
                        db.profile_set_video_feedback(&id, -1.0)
                    })
                    .await;
                    let _ = slint::invoke_from_event_loop(move || {
                        with_app(|app| {
                            if let Ok(Ok(())) = result {
                                remove_row(ListKind::Home, &video.id);
                                remove_row(ListKind::Search, &video.id);
                                sync_grid_rows(app);
                                if let Some(ui) = app.ui.upgrade() {
                                    set_status(&ui, "Removed from recommendations.");
                                }
                            }
                        });
                    });
                });
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_open_settings(move || open_settings(&app));
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_select_tab(move |tab| {
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_home_tab(tab);
                }
                match tab {
                    2 => load_history(&app),
                    3 => load_favorites(&app),
                    _ => {}
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_clear_history(move || {
                let db = app.db.clone();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let result = tokio::task::spawn_blocking(move || db.history_clear()).await;
                    let _ = slint::invoke_from_event_loop(move || {
                        with_app(|app| {
                            if let Ok(Ok(())) = result {
                                model_slot(ListKind::History).with(|slot| {
                                    *slot.borrow_mut() = None;
                                });
                                if let Some(ui) = app.ui.upgrade() {
                                    ui.set_history_videos(ModelRc::from(Rc::new(VecModel::<
                                        VideoItem,
                                    >::from(
                                        Vec::new()
                                    ))));
                                    set_status(&ui, "Watch history cleared.");
                                }
                            }
                        });
                    });
                });
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_clear_favorites(move || {
                let db = app.db.clone();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let result = tokio::task::spawn_blocking(move || db.favorites_clear()).await;
                    let _ = slint::invoke_from_event_loop(move || {
                        with_app(|app| {
                            if let Ok(Ok(())) = result
                                && let Some(ui) = app.ui.upgrade()
                            {
                                ui.set_favorite_videos(ModelRc::from(Rc::new(
                                    VecModel::<VideoItem>::from(Vec::new()),
                                )));
                                ui.set_player_favorite(false);
                                set_status(&ui, "Favorites cleared.");
                            }
                        });
                    });
                });
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_toggle_favorite(move || {
                let Some(video) = app.current_video.borrow().clone() else {
                    return;
                };
                let db = app.db.clone();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let result =
                        tokio::task::spawn_blocking(move || db.favorite_toggle(&video)).await;
                    let _ = slint::invoke_from_event_loop(move || {
                        with_app(|app| {
                            if let (Some(ui), Ok(Ok(favorite))) = (app.ui.upgrade(), result) {
                                ui.set_player_favorite(favorite);
                                set_status(
                                    &ui,
                                    if favorite {
                                        "Added to favorites."
                                    } else {
                                        "Removed from favorites."
                                    },
                                );
                            }
                        });
                    });
                });
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_save_api_key(move || {
                let Some(ui) = app.ui.upgrade() else {
                    return;
                };
                let key = ui.get_new_api_key().trim().to_string();
                if key.is_empty() {
                    return;
                }
                app.client.set_api_key(Some(key.clone()));
                let db = app.db.clone();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let _ =
                        tokio::task::spawn_blocking(move || db.settings_set("api_key", &key)).await;
                });
                ui.set_has_api_key(true);
                ui.set_new_api_key("".into());
                set_status(&ui, "API key saved. Loading Explore…");
                refresh_categories(&app);
                refresh_home(&app);
            });
    }
}

fn refresh_categories(app: &Rc<App>) {
    let client = app.client.clone();
    let region = app.region.borrow().clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let result = explore::categories(&client, &region).await;
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| {
                let Some(ui) = app.ui.upgrade() else { return };
                match result {
                    Ok(mut cats) => {
                        cats.sort_by(|a, b| a.title.cmp(&b.title));
                        let titles: Vec<String> = ["All".to_string()]
                            .into_iter()
                            .chain(cats.iter().map(|c| c.title.clone()))
                            .collect();
                        *app.categories.borrow_mut() = cats;
                        ui.set_category_titles(ModelRc::from(Rc::new(VecModel::from(
                            titles.into_iter().map(|t| t.into()).collect::<Vec<_>>(),
                        ))));
                    }
                    Err(e) => {
                        tracing::debug!(error = %e, "category load failed");
                    }
                }
            });
        });
    });
}

fn refresh_home(app: &Rc<App>) {
    refresh_home_with_token(app, None, false);
}

fn refresh_home_with_token(app: &Rc<App>, token: Option<String>, append: bool) {
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_explore_state(PageState {
        loading: true,
        error: "".into(),
    });
    if !append {
        ui.set_explore_has_more(false);
    }
    let client = app.client.clone();
    let region = app.region.borrow().clone();
    let category = app.current_category.borrow().clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let params = ExploreParams {
            region_code: region,
            category_id: category,
            page_token: token,
            max_results: 25,
        };
        let result = explore::popular_videos(&client, &params).await;
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| finish_home(app, result, append));
        });
    });
}

fn finish_home(
    app: &App,
    result: ultratube_core::Result<ultratube_core::models::Page<Video>>,
    append: bool,
) {
    let Some(ui) = app.ui.upgrade() else { return };
    match result {
        Ok(page) => {
            app.next_tokens
                .borrow_mut()
                .insert(ListKind::Home, page.next_page_token.clone());
            if append {
                app.home_source
                    .borrow_mut()
                    .extend(page.items.iter().cloned());
            } else {
                *app.home_source.borrow_mut() = page.items.clone();
            }
            let videos = app.home_source.borrow().clone();
            let thumb_urls = thumbnail_urls(&videos);
            let items: Vec<VideoItem> = videos.iter().map(to_ui_item).collect();
            let model = set_model(ListKind::Home, items);
            ui.set_explore_videos(ModelRc::from(model));
            ui.set_explore_has_more(page.next_page_token.is_some());
            ui.set_explore_state(PageState {
                loading: false,
                error: "".into(),
            });
            sync_grid_rows(app);
            queue_thumbnails(app, ThumbTarget::Videos(ListKind::Home), thumb_urls);
            apply_personalized_order(app);
        }
        Err(e) => {
            ui.set_explore_state(PageState {
                loading: false,
                error: "Something went wrong.".into(),
            });
            set_status(&ui, &format!("Explore failed: {e}"));
        }
    }
}

/// ADR-009: rerank the Explore list on demand with the local rule-based
/// engine. No signal (cold start) or disabled personalization keeps raw
/// trending order. Runs in `spawn_blocking`; the candidate pool is bounded.
fn apply_personalized_order(app: &App) {
    if !app.personalization_enabled.get() {
        return;
    }
    let videos = app.home_source.borrow().clone();
    if videos.is_empty() {
        return;
    }
    let db = app.db.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let ranked = tokio::task::spawn_blocking(move || {
            let profile: PreferenceProfile = db.profile_load()?;
            if !profile.has_signal() {
                return Ok(None); // cold start: keep trending order
            }
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            Ok::<_, ultratube_core::Error>(Some(recommend::rank(
                &videos,
                &profile,
                &RankConfig::default(),
                now,
            )))
        })
        .await;
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| {
                let Ok(Ok(Some(list))) = ranked else {
                    return;
                };
                let Some(ui) = app.ui.upgrade() else { return };
                // Reuse already-decoded thumbnails from the current model;
                // images never cross threads, only the lookup happens here.
                let existing: std::collections::HashMap<String, slint::Image> =
                    existing_model(ListKind::Home)
                        .map(|model| {
                            (0..model.row_count())
                                .filter_map(|i| model.row_data(i))
                                .map(|item| (item.video_id.to_string(), item.thumbnail))
                                .collect()
                        })
                        .unwrap_or_default();
                let items: Vec<VideoItem> = list
                    .iter()
                    .map(|video| {
                        let mut item = to_ui_item(video);
                        if let Some(image) = existing.get(&video.id) {
                            item.thumbnail = image.clone();
                        }
                        item
                    })
                    .collect();
                let thumb_urls: Vec<(usize, String, String)> = items
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| item.thumbnail.size().width == 0)
                    .filter_map(|(idx, item)| {
                        let url = item.thumbnail_url.to_string();
                        if url.is_empty() {
                            None
                        } else {
                            Some((idx, item.video_id.to_string(), url))
                        }
                    })
                    .collect();
                let model = set_model(ListKind::Home, items);
                ui.set_explore_videos(ModelRc::from(model));
                sync_grid_rows(app);
                queue_thumbnails(app, ThumbTarget::Videos(ListKind::Home), thumb_urls);
            });
        });
    });
}

fn wire_search(app: &Rc<App>) {
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_search_changed(move |text| {
                *app.search_text.borrow_mut() = text.to_string();
                let timer_app = Rc::clone(&app);
                let inner_app = Rc::clone(&app);
                timer_app.debounce_timer.start(
                    slint::TimerMode::SingleShot,
                    timer_app.config.search_debounce,
                    move || {
                        let query = inner_app.search_text.borrow().clone();
                        start_search(&inner_app, query);
                    },
                );
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_submit_search(move |text| {
                app.debounce_timer.stop();
                *app.search_text.borrow_mut() = text.to_string();
                start_search(&app, text.to_string());
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_load_more_search(move || {
                let token = app
                    .next_tokens
                    .borrow()
                    .get(&ListKind::Search)
                    .cloned()
                    .flatten();
                if let Some(token) = token {
                    let query = app.search_text.borrow().clone();
                    run_search(&app, query, Some(token), true);
                }
            });
    }
}

fn start_search(app: &Rc<App>, query: String) {
    if query.trim().is_empty() {
        model_slot(ListKind::Search).with(|slot| *slot.borrow_mut() = None);
        app.next_tokens.borrow_mut().insert(ListKind::Search, None);
        if let Some(ui) = app.ui.upgrade() {
            ui.set_search_videos(ModelRc::from(Rc::new(VecModel::<VideoItem>::from(
                Vec::new(),
            ))));
            ui.set_search_rows(ModelRc::from(Rc::new(VecModel::<VideoRow>::from(
                Vec::new(),
            ))));
            ui.set_search_state(PageState {
                loading: false,
                error: "".into(),
            });
            ui.set_search_has_more(false);
        }
        return;
    }
    run_search(app, query, None, false);
}

fn run_search(app: &Rc<App>, query: String, token: Option<String>, append: bool) {
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_search_state(PageState {
        loading: true,
        error: "".into(),
    });
    let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel::<()>();
    // Dropping the previous sender cancels any in-flight search.
    *app.search_cancel.borrow_mut() = Some(cancel_tx);
    let client = app.client.clone();
    let region = app.region.borrow().clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let params = SearchParams {
            query,
            page_token: token,
            region_code: Some(region),
            relevance_language: None,
            max_results: 25,
        };
        let result = tokio::select! {
            _ = cancel_rx => return,
            r = search::search_videos(&client, &params) => r,
        };
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| finish_search(app, result, append));
        });
    });
}

fn finish_search(
    app: &App,
    result: ultratube_core::Result<ultratube_core::models::Page<Video>>,
    append: bool,
) {
    let Some(ui) = app.ui.upgrade() else { return };
    match result {
        Ok(page) => {
            app.next_tokens
                .borrow_mut()
                .insert(ListKind::Search, page.next_page_token.clone());
            let thumb_urls = thumbnail_urls(&page.items);
            let items: Vec<VideoItem> = page.items.iter().map(to_ui_item).collect();
            let existing = if append {
                existing_model(ListKind::Search)
            } else {
                None
            };
            let offset = match existing {
                Some(model) => {
                    let offset = model.row_count();
                    for item in items {
                        model.push(item);
                    }
                    offset
                }
                None => {
                    let model = set_model(ListKind::Search, items);
                    ui.set_search_videos(ModelRc::from(model));
                    sync_grid_rows(app);
                    0
                }
            };
            let urls = if offset > 0 {
                thumb_urls
                    .into_iter()
                    .map(|(i, id, u)| (i + offset, id, u))
                    .collect()
            } else {
                thumb_urls
            };
            queue_thumbnails(app, ThumbTarget::Videos(ListKind::Search), urls);
            if offset > 0 {
                sync_grid_rows(app);
            }
            ui.set_search_state(PageState {
                loading: false,
                error: "".into(),
            });
            ui.set_search_has_more(page.next_page_token.is_some());
        }
        Err(e) => {
            ui.set_search_state(PageState {
                loading: false,
                error: "Something went wrong.".into(),
            });
            set_status(&ui, &format!("Search failed: {e}"));
        }
    }
}

fn wire_player(app: &Rc<App>) {
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_player_back(move || {
                let Some(ui) = app.ui.upgrade() else { return };
                let position = ui.get_player_position() as f64;
                let duration = ui.get_player_duration() as f64;
                let window = ui.window();
                if window.is_fullscreen() {
                    window.set_fullscreen(false);
                }
                ui.set_player_fullscreen(false);
                ui.set_player_controls_hidden(false);
                app.hide_timer.stop();
                if let Some(video) = app.current_video.borrow().clone() {
                    let completion = if duration > 0.0 {
                        position / duration
                    } else {
                        0.0
                    };
                    if position > 1.0 {
                        record_watch(&app, &video, position, completion);
                    }
                }
                if *app.playback_mode.borrow() == PlaybackMode::Music {
                    // Mini player (spec section 11): Back leaves the player
                    // page but keeps the shared engine playing on Home.
                    ui.set_mini_player_active(true);
                    ui.set_current_page(Page::Home);
                    return;
                }
                playback_stop(&app);
                *app.current_video.borrow_mut() = None;
                *app.queue.borrow_mut() = Vec::new();
                *app.queue_pos.borrow_mut() = None;
                ui.set_current_page(Page::Home);
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_play_pause(move || toggle_play_pause(&app));
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_seek(move |seconds| {
                let target = seconds.max(0.0) as f64;
                let current = app
                    .ui
                    .upgrade()
                    .map(|ui| ui.get_player_position() as f64)
                    .unwrap_or(0.0);
                if (target - current).abs() < 0.75 {
                    return;
                }
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_player_position(target as f32);
                }
                player_command(&app, PlayerCommand::SeekSeconds(target));
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_volume_changed(move |volume| {
                let volume = volume.clamp(0.0, 1.0);
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_player_volume(volume);
                }
                player_command(&app, PlayerCommand::SetVolume(volume));
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_toggle_fullscreen(move || {
                if let Some(ui) = app.ui.upgrade() {
                    let window = ui.window();
                    let fullscreen = !window.is_fullscreen();
                    window.set_fullscreen(fullscreen);
                    ui.set_player_fullscreen(fullscreen);
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_next_track(move || next_track(&app));
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_previous_track(move || previous_track(&app));
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_cycle_repeat(move || {
                let next = match *app.repeat.borrow() {
                    RepeatMode::Off => RepeatMode::One,
                    RepeatMode::One => RepeatMode::All,
                    RepeatMode::All => RepeatMode::Off,
                };
                *app.repeat.borrow_mut() = next;
                sync_queue_ui(&app);
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_player_activity(move || {
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_player_controls_hidden(false);
                }
                restart_hide_timer(&app);
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_mini_open(move || {
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_player_controls_hidden(false);
                    ui.set_current_page(Page::Player);
                    if ui.get_player_playing() {
                        restart_hide_timer(&app);
                    }
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_mini_close(move || {
                playback_stop(&app);
                *app.current_video.borrow_mut() = None;
                *app.queue.borrow_mut() = Vec::new();
                *app.queue_pos.borrow_mut() = None;
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_mini_player_active(false);
                }
            });
    }
}

/// Auto-hide player controls during active video playback (spec section 8):
/// after 3s without interaction, hide while playing in video mode on the
/// player page. Paused, music mode and any interaction keep them visible.
fn restart_hide_timer(app: &App) {
    app.hide_timer.start(
        slint::TimerMode::SingleShot,
        std::time::Duration::from_secs(3),
        || {
            with_app(|app| {
                let Some(ui) = app.ui.upgrade() else { return };
                if ui.get_current_page() == Page::Player
                    && ui.get_player_playing()
                    && !ui.get_player_music()
                {
                    ui.set_player_controls_hidden(true);
                }
            });
        },
    );
}

fn toggle_play_pause(app: &App) {
    let playing = !app
        .ui
        .upgrade()
        .map(|ui| ui.get_player_playing())
        .unwrap_or(false);
    if let Some(ui) = app.ui.upgrade() {
        ui.set_player_playing(playing);
    }
    player_command(
        app,
        if playing {
            PlayerCommand::Play
        } else {
            PlayerCommand::Pause
        },
    );
}

fn next_track(app: &App) {
    let len = app.queue.borrow().len();
    let pos = app.queue_pos.borrow().unwrap_or(0);
    let repeat = *app.repeat.borrow();
    let target = if pos + 1 < len {
        Some(pos + 1)
    } else if repeat == RepeatMode::All && len > 0 {
        Some(0)
    } else {
        None
    };
    if let Some(target) = target {
        play_queue_index(app, target);
    }
}

fn previous_track(app: &App) {
    let pos = app.queue_pos.borrow().unwrap_or(0);
    if pos > 0 {
        play_queue_index(app, pos - 1);
    } else {
        player_command(app, PlayerCommand::SeekSeconds(0.0));
    }
}

fn remove_row(kind: ListKind, video_id: &str) {
    model_slot(kind).with(|slot| {
        if let Some(model) = slot.borrow().as_ref() {
            let index = (0..model.row_count()).find(|i| {
                model
                    .row_data(*i)
                    .map(|item| item.video_id == video_id)
                    .unwrap_or(false)
            });
            if let Some(index) = index {
                model.remove(index);
            }
        }
    });
}

fn wire_settings(app: &Rc<App>) {
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_privacy_toggled(move |on| {
                app.client.privacy().set_enabled(on);
                let db = app.db.clone();
                let value = if on { "on" } else { "off" }.to_string();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let result = tokio::task::spawn_blocking(move || {
                        db.settings_set("privacy_filter", &value)
                    })
                    .await;
                    if let Err(e) = result {
                        tracing::debug!(error = %e, "privacy preference not persisted");
                    }
                });
                if let Some(ui) = app.ui.upgrade() {
                    let blocked = app.client.privacy().blocked_count();
                    ui.set_settings_blocked_count(blocked.min(i32::MAX as u64) as i32);
                    ui.set_settings_status(if on {
                        "Privacy protection enabled.".into()
                    } else {
                        "Privacy protection disabled.".into()
                    });
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_clear_thumbnail_cache(move || {
                let cache = app.cache.clone();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let freed = tokio::task::spawn_blocking(move || cache.clear()).await;
                    let _ = slint::invoke_from_event_loop(move || {
                        with_app(|app| {
                            let Some(ui) = app.ui.upgrade() else { return };
                            match freed {
                                Ok(Ok(bytes)) => {
                                    ui.set_settings_cache_mb(0);
                                    ui.set_settings_status(
                                        format!(
                                            "Thumbnail cache cleared ({} MB freed).",
                                            bytes / (1024 * 1024)
                                        )
                                        .into(),
                                    );
                                }
                                Ok(Err(e)) => {
                                    ui.set_settings_status(
                                        format!("Cache clear failed: {e}").into(),
                                    );
                                }
                                Err(e) => {
                                    ui.set_settings_status(
                                        format!("Cache clear failed: {e}").into(),
                                    );
                                }
                            }
                        });
                    });
                });
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_performance_mode_changed(move |index| {
                let mode = PerformanceMode::from_index(index as usize);
                *app.performance_mode.borrow_mut() = mode;
                // Budgets apply live (ADR-007): cache cap now, concurrency is
                // read per thumbnail request.
                app.cache.set_max_bytes(mode.thumbnail_cache_bytes());
                let db = app.db.clone();
                let value = mode.as_str().to_string();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let result = tokio::task::spawn_blocking(move || {
                        db.settings_set("performance_mode", &value)
                    })
                    .await;
                    if let Err(e) = result {
                        tracing::debug!(error = %e, "performance mode not persisted");
                    }
                });
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_settings_status(format!("Performance mode: {}.", mode.label()).into());
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_personalization_toggled(move |on| {
                app.personalization_enabled.set(on);
                let db = app.db.clone();
                let value = if on { "on" } else { "off" }.to_string();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let result = tokio::task::spawn_blocking(move || {
                        db.settings_set("personalization", &value)
                    })
                    .await;
                    if let Err(e) = result {
                        tracing::debug!(error = %e, "personalization preference not persisted");
                    }
                });
                if let Some(ui) = app.ui.upgrade() {
                    set_status(
                        &ui,
                        if on {
                            "Personalized Explore enabled."
                        } else {
                            "Personalized Explore disabled; Explore shows trending order."
                        },
                    );
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_reset_recommendations(move || {
                let db = app.db.clone();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let result = tokio::task::spawn_blocking(move || db.profile_reset()).await;
                    let _ = slint::invoke_from_event_loop(move || {
                        with_app(|app| {
                            if let Ok(Ok(())) = result
                                && let Some(ui) = app.ui.upgrade()
                            {
                                set_status(&ui, "Recommendation profile reset.");
                            }
                        });
                    });
                });
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_diagnostics_toggled(move |on| {
                app.diagnostics_enabled.set(on);
                let db = app.db.clone();
                let value = if on { "on" } else { "off" }.to_string();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let result = tokio::task::spawn_blocking(move || {
                        db.settings_set("diagnostics_enabled", &value)
                    })
                    .await;
                    if let Err(e) = result {
                        tracing::debug!(error = %e, "diagnostics preference not persisted");
                    }
                });
                if on {
                    start_diagnostics_timer(&app);
                } else {
                    app.diagnostics_timer.stop();
                    if let Some(ui) = app.ui.upgrade() {
                        ui.set_settings_diagnostics_rss("".into());
                    }
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_settings_back(move || {
                app.diagnostics_timer.stop();
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_settings_status("".into());
                    ui.set_current_page(Page::Home);
                }
            });
    }
}

fn open_settings(app: &Rc<App>) {
    if let Some(ui) = app.ui.upgrade() {
        let privacy = app.client.privacy();
        ui.set_settings_privacy_enabled(privacy.enabled());
        ui.set_settings_diagnostics_enabled(app.diagnostics_enabled.get());
        ui.set_settings_personalization_enabled(app.personalization_enabled.get());
        ui.set_settings_blocked_count(privacy.blocked_count().min(i32::MAX as u64) as i32);
        let quota = app.client.quota();
        ui.set_settings_quota_used(quota.used_today().min(i32::MAX as u64) as i32);
        ui.set_settings_quota_limit(quota.limit().min(i32::MAX as u64) as i32);
        ui.set_settings_performance_mode(app.performance_mode.borrow().index() as i32);
        ui.set_has_oauth_client_id(app.auth.has_client_id());
        ui.set_signed_in(app.auth.is_logged_in());
        ui.set_account_name(app.auth.account_name().unwrap_or_default().into());
        ui.set_current_page(Page::Settings);
    }
    if app.diagnostics_enabled.get() {
        start_diagnostics_timer(app);
    }
    let cache = app.cache.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let bytes = tokio::task::spawn_blocking(move || cache.total_bytes())
            .await
            .unwrap_or(0);
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| {
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_settings_cache_mb((bytes / (1024 * 1024)) as i32);
                }
            });
        });
    });
}

/// ADR-008: opt-in, low-frequency (5 s), only while the Settings page is
/// visible; stopped on navigation. Metrics that cannot be measured are
/// labeled unavailable, never estimated.
fn start_diagnostics_timer(app: &Rc<App>) {
    let timer_app = Rc::clone(app);
    app.diagnostics_timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(5),
        move || {
            let rss = ultratube_platform::resident_memory_bytes();
            let _ = &timer_app;
            let _ = slint::invoke_from_event_loop(move || {
                with_app(|app| {
                    let Some(ui) = app.ui.upgrade() else { return };
                    let text = match rss {
                        Some(bytes) => {
                            format!("Application memory: {} MB", bytes / (1024 * 1024))
                        }
                        None => "Application memory: unavailable on this platform".to_string(),
                    };
                    ui.set_settings_diagnostics_rss(text.into());
                });
            });
        },
    );
}

fn open_video(app: &Rc<App>, item: &VideoItem) {
    let Some(ui) = app.ui.upgrade() else { return };
    let video = video_from_item(item);
    let is_youtube = validate_video_id(&video.id);
    ui.set_player_title(item.title.clone());
    ui.set_player_channel(item.channel.clone());
    ui.set_player_thumbnail(item.thumbnail.clone());
    ui.set_mini_player_active(false);
    ui.set_current_page(Page::Player);

    if !is_youtube {
        ui.set_player_state_text("Invalid video id.".into());
        return;
    }
    let mode = if ui.get_home_tab() == 1 {
        PlaybackMode::Music
    } else {
        PlaybackMode::Video
    };
    *app.current_video.borrow_mut() = Some(video.clone());
    sync_favorite_ui(app, &video.id);
    record_watch(app, &video, 0.0, 0.0);
    build_queue(app, item);
    playback_start(app, MediaSource::YouTubeVideoId(video.id.clone()), mode);
}

/// Fire-and-forget watch-history write (personalization spec phase 2).
/// Failures are logged, never surfaced as playback errors.
fn record_watch(app: &App, video: &Video, position_secs: f64, completion_rate: f64) {
    let db = app.db.clone();
    let db_bumps = app.db.clone();
    let video = video.clone();
    let channel = video.channel_id.clone();
    let channel_fallback = video.channel_title.clone();
    let topic = video.category_id.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let result = tokio::task::spawn_blocking(move || {
            db.history_record(&video, position_secs, completion_rate)
        })
        .await;
        match result {
            Ok(Ok(())) => {
                // Behavioral signal: small incremental channel/topic bumps
                // (spec §6: never a profile rebuild).
                let db = db_bumps;
                let _ = tokio::task::spawn_blocking(move || {
                    let key = if channel.is_empty() {
                        &channel_fallback
                    } else {
                        &channel
                    };
                    let _ = db.profile_bump_channel(key, 0.05);
                    if let Some(topic) = topic {
                        let _ = db.profile_bump_topic(&topic, 0.05);
                    }
                })
                .await;
            }
            Ok(Err(e)) => tracing::debug!(error = %e, "history write failed"),
            Err(e) => tracing::debug!(error = %e, "history write failed"),
        }
    });
}

fn sync_favorite_ui(app: &App, video_id: &str) {
    let db = app.db.clone();
    let id = video_id.to_string();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let result = tokio::task::spawn_blocking(move || db.favorite_contains(&id)).await;
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| {
                if let (Some(ui), Ok(Ok(favorite))) = (app.ui.upgrade(), result) {
                    ui.set_player_favorite(favorite);
                }
            });
        });
    });
}

fn history_to_ui_item(entry: &HistoryEntry) -> VideoItem {
    let mut item = to_ui_item(&entry.video);
    if entry.completion_rate > 0.0 {
        item.published = format!("Watched - {:.0}%", entry.completion_rate * 100.0).into();
    }
    item
}

fn load_history(app: &Rc<App>) {
    let db = app.db.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let entries = tokio::task::spawn_blocking(move || db.history_list(200)).await;
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| {
                let Some(ui) = app.ui.upgrade() else { return };
                match entries {
                    Ok(Ok(list)) => {
                        let thumb_urls: Vec<(usize, String, String)> = list
                            .iter()
                            .enumerate()
                            .filter_map(|(idx, e)| {
                                e.video
                                    .thumbnail_url
                                    .clone()
                                    .map(|u| (idx, e.video.id.clone(), u))
                            })
                            .collect();
                        let items: Vec<VideoItem> = list.iter().map(history_to_ui_item).collect();
                        let model = set_model(ListKind::History, items);
                        ui.set_history_videos(ModelRc::from(model));
                        queue_thumbnails(app, ThumbTarget::Videos(ListKind::History), thumb_urls);
                    }
                    Ok(Err(e)) => {
                        set_status(&ui, &format!("History load failed: {e}"));
                    }
                    Err(e) => {
                        set_status(&ui, &format!("History load failed: {e}"));
                    }
                }
            });
        });
    });
}

fn load_favorites(app: &Rc<App>) {
    let db = app.db.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let videos = tokio::task::spawn_blocking(move || db.favorite_list(200)).await;
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| {
                let Some(ui) = app.ui.upgrade() else { return };
                match videos {
                    Ok(Ok(list)) => {
                        let thumb_urls = thumbnail_urls(&list);
                        let items: Vec<VideoItem> = list.iter().map(to_ui_item).collect();
                        let model = set_model(ListKind::Favorites, items);
                        ui.set_favorite_videos(ModelRc::from(model));
                        queue_thumbnails(app, ThumbTarget::Videos(ListKind::Favorites), thumb_urls);
                    }
                    Ok(Err(e)) => {
                        set_status(&ui, &format!("Favorites load failed: {e}"));
                    }
                    Err(e) => {
                        set_status(&ui, &format!("Favorites load failed: {e}"));
                    }
                }
            });
        });
    });
}

fn build_queue(app: &Rc<App>, item: &VideoItem) {
    let collect = |model: &Rc<VecModel<VideoItem>>| {
        (0..model.row_count())
            .filter_map(|i| model.row_data(i))
            .map(|it| video_from_item(&it))
            .collect::<Vec<Video>>()
    };
    let mut queue: Vec<Video> = match existing_model(ListKind::Search) {
        Some(model) if model.row_count() > 0 => collect(&model),
        _ => existing_model(ListKind::Home)
            .map(|model| collect(&model))
            .unwrap_or_default(),
    };
    let mut pos = queue.iter().position(|v| v.id == item.video_id.as_str());
    if queue.is_empty() {
        queue.push(video_from_item(item));
        pos = Some(0);
    }
    queue.truncate(QUEUE_CAP);
    *app.queue.borrow_mut() = queue;
    *app.queue_pos.borrow_mut() = Some(pos.unwrap_or(0));
    sync_queue_ui(app);
}

fn play_queue_index(app: &App, index: usize) {
    let video = app.queue.borrow().get(index).cloned();
    let Some(video) = video else { return };
    *app.queue_pos.borrow_mut() = Some(index);
    if let Some(ui) = app.ui.upgrade() {
        ui.set_player_title(video.title.clone().into());
        ui.set_player_channel(video.channel_title.clone().into());
        ui.set_player_thumbnail(slint::Image::default());
    }
    *app.current_video.borrow_mut() = Some(video.clone());
    sync_favorite_ui(app, &video.id);
    record_watch(app, &video, 0.0, 0.0);
    let mode = *app.playback_mode.borrow();
    playback_start(app, MediaSource::YouTubeVideoId(video.id), mode);
    sync_queue_ui(app);
}

fn sync_queue_ui(app: &App) {
    let Some(ui) = app.ui.upgrade() else { return };
    let pos = app.queue_pos.borrow().unwrap_or(0);
    let len = app.queue.borrow().len();
    let repeat = *app.repeat.borrow();
    ui.set_player_repeat(repeat as i32);
    ui.set_player_has_next(len > 0 && (pos + 1 < len || repeat == RepeatMode::All));
    ui.set_player_has_prev(len > 0 && pos > 0);
    ui.set_player_music(*app.playback_mode.borrow() == PlaybackMode::Music);
}

fn playback_start(app: &App, source: MediaSource, mode: PlaybackMode) {
    playback_stop(app);
    *app.playback_mode.borrow_mut() = mode;
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_player_state_text("Resolving…".into());
    ui.set_player_playing(false);
    ui.set_player_position(0.0);
    ui.set_player_duration(0.0);
    ui.set_player_position_text("0:00".into());
    ui.set_player_duration_text("".into());
    ui.set_player_decode_text("".into());
    ui.set_player_stats_text("".into());
    ui.set_player_error(false);
    ui.set_player_controls_hidden(false);
    app.hide_timer.stop();
    sync_queue_ui(app);
    let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel::<()>();
    app.player.borrow_mut().resolve_cancel = Some(cancel_tx);
    let ytdlp = app.ytdlp.clone();
    let rt = app.rt.clone();
    app.playback_generation.set(app.playback_generation.get() + 1);
    let generation = app.playback_generation.get();
    rt.spawn(async move {
        let result = match mode {
            PlaybackMode::Music => ytdlp.resolve_audio(source, cancel_rx).await,
            PlaybackMode::Video => ytdlp.resolve(source, cancel_rx).await,
        };
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| playback_resolved(app, generation, result));
        });
    });
}

fn playback_resolved(
    app: &App,
    generation: u64,
    result: std::result::Result<ResolvedSource, ResolveError>,
) {
    if app.playback_generation.get() != generation {
        // A newer start/stop superseded this resolve; never touch the engine.
        return;
    }
    let Some(ui) = app.ui.upgrade() else { return };
    match result {
        Ok(source) => {
            ui.set_player_state_text("Buffering…".into());
            let audio_only = *app.playback_mode.borrow() == PlaybackMode::Music;
            if audio_only {
                app.player.borrow_mut().last_source = Some(source.clone());
            }
            #[cfg(feature = "native-playback")]
            match ensure_engine(app).and_then(|()| load_source(app, &source, audio_only)) {
                Ok(()) => {}
                Err(e) => {
                    ui.set_player_state_text(format!("Playback failed: {e}").into());
                    ui.set_player_playing(false);
                }
            }
            #[cfg(not(feature = "native-playback"))]
            {
                let _ = (app, &source);
                ui.set_player_state_text(
                    "This build was compiled without native playback support.".into(),
                );
            }
        }
        Err(ResolveError::Cancelled) => {
            // Superseded by a newer playback start; not an error.
        }
        Err(e) => {
            set_status(&ui, &resolve_error_label(&e));
            ui.set_player_state_text("Unable to play this video.".into());
            ui.set_player_error(true);
            ui.set_player_playing(false);
        }
    }
}

#[cfg(feature = "native-playback")]
fn load_source(app: &App, source: &ResolvedSource, audio_only: bool) -> ultratube_core::Result<()> {
    let mut player = app.player.borrow_mut();
    let Some(engine) = player.engine.as_mut() else {
        return Err(ultratube_core::Error::Playback(
            "player engine unavailable".into(),
        ));
    };
    engine.set_video_output(!audio_only)?;
    engine.load(source)
}

#[cfg(feature = "native-playback")]
fn ensure_engine(app: &App) -> ultratube_core::Result<()> {
    if app.player.borrow().engine.is_some() {
        return Ok(());
    }
    let (tx, rx) = std::sync::mpsc::channel::<PlayerEvent>();
    let wid = app.ui.upgrade().and_then(|ui| {
        ultratube_platform::mpv_wid_from_window_handle(&ui.window().window_handle()).ok()
    });
    let engine = MpvEngine::new(tx, wid)?;
    spawn_event_forwarder(rx);
    app.player.borrow_mut().engine = Some(engine);
    Ok(())
}

#[cfg(feature = "native-playback")]
fn spawn_event_forwarder(rx: std::sync::mpsc::Receiver<PlayerEvent>) {
    let _ = std::thread::Builder::new()
        .name("ultratube-player-forward".into())
        .spawn(move || {
            while let Ok(event) = rx.recv() {
                let delivered = slint::invoke_from_event_loop(move || {
                    with_app(|app| apply_player_event(app, event));
                })
                .is_ok();
                if !delivered {
                    break;
                }
            }
        });
}

fn player_command(app: &App, command: PlayerCommand) {
    #[cfg(feature = "native-playback")]
    {
        let mut player = app.player.borrow_mut();
        if let Some(engine) = player.engine.as_mut()
            && let Err(e) = engine.execute(&command)
        {
            tracing::debug!(error = %e, "player command failed");
        }
    }
    #[cfg(not(feature = "native-playback"))]
    {
        let _ = (app, &command);
        tracing::debug!(
            ?command,
            "player command ignored: build without native playback"
        );
    }
}

fn playback_stop(app: &App) {
    // Invalidate any queued resolve callback before tearing the engine down.
    app.playback_generation.set(app.playback_generation.get() + 1);
    app.player.borrow_mut().resolve_cancel.take();
    app.player.borrow_mut().last_source = None;
    #[cfg(feature = "native-playback")]
    if let Some(mut engine) = app.player.borrow_mut().engine.take() {
        engine.shutdown();
    }
    app.hide_timer.stop();
    if let Some(ui) = app.ui.upgrade() {
        ui.set_player_playing(false);
        ui.set_player_state_text("Stopped".into());
        ui.set_player_decode_text("".into());
        ui.set_player_controls_hidden(false);
    }
}

#[cfg(feature = "native-playback")]
fn apply_player_event(app: &App, event: PlayerEvent) {
    let Some(ui) = app.ui.upgrade() else { return };
    match event {
        PlayerEvent::StateChanged(state) => {
            // State transitions (seek restart, play/pause) repaint the
            // position UI immediately instead of waiting out the interval.
            app.last_position_paint
                .set(std::time::Instant::now() - POSITION_UI_INTERVAL);
            let (label, playing) = match &state {
                PlaybackState::Idle => ("Idle".to_string(), false),
                PlaybackState::Resolving => ("Resolving…".to_string(), false),
                PlaybackState::Buffering => ("Buffering…".to_string(), false),
                PlaybackState::Playing => ("Playing".to_string(), true),
                PlaybackState::Paused => ("Paused".to_string(), false),
                PlaybackState::Ended => ("Ended".to_string(), false),
                PlaybackState::Failed(_) => ("Unable to play this video.".to_string(), false),
            };
            ui.set_player_state_text(label.into());
            ui.set_player_playing(playing);
            if let PlaybackState::Failed(msg) = &state {
                // Raw details go to the status bar, never into the player UI.
                set_status(&ui, &format!("Playback failed: {msg}"));
            }
            let failed = matches!(state, PlaybackState::Failed(_));
            ui.set_player_error(failed);
            if playing {
                restart_hide_timer(app);
            } else {
                app.hide_timer.stop();
                ui.set_player_controls_hidden(false);
            }
            if state == PlaybackState::Ended && *app.playback_mode.borrow() == PlaybackMode::Music {
                handle_music_end(app);
            }
        }
        PlayerEvent::PositionChanged(position) => {
            // Gate the repaint, not the data: the newest position stays in
            // `player_position` on the next allowed tick (~POSITION_UI_INTERVAL),
            // so the slider converges within one interval after seeks.
            let now = std::time::Instant::now();
            if now.duration_since(app.last_position_paint.get()) < POSITION_UI_INTERVAL {
                return;
            }
            app.last_position_paint.set(now);
            ui.set_player_position(position as f32);
            ui.set_player_position_text(format_duration(position.max(0.0) as u64).into());
        }
        PlayerEvent::DurationChanged(duration) => {
            ui.set_player_duration(duration as f32);
            if duration > 0.0 {
                ui.set_player_duration_text(format_duration(duration as u64).into());
            }
        }
        PlayerEvent::DecodeChanged(label) => {
            ui.set_player_decode_text(format!("decode: {label}").into());
        }
        PlayerEvent::StatsChanged(stats) => {
            ui.set_player_stats_text(stats_label(&stats).into());
        }
    }
}

/// Music Mode auto-advance: repeat-one restarts the current stream in place;
/// otherwise it walks the queue (wrapping when Repeat All is set).
#[cfg(feature = "native-playback")]
fn handle_music_end(app: &App) {
    let repeat = *app.repeat.borrow();
    if repeat == RepeatMode::One {
        let source = app.player.borrow().last_source.clone();
        if let Some(source) = source {
            let _ = load_source(app, &source, true);
            player_command(app, PlayerCommand::Play);
        }
        return;
    }
    let len = app.queue.borrow().len();
    let pos = app.queue_pos.borrow().unwrap_or(0);
    let next = if pos + 1 < len {
        Some(pos + 1)
    } else if repeat == RepeatMode::All && len > 0 {
        Some(0)
    } else {
        None
    };
    if let Some(next) = next {
        play_queue_index(app, next);
    }
}

fn resolve_error_label(error: &ResolveError) -> String {
    match error {
        ResolveError::Failed { kind, message } => {
            tracing::info!(%message, "resolve failed");
            kind.user_message().to_string()
        }
        ResolveError::Cancelled => "Resolution cancelled.".into(),
        ResolveError::Timeout => "Resolving timed out.".into(),
        other => other.to_string(),
    }
}

// ===========================================================================
// Account area (login spec): optional Google sign-in, session management and
// the authorized content pages. Nothing here runs for guests except the
// one-shot local keyring restore at startup.
// ===========================================================================

/// OAuth client ID resolution order: environment first (like the API key),
/// then the value saved in Settings. Never a compiled-in secret - installed
/// desktop apps use only a public client ID plus PKCE.
fn resolve_oauth_client_id(app: &App) -> Option<String> {
    if let Ok(id) = std::env::var("ULTRATUBE_GOOGLE_CLIENT_ID") {
        let id = id.trim().to_string();
        if !id.is_empty() {
            return Some(id);
        }
    }
    app.db
        .settings_get("google_client_id")
        .ok()
        .flatten()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn set_auth_ui(app: &App, signed_in: bool, busy: bool, name: &str, email: &str) {
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_signed_in(signed_in);
    ui.set_auth_busy(busy);
    ui.set_account_name(name.into());
    ui.set_account_email(email.into());
    let initial = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "U".to_string());
    ui.set_account_initial(initial.into());
    app.auth_busy.set(busy);
}

/// Enter the guest state: hide authed navigation, drop account data and
/// leave the account pages if one is open.
fn enter_guest_state(app: &App) {
    set_auth_ui(app, false, false, "", "");
    SUBSCRIPTIONS_MODEL.with(|slot| *slot.borrow_mut() = None);
    PLAYLISTS_MODEL.with(|slot| *slot.borrow_mut() = None);
    for kind in [ListKind::ChannelVideos, ListKind::PlaylistVideos] {
        model_slot(kind).with(|slot| *slot.borrow_mut() = None);
    }
    *app.subs_token.borrow_mut() = None;
    *app.playlists_token.borrow_mut() = None;
    *app.current_channel_id.borrow_mut() = None;
    *app.current_playlist_id.borrow_mut() = None;
    if let Some(ui) = app.ui.upgrade() {
        ui.set_subscription_channels(ModelRc::from(Rc::new(VecModel::<ChannelItem>::from(
            Vec::new(),
        ))));
        ui.set_playlists(ModelRc::from(Rc::new(VecModel::<PlaylistItem>::from(
            Vec::new(),
        ))));
        ui.set_channel_videos(ModelRc::from(Rc::new(VecModel::<VideoItem>::from(
            Vec::new(),
        ))));
        ui.set_playlist_videos(ModelRc::from(Rc::new(VecModel::<VideoItem>::from(
            Vec::new(),
        ))));
        if matches!(ui.get_current_page(), Page::Subscriptions | Page::Playlists) {
            ui.set_current_page(Page::Home);
        }
    }
}

/// Session-expired handling: a revoked or unrecoverable session drops the
/// user back to guest with a clear message; guest features keep working.
fn handle_session_expired(app: &App) {
    enter_guest_state(app);
    if let Some(ui) = app.ui.upgrade() {
        set_status(&ui, "Your session has expired. Sign in again to continue.");
    }
}

fn wire_account(app: &Rc<App>) {
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_sign_in(move || start_sign_in(&app));
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_sign_out(move || sign_out(&app));
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_open_subscriptions(move || {
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_current_page(Page::Subscriptions);
                }
                load_subscriptions(&app, None, false);
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_subscriptions_back(move || {
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_current_page(Page::Home);
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_open_channel(move |channel| open_channel(&app, &channel));
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_channel_back(move || {
                // Back from a channel goes to the subscription list.
                *app.current_channel_id.borrow_mut() = None;
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_channel_detail_active(false);
                    ui.set_channel_detail_title("Subscriptions".into());
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_load_more_subscriptions(move || {
                let token = app.subs_token.borrow().clone();
                if let Some(token) = token {
                    load_subscriptions(&app, Some(token), true);
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_load_more_channel_videos(move || {
                let token = app.channel_token.borrow().clone();
                if let Some(token) = token {
                    load_channel_uploads(&app, Some(token), true);
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_retry_channel(move || load_channel_uploads(&app, None, false));
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_open_playlists(move || {
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_current_page(Page::Playlists);
                }
                load_playlists(&app, None, false);
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_playlists_back(move || {
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_current_page(Page::Home);
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_open_playlist(move |playlist| open_playlist(&app, &playlist));
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_playlists_back(move || {
                *app.current_playlist_id.borrow_mut() = None;
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_playlist_detail_active(false);
                    ui.set_playlist_detail_title("My Playlists".into());
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_load_more_playlists(move || {
                let token = app.playlists_token.borrow().clone();
                if let Some(token) = token {
                    load_playlists(&app, Some(token), true);
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_load_more_playlist_videos(move || {
                let token = app.playlist_token.borrow().clone();
                if let Some(token) = token {
                    load_playlist_videos(&app, Some(token), true);
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_retry_playlist(move || load_playlist_videos(&app, None, false));
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_save_oauth_client_id(move || {
                let Some(ui) = app.ui.upgrade() else { return };
                let id = ui.get_new_oauth_client_id().trim().to_string();
                if id.is_empty() {
                    return;
                }
                app.auth.set_client_id(&id);
                let db = app.db.clone();
                let stored = id.clone();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        db.settings_set("google_client_id", &stored)
                    })
                    .await;
                });
                ui.set_has_oauth_client_id(true);
                ui.set_new_oauth_client_id("".into());
                set_status(&ui, "Google OAuth client ID saved.");
            });
    }
}

/// One sign-in attempt end to end: loopback bind -> browser -> callback
/// validation -> code exchange -> channel lookup. Runs off the UI thread;
/// the event loop only receives the final result.
fn start_sign_in(app: &Rc<App>) {
    if app.auth_busy.get() {
        return;
    }
    let Some(client_id) = resolve_oauth_client_id(app) else {
        if let Some(ui) = app.ui.upgrade() {
            set_status(
                &ui,
                "Sign-in unavailable: add a Google OAuth client ID in Settings (see docs/login.md).",
            );
        }
        return;
    };
    app.auth.set_client_id(&client_id);

    // A second click replaces any pending attempt.
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    if let Some(previous) = app.sign_in_cancel.borrow_mut().replace(Arc::clone(&cancel)) {
        previous.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    // Keep an existing display name visible while a re-sign-in is running.
    let current_name = app.auth.account_name().unwrap_or_default();
    set_auth_ui(app, app.auth.is_logged_in(), true, &current_name, "");

    let client = app.client.clone();
    let tm = app.auth.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let result = run_sign_in(&client, &tm, &client_id, &cancel).await;
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| finish_sign_in(app, result));
        });
    });
}

async fn run_sign_in(
    client: &Client,
    tm: &TokenManager,
    client_id: &str,
    cancel: &Arc<std::sync::atomic::AtomicBool>,
) -> AuthResult<ultratube_auth::AccountInfo> {
    let flow = tokio::task::spawn_blocking({
        let client_id = client_id.to_string();
        move || ultratube_auth::SignInFlow::begin(&client_id)
    })
    .await
    .map_err(|e| AuthError::Internal(format!("sign-in task: {e}")))??;
    flow.open()?;

    let verifier = flow.verifier.clone();
    let redirect_uri = flow.redirect_uri.clone();
    let code = {
        let cancel = Arc::clone(cancel);
        tokio::task::spawn_blocking(move || flow.wait_callback(&cancel))
            .await
            .map_err(|e| AuthError::Internal(format!("callback task: {e}")))??
    };

    let resp = ultratube_auth::oauth::exchange_code(
        &tm.http(),
        client_id,
        &redirect_uri,
        &code,
        &verifier,
    )
    .await?;
    let email = resp
        .id_token
        .as_deref()
        .and_then(ultratube_auth::oauth::parse_id_token_email);
    {
        // Keyring I/O stays off the async workers (and the UI thread).
        let tm = tm.clone();
        let (access, refresh) = (resp.access_token, resp.refresh_token);
        let expires_at = ultratube_auth::tokens::unix_now() + resp.expires_in.max(60);
        tokio::task::spawn_blocking(move || {
            tm.set_tokens(
                ultratube_auth::StoredTokens {
                    access_token: access,
                    refresh_token: refresh,
                    expires_at,
                },
                "",
            )
        })
        .await
        .map_err(|e| AuthError::Internal(format!("persist task: {e}")))??;
    }

    // Authorized call right after sign-in proves the token works and gives
    // the header its display name (login spec PART 4.4).
    let channel = account_api::my_channel(client, tm).await.map_err(|e| {
        // Sign-in itself succeeded; only the display lookup failed.
        AuthError::Internal(format!("account lookup failed: {e}"))
    })?;
    {
        let tm = tm.clone();
        let title = channel.title.clone();
        let _ = tokio::task::spawn_blocking(move || tm.set_account_name(&title)).await;
    }
    Ok(ultratube_auth::AccountInfo {
        name: channel.title,
        email,
        avatar_url: channel.thumbnail_url,
        channel_id: channel.id,
    })
}

fn finish_sign_in(app: &App, result: AuthResult<ultratube_auth::AccountInfo>) {
    match result {
        Ok(account) => {
            set_auth_ui(
                app,
                true,
                false,
                &account.name,
                account.email.as_deref().unwrap_or(""),
            );
            if let Some(ui) = app.ui.upgrade() {
                set_status(
                    &ui,
                    &format!(
                        "Signed in as {}. Subscriptions and playlists are available.",
                        if account.name.is_empty() {
                            "your Google account"
                        } else {
                            &account.name
                        }
                    ),
                );
            }
        }
        Err(AuthError::Storage(msg)) => {
            // Session works now; only persistence failed.
            set_auth_ui(
                app,
                true,
                false,
                &app.auth.account_name().unwrap_or_default(),
                "",
            );
            if let Some(ui) = app.ui.upgrade() {
                set_status(
                    &ui,
                    &format!("Signed in, but credentials could not be stored securely: {msg}"),
                );
            }
        }
        Err(e) => {
            set_auth_ui(app, app.auth.is_logged_in(), false, "", "");
            if let Some(ui) = app.ui.upgrade() {
                set_status(&ui, &e.to_string());
            }
        }
    }
}

/// Sign out: clear local credentials immediately, then revoke the token
/// server-side in the background (best-effort, PART 6.9).
fn sign_out(app: &Rc<App>) {
    let tm = app.auth.clone();
    let tokens = tm.current();
    // Local credential wipe never depends on the network; keyring I/O runs
    // off the UI thread.
    app.rt.spawn_blocking({
        let tm = tm.clone();
        move || tm.clear()
    });
    enter_guest_state(app);
    if let Some(ui) = app.ui.upgrade() {
        set_status(&ui, "Signed out.");
    }
    let rt = app.rt.clone();
    rt.spawn(async move {
        if let Some(tokens) = tokens {
            let http = tm.http();
            let target = tokens.refresh_token.clone().unwrap_or(tokens.access_token);
            if let Err(e) = ultratube_auth::oauth::revoke(&http, &target).await {
                tracing::info!(error = %e, "token revocation failed (credentials already cleared)");
            }
        }
    });
}

/// Cold-start session restore: one local keyring read, zero network. A
/// restored session only updates the header; account data stays lazy.
fn restore_session(app: &Rc<App>) {
    let tm = app.auth.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let restored = tokio::task::spawn_blocking(move || tm.restore())
            .await
            .unwrap_or(false);
        if !restored {
            return;
        }
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| {
                let name = app.auth.account_name().unwrap_or_default();
                set_auth_ui(app, true, false, &name, "");
            });
        });
    });
}

// ---------------------------------------------------------------------------
// Authorized data loading (subscriptions / playlists / channel uploads)
// ---------------------------------------------------------------------------

fn subscriptions_error(app: &App, error: &ultratube_core::Error) {
    if matches!(error, ultratube_core::Error::SessionExpired) {
        handle_session_expired(app);
        return;
    }
    if let Some(ui) = app.ui.upgrade() {
        ui.set_subscriptions_state(PageState {
            loading: false,
            error: "Something went wrong.".into(),
        });
        set_status(&ui, &format!("Subscriptions failed: {error}"));
    }
}

fn load_subscriptions(app: &Rc<App>, token: Option<String>, append: bool) {
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_subscriptions_state(PageState {
        loading: true,
        error: "".into(),
    });
    if !append {
        ui.set_subscriptions_has_more(false);
    }
    let client = app.client.clone();
    let tm = app.auth.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let result = account_api::my_subscriptions(&client, &tm, token.as_deref(), 25).await;
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| finish_subscriptions(app, result, append));
        });
    });
}

fn finish_subscriptions(
    app: &App,
    result: ultratube_core::Result<ultratube_core::models::Page<account_api::Subscription>>,
    append: bool,
) {
    let Some(ui) = app.ui.upgrade() else { return };
    match result {
        Ok(page) => {
            *app.subs_token.borrow_mut() = page.next_page_token.clone();
            let thumb_urls: Vec<(usize, String, String)> = page
                .items
                .iter()
                .enumerate()
                .filter_map(|(idx, s)| {
                    s.thumbnail_url
                        .clone()
                        .map(|u| (idx, s.channel_id.clone(), u))
                })
                .collect();
            let items: Vec<ChannelItem> = page
                .items
                .iter()
                .map(|s| ChannelItem {
                    channel_id: s.channel_id.clone().into(),
                    title: s.title.clone().into(),
                    thumbnail_url: s.thumbnail_url.clone().unwrap_or_default().into(),
                    thumbnail: slint::Image::default(),
                })
                .collect();
            let model = match (
                append,
                SUBSCRIPTIONS_MODEL.with(|slot| slot.borrow().as_ref().cloned()),
            ) {
                (true, Some(existing)) => {
                    for item in items {
                        existing.push(item);
                    }
                    existing
                }
                _ => {
                    let model = Rc::new(VecModel::from(items));
                    SUBSCRIPTIONS_MODEL.with(|slot| *slot.borrow_mut() = Some(model.clone()));
                    model
                }
            };
            ui.set_subscription_channels(ModelRc::from(model));
            ui.set_subscriptions_has_more(page.next_page_token.is_some());
            ui.set_subscriptions_state(PageState {
                loading: false,
                error: "".into(),
            });
            queue_thumbnails(app, ThumbTarget::Channels, thumb_urls);
        }
        Err(e) => {
            ui.set_subscriptions_state(PageState {
                loading: false,
                error: "".into(),
            });
            subscriptions_error(app, &e);
        }
    }
}

fn open_channel(app: &Rc<App>, channel: &ChannelItem) {
    let Some(ui) = app.ui.upgrade() else { return };
    *app.current_channel_id.borrow_mut() = Some(channel.channel_id.to_string());
    ui.set_channel_detail_id(channel.channel_id.clone());
    ui.set_channel_detail_title(channel.title.clone());
    ui.set_channel_detail_active(true);
    load_channel_uploads(app, None, false);
}

fn load_channel_uploads(app: &Rc<App>, token: Option<String>, append: bool) {
    let Some(channel_id) = app.current_channel_id.borrow().clone() else {
        return;
    };
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_channel_state(PageState {
        loading: true,
        error: "".into(),
    });
    if !append {
        ui.set_channel_has_more(false);
    }
    let client = app.client.clone();
    let tm = app.auth.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let result =
            account_api::channel_uploads(&client, &tm, &channel_id, token.as_deref(), 25).await;
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| finish_channel_uploads(app, result, append));
        });
    });
}

fn finish_channel_uploads(
    app: &App,
    result: ultratube_core::Result<ultratube_core::models::Page<Video>>,
    append: bool,
) {
    let Some(ui) = app.ui.upgrade() else { return };
    match result {
        Ok(page) => {
            *app.channel_token.borrow_mut() = page.next_page_token.clone();
            let thumb_urls = thumbnail_urls(&page.items);
            let items: Vec<VideoItem> = page.items.iter().map(to_ui_item).collect();
            let model = match (
                append,
                model_slot(ListKind::ChannelVideos).with(|slot| slot.borrow().as_ref().cloned()),
            ) {
                (true, Some(existing)) => {
                    for item in items {
                        existing.push(item);
                    }
                    existing
                }
                _ => {
                    let model = Rc::new(VecModel::from(items));
                    model_slot(ListKind::ChannelVideos)
                        .with(|slot| *slot.borrow_mut() = Some(model.clone()));
                    model
                }
            };
            ui.set_channel_videos(ModelRc::from(model));
            ui.set_channel_has_more(page.next_page_token.is_some());
            ui.set_channel_state(PageState {
                loading: false,
                error: "".into(),
            });
            queue_thumbnails(
                app,
                ThumbTarget::Videos(ListKind::ChannelVideos),
                thumb_urls,
            );
        }
        Err(e) => {
            ui.set_channel_state(PageState {
                loading: false,
                error: "Something went wrong.".into(),
            });
            if matches!(e, ultratube_core::Error::SessionExpired) {
                handle_session_expired(app);
            } else {
                set_status(&ui, &format!("Channel videos failed: {e}"));
            }
        }
    }
}

fn load_playlists(app: &Rc<App>, token: Option<String>, append: bool) {
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_playlists_state(PageState {
        loading: true,
        error: "".into(),
    });
    if !append {
        ui.set_playlists_has_more(false);
    }
    let client = app.client.clone();
    let tm = app.auth.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let result = account_api::my_playlists(&client, &tm, token.as_deref(), 25).await;
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| finish_playlists(app, result, append));
        });
    });
}

fn finish_playlists(
    app: &App,
    result: ultratube_core::Result<ultratube_core::models::Page<account_api::Playlist>>,
    append: bool,
) {
    let Some(ui) = app.ui.upgrade() else { return };
    match result {
        Ok(page) => {
            *app.playlists_token.borrow_mut() = page.next_page_token.clone();
            let thumb_urls: Vec<(usize, String, String)> = page
                .items
                .iter()
                .enumerate()
                .filter_map(|(idx, p)| p.thumbnail_url.clone().map(|u| (idx, p.id.clone(), u)))
                .collect();
            let items: Vec<PlaylistItem> = page
                .items
                .iter()
                .map(|p| PlaylistItem {
                    playlist_id: p.id.clone().into(),
                    title: p.title.clone().into(),
                    count: if p.item_count > 0 {
                        p.item_count.to_string().into()
                    } else {
                        "".into()
                    },
                    thumbnail_url: p.thumbnail_url.clone().unwrap_or_default().into(),
                    thumbnail: slint::Image::default(),
                })
                .collect();
            let model = match (
                append,
                PLAYLISTS_MODEL.with(|slot| slot.borrow().as_ref().cloned()),
            ) {
                (true, Some(existing)) => {
                    for item in items {
                        existing.push(item);
                    }
                    existing
                }
                _ => {
                    let model = Rc::new(VecModel::from(items));
                    PLAYLISTS_MODEL.with(|slot| *slot.borrow_mut() = Some(model.clone()));
                    model
                }
            };
            ui.set_playlists(ModelRc::from(model));
            ui.set_playlists_has_more(page.next_page_token.is_some());
            ui.set_playlists_state(PageState {
                loading: false,
                error: "".into(),
            });
            queue_thumbnails(app, ThumbTarget::Playlists, thumb_urls);
        }
        Err(e) => {
            ui.set_playlists_state(PageState {
                loading: false,
                error: "".into(),
            });
            if matches!(e, ultratube_core::Error::SessionExpired) {
                handle_session_expired(app);
            } else {
                set_status(&ui, &format!("Playlists failed: {e}"));
            }
        }
    }
}

fn open_playlist(app: &Rc<App>, playlist: &PlaylistItem) {
    let Some(ui) = app.ui.upgrade() else { return };
    *app.current_playlist_id.borrow_mut() = Some(playlist.playlist_id.to_string());
    ui.set_playlist_detail_title(playlist.title.clone());
    ui.set_playlist_detail_active(true);
    load_playlist_videos(app, None, false);
}

fn load_playlist_videos(app: &Rc<App>, token: Option<String>, append: bool) {
    let Some(playlist_id) = app.current_playlist_id.borrow().clone() else {
        return;
    };
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_playlist_state(PageState {
        loading: true,
        error: "".into(),
    });
    if !append {
        ui.set_playlist_has_more(false);
    }
    let client = app.client.clone();
    let tm = app.auth.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let result =
            account_api::playlist_videos(&client, &tm, &playlist_id, token.as_deref(), 25).await;
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| finish_playlist_videos(app, result, append));
        });
    });
}

fn finish_playlist_videos(
    app: &App,
    result: ultratube_core::Result<ultratube_core::models::Page<Video>>,
    append: bool,
) {
    let Some(ui) = app.ui.upgrade() else { return };
    match result {
        Ok(page) => {
            *app.playlist_token.borrow_mut() = page.next_page_token.clone();
            let thumb_urls = thumbnail_urls(&page.items);
            let items: Vec<VideoItem> = page.items.iter().map(to_ui_item).collect();
            let model = match (
                append,
                model_slot(ListKind::PlaylistVideos).with(|slot| slot.borrow().as_ref().cloned()),
            ) {
                (true, Some(existing)) => {
                    for item in items {
                        existing.push(item);
                    }
                    existing
                }
                _ => {
                    let model = Rc::new(VecModel::from(items));
                    model_slot(ListKind::PlaylistVideos)
                        .with(|slot| *slot.borrow_mut() = Some(model.clone()));
                    model
                }
            };
            ui.set_playlist_videos(ModelRc::from(model));
            ui.set_playlist_has_more(page.next_page_token.is_some());
            ui.set_playlist_state(PageState {
                loading: false,
                error: "".into(),
            });
            queue_thumbnails(
                app,
                ThumbTarget::Videos(ListKind::PlaylistVideos),
                thumb_urls,
            );
        }
        Err(e) => {
            ui.set_playlist_state(PageState {
                loading: false,
                error: "Something went wrong.".into(),
            });
            if matches!(e, ultratube_core::Error::SessionExpired) {
                handle_session_expired(app);
            } else {
                set_status(&ui, &format!("Playlist videos failed: {e}"));
            }
        }
    }
}
