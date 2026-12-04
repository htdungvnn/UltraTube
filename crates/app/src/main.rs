use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::Cell;
use ultratube_core::config::{Config, PerformanceMode};
use ultratube_core::models::{Category, Video, format_duration, validate_video_id};
use ultratube_core::recommend::{
    FeedbackSignals, Profile as RecProfile, RankOptions, WatchSignals, personalize,
};
use ultratube_discovery::client::Client;
use ultratube_discovery::sponsorblock::SkipController;
use ultratube_discovery::{
    ExploreParams, SearchParams, SkipMode, SponsorBlockClient, explore, search,
};
use ultratube_playback::engine::PlayerCommand;
#[cfg(feature = "native-playback")]
use ultratube_playback::engine::{PlaybackState, PlayerEvent};
use ultratube_resolver::{
    LocalResolver, MediaSource, ResolveError, ResolvedSource, SourceResolver, YtDlpResolver,
};
use ultratube_storage::Database;
use ultratube_storage::cache::{BoundedDiskCache, cache_key};
use ultratube_storage::preferences;

#[cfg(feature = "native-playback")]
use ultratube_playback::engine::stats_label;
#[cfg(feature = "native-playback")]
use ultratube_playback::mpv::MpvEngine;

slint::include_modules!();

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum ListKind {
    Home,
    Search,
    History,
    Favorites,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
    static HOME_MODEL: RefCell<Option<Rc<VecModel<VideoItem>>>> = const { RefCell::new(None) };
    static SEARCH_MODEL: RefCell<Option<Rc<VecModel<VideoItem>>>> = const { RefCell::new(None) };
    static HISTORY_MODEL: RefCell<Option<Rc<VecModel<VideoItem>>>> = const { RefCell::new(None) };
    static FAVORITES_MODEL: RefCell<Option<Rc<VecModel<VideoItem>>>> = const { RefCell::new(None) };
}

fn model_slot(
    kind: ListKind,
) -> &'static std::thread::LocalKey<RefCell<Option<Rc<VecModel<VideoItem>>>>> {
    match kind {
        ListKind::Home => &HOME_MODEL,
        ListKind::Search => &SEARCH_MODEL,
        ListKind::History => &HISTORY_MODEL,
        ListKind::Favorites => &FAVORITES_MODEL,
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
    #[cfg(feature = "native-playback")]
    engine: Option<MpvEngine>,
}

impl PlayerCore {
    fn new() -> Self {
        Self {
            resolve_cancel: None,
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
    favorites: RefCell<HashSet<String>>,
    search_text: RefCell<String>,
    search_cancel: RefCell<Option<tokio::sync::oneshot::Sender<()>>>,
    debounce_timer: slint::Timer,
    diagnostics_timer: slint::Timer,
    mode: RefCell<PerformanceMode>,
    player: RefCell<PlayerCore>,
    current_video: RefCell<Option<Video>>,
    page_before_player: RefCell<Page>,
    home_source: RefCell<Vec<Video>>,
    home_trending: Cell<bool>,
    personalization: Cell<bool>,
    history_enabled: Cell<bool>,
    search_history_enabled: Cell<bool>,
    sponsorblock: Arc<SponsorBlockClient>,
    sponsorblock_enabled: Cell<bool>,
    sponsorblock_mode: Cell<SkipMode>,
    skip_controller: RefCell<Option<SkipController>>,
    skip_target: Cell<f64>,
    pending_position: Cell<f64>,
}

fn to_ui_item(v: &Video, favorite: bool) -> VideoItem {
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
        favorite,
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

fn set_favorite_flag(kind: ListKind, video_id: &str, fav: bool) {
    model_slot(kind).with(|slot| {
        if let Some(model) = slot.borrow().as_ref() {
            for i in 0..model.row_count() {
                if let Some(mut item) = model.row_data(i)
                    && item.video_id.as_str() == video_id
                {
                    item.favorite = fav;
                    model.set_row_data(i, item);
                }
            }
        }
    });
}

fn set_status(ui: &AppWindow, text: &str) {
    ui.set_status_text(text.into());
}

fn update_quota_text(ui: &AppWindow, client: &Client) {
    let used = client.quota().used_today();
    let limit = client.quota().limit();
    ui.set_quota_text(format!("API quota today: {used} / {limit} units").into());
}

fn thumbnail_urls(videos: &[Video]) -> Vec<(usize, String)> {
    videos
        .iter()
        .enumerate()
        .filter_map(|(idx, v)| v.thumbnail_url.clone().map(|url| (idx, url)))
        .collect()
}

fn queue_thumbnails(app: &App, kind: ListKind, urls: Vec<(usize, String)>) {
    if urls.is_empty() {
        return;
    }
    let sem = Arc::new(tokio::sync::Semaphore::new(
        app.config.thumbnail_concurrency,
    ));
    for (idx, url) in urls {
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
                model_slot(kind).with(|slot| {
                    if let Some(model) = slot.borrow().as_ref()
                        && let Some(mut item) = model.row_data(idx)
                        && let Some(path) = &path
                    {
                        match slint::Image::load_from_path(path) {
                            Ok(image) => {
                                item.thumbnail = image;
                                model.set_row_data(idx, item);
                            }
                            Err(e) => {
                                tracing::debug!(error = %e, "thumbnail decode failed")
                            }
                        }
                    }
                });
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
    let cache = Arc::new(BoundedDiskCache::open(
        config.cache_dir.join("thumbnails"),
        config.thumbnail_cache_bytes,
    )?);
    let stored_key = db.settings_get("api_key")?;
    let stored_region = db.settings_get("region_code")?;
    let ytdlp_enabled = db
        .settings_get("ytdlp_enabled")?
        .map(|value| value != "0")
        .unwrap_or(true);
    let mode = db
        .settings_get("performance_mode")?
        .and_then(|key| PerformanceMode::parse(&key))
        .unwrap_or_default();
    let personalization_enabled = db
        .settings_get("personalization_enabled")?
        .map(|value| value != "0")
        .unwrap_or(true);
    let history_enabled = db
        .settings_get("history_enabled")?
        .map(|value| value != "0")
        .unwrap_or(true);
    let search_history_enabled = db
        .settings_get("search_history_enabled")?
        .map(|value| value != "0")
        .unwrap_or(true);
    let sponsorblock_enabled = db
        .settings_get("sponsorblock_enabled")?
        .map(|value| value != "0")
        .unwrap_or(true);
    let sponsorblock_mode = db
        .settings_get("sponsorblock_skip_mode")?
        .and_then(|key| SkipMode::parse(&key))
        .unwrap_or_default();
    let sponsorblock_categories: Vec<String> = db
        .settings_get("sponsorblock_categories")?
        .map(|value| {
            value
                .split(',')
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_else(|| {
            ultratube_discovery::sponsorblock::DEFAULT_CATEGORIES
                .iter()
                .map(|c| c.to_string())
                .collect()
        });
    let sponsorblock = Arc::new(SponsorBlockClient::new(
        config.http_timeout,
        sponsorblock_categories,
    )?);
    let region = stored_region
        .filter(|r| r.len() == 2 && r.chars().all(|c| c.is_ascii_alphabetic()))
        .unwrap_or_else(|| config.region_code.clone());
    let api_key = config.api_key.clone().or(stored_key);
    let client = Client::new(api_key, config.http_timeout, config.quota_limit)?;
    let favorite_ids: HashSet<String> = db.favorite_ids()?;
    let ytdlp = Arc::new(YtDlpResolver::new());
    ytdlp.set_enabled(ytdlp_enabled);
    cache.set_max_bytes(mode.budgets().thumbnail_cache_bytes);

    let ui = AppWindow::new()?;
    ui.set_playback_backend_text(ultratube_platform::playback_backend_name().into());
    ui.set_playback_status_text(ultratube_platform::surface_integration_status().into());
    ui.set_ytdlp_enabled(ytdlp_enabled);
    ui.set_ytdlp_status_text("yt-dlp: not checked yet (probed on demand)".into());
    ui.set_performance_mode_index(mode.index() as i32);
    ui.set_diagnostics_text("Diagnostics are disabled.".into());
    ui.set_personalization_enabled(personalization_enabled);
    ui.set_history_enabled(history_enabled);
    ui.set_search_history_enabled(search_history_enabled);
    ui.set_sponsorblock_enabled(sponsorblock_enabled);
    ui.set_sponsorblock_mode_index(sponsorblock_mode.index() as i32);
    ui.set_region_code(region.clone().into());
    ui.set_player_volume(1.0);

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
        favorites: RefCell::new(favorite_ids),
        search_text: RefCell::new(String::new()),
        search_cancel: RefCell::new(None),
        debounce_timer: slint::Timer::default(),
        diagnostics_timer: slint::Timer::default(),
        mode: RefCell::new(mode),
        player: RefCell::new(PlayerCore::new()),
        current_video: RefCell::new(None),
        page_before_player: RefCell::new(Page::Home),
        home_source: RefCell::new(Vec::new()),
        home_trending: Cell::new(false),
        personalization: Cell::new(personalization_enabled),
        history_enabled: Cell::new(history_enabled),
        search_history_enabled: Cell::new(search_history_enabled),
        sponsorblock,
        sponsorblock_enabled: Cell::new(sponsorblock_enabled),
        sponsorblock_mode: Cell::new(sponsorblock_mode),
        skip_controller: RefCell::new(None),
        skip_target: Cell::new(0.0),
        pending_position: Cell::new(0.0),
    });
    APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));

    wire_navigation(&app);
    wire_home(&app);
    wire_search(&app);
    wire_local_lists(&app);
    wire_player(&app);
    wire_settings(&app, &ui);

    if app.client.has_api_key() {
        refresh_categories(&app);
        refresh_home(&app, false);
    } else {
        set_status(
            &ui,
            "Set your YouTube Data API key in Settings to load videos.",
        );
    }
    update_quota_text(&ui, &app.client);

    ui.run()?;
    Ok(())
}

fn wire_navigation(app: &Rc<App>) {
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_navigate(move |page| {
                if page != Page::Player && app.current_video.borrow().is_some() {
                    playback_stop(&app);
                    *app.current_video.borrow_mut() = None;
                }
                match page {
                    Page::History => refresh_history(&app),
                    Page::Favorites => refresh_favorites(&app),
                    Page::Settings => {
                        probe_ytdlp_status(&app);
                        if app
                            .ui
                            .upgrade()
                            .map(|ui| ui.get_diagnostics_enabled())
                            .unwrap_or(false)
                        {
                            start_diagnostics(&app);
                        } else {
                            app.diagnostics_timer.stop();
                        }
                    }
                    Page::Home => {
                        app.diagnostics_timer.stop();
                        let empty = existing_model(ListKind::Home)
                            .map(|m| m.row_count() == 0)
                            .unwrap_or(true);
                        if empty && app.client.has_api_key() {
                            refresh_home(&app, false);
                        }
                    }
                    _ => {
                        app.diagnostics_timer.stop();
                    }
                }
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_current_page(page);
                }
            });
    }
}

fn wire_home(app: &Rc<App>) {
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_refresh_home(move || refresh_home(&app, false));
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
                    refresh_home(&app, false);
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
            .on_home_mode_changed(move |index| {
                app.home_trending.set(index == 1);
                render_home(&app);
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_not_interested(move |item| {
                let video = video_from_item(&item);
                let video_id = video.id.clone();
                let db = app.db.clone();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        db.record_feedback(&video_id, preferences::FEEDBACK_NOT_INTERESTED)
                    })
                    .await;
                });
                app.home_source.borrow_mut().retain(|v| v.id != video.id);
                render_home(&app);
                if let Some(ui) = app.ui.upgrade() {
                    set_status(&ui, "Marked as not interested.");
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_hide_channel(move |item| {
                let video = video_from_item(&item);
                let channel = video.channel_id.clone();
                let video_id = video.id.clone();
                let channel_for_task = channel.clone();
                let db = app.db.clone();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let _ = tokio::task::spawn_blocking(move || -> ultratube_core::Result<()> {
                        db.record_feedback(&video_id, preferences::FEEDBACK_HIDE_CHANNEL)?;
                        if !channel_for_task.is_empty() {
                            db.channel_set_hidden(&channel_for_task, true)?;
                        }
                        Ok(())
                    })
                    .await;
                });
                app.home_source
                    .borrow_mut()
                    .retain(|v| v.channel_id != channel);
                render_home(&app);
                if let Some(ui) = app.ui.upgrade() {
                    set_status(&ui, "Channel hidden from Explore.");
                }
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

fn refresh_home(app: &Rc<App>, _keep_scroll: bool) {
    refresh_home_with_token(app, None, false);
}

fn refresh_home_with_token(app: &Rc<App>, token: Option<String>, append: bool) {
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_home_state(PageState {
        loading: true,
        error: "".into(),
    });
    if !append {
        ui.set_home_has_more(false);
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
            ui.set_home_has_more(page.next_page_token.is_some());
            render_home(app);
            update_quota_text(&ui, &app.client);
        }
        Err(e) => {
            ui.set_home_state(PageState {
                loading: false,
                error: e.to_string().into(),
            });
            update_quota_text(&ui, &app.client);
        }
    }
}

fn render_home(app: &App) {
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_home_state(PageState {
        loading: true,
        error: "".into(),
    });
    let videos = app.home_source.borrow().clone();
    let favorite_ids = app.favorites.borrow().clone();
    let trending = app.home_trending.get();
    let personalization = app.personalization.get();
    let db = app.db.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let ranked = tokio::task::spawn_blocking(move || {
            rank_home(&db, videos, favorite_ids, trending, personalization)
        })
        .await
        .unwrap_or_else(|e| Err(ultratube_core::Error::Storage(e.to_string())));
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| render_home_done(app, ranked));
        });
    });
}

fn rank_home(
    db: &Database,
    videos: Vec<Video>,
    favorite_ids: HashSet<String>,
    trending: bool,
    personalization: bool,
) -> ultratube_core::Result<Vec<Video>> {
    if trending || !personalization {
        return Ok(videos);
    }
    let stored = db.preference_profile()?;
    let profile = RecProfile {
        topic_weights: stored.topic_weights.clone(),
        channel_weights: stored.channel_weights.clone(),
        hidden_channels: stored.hidden_channels.clone(),
        disliked_topics: stored.disliked_topics.clone(),
    };
    if !profile.has_signal() {
        return Ok(videos);
    }
    let history = db.history_list(50, 0)?;
    let history_videos: Vec<Video> = history
        .iter()
        .map(|e| Video {
            id: e.video_id.clone(),
            ..Default::default()
        })
        .collect();
    let signals = WatchSignals::from_history(&history_videos);
    let mut positive = db.feedback_video_ids(preferences::FEEDBACK_FAVORITE, 100)?;
    positive.extend(favorite_ids);
    let feedback = FeedbackSignals {
        positive,
        negative: db.feedback_video_ids(preferences::FEEDBACK_NOT_INTERESTED, 200)?,
    };
    let dismissed = db.feedback_video_ids(preferences::FEEDBACK_NOT_INTERESTED, 200)?;
    let options = RankOptions {
        max_per_channel: 3,
        discovery_ratio: 0.10,
        now_unix: now_unix(),
    };
    Ok(personalize(
        videos, &profile, &signals, &feedback, &dismissed, &options,
    ))
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn render_home_done(app: &App, ranked: ultratube_core::Result<Vec<Video>>) {
    let Some(ui) = app.ui.upgrade() else { return };
    match ranked {
        Ok(videos) => {
            let thumb_urls = thumbnail_urls(&videos);
            let items: Vec<VideoItem> = videos
                .iter()
                .map(|v| to_ui_item(v, app.favorites.borrow().contains(&v.id)))
                .collect();
            let model = set_model(ListKind::Home, items);
            ui.set_home_videos(ModelRc::from(model));
            ui.set_home_state(PageState {
                loading: false,
                error: "".into(),
            });
            queue_thumbnails(app, ListKind::Home, thumb_urls);
        }
        Err(e) => {
            ui.set_home_state(PageState {
                loading: false,
                error: e.to_string().into(),
            });
        }
    }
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
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_toggle_favorite(move |item| toggle_favorite(&app, &item));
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
    *app.search_cancel.borrow_mut() = Some(cancel_tx);
    let client = app.client.clone();
    let region = app.region.borrow().clone();
    let rt = app.rt.clone();
    if app.search_history_enabled.get() {
        let db = app.db.clone();
        let query_for_history = query.clone();
        rt.spawn(async move {
            let _ =
                tokio::task::spawn_blocking(move || db.search_history_record(&query_for_history))
                    .await;
        });
    }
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
            let items: Vec<VideoItem> = page
                .items
                .iter()
                .map(|v| to_ui_item(v, app.favorites.borrow().contains(&v.id)))
                .collect();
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
                    0
                }
            };
            let urls = if offset > 0 {
                thumb_urls
                    .into_iter()
                    .map(|(i, u)| (i + offset, u))
                    .collect()
            } else {
                thumb_urls
            };
            queue_thumbnails(app, ListKind::Search, urls);
            ui.set_search_state(PageState {
                loading: false,
                error: "".into(),
            });
            ui.set_search_has_more(page.next_page_token.is_some());
            update_quota_text(&ui, &app.client);
        }
        Err(e) => {
            ui.set_search_state(PageState {
                loading: false,
                error: e.to_string().into(),
            });
            update_quota_text(&ui, &app.client);
        }
    }
}

fn wire_local_lists(app: &Rc<App>) {
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_remove_history(move |item| {
                let id = item.video_id.to_string();
                let db = app.db.clone();
                let rt = app.rt.clone();
                rt.spawn(async move {
                    let _ = tokio::task::spawn_blocking(move || db.history_remove(&id)).await;
                });
                model_slot(ListKind::History).with(|slot| {
                    if let Some(model) = slot.borrow().as_ref() {
                        for i in 0..model.row_count() {
                            if let Some(entry) = model.row_data(i)
                                && entry.video_id == item.video_id
                            {
                                model.remove(i);
                                break;
                            }
                        }
                    }
                });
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
                    let _ = tokio::task::spawn_blocking(move || db.history_clear()).await;
                });
                let model = set_model(ListKind::History, Vec::new());
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_history_videos(ModelRc::from(model));
                    set_status(&ui, "Watch history cleared.");
                }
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
                    let _ = tokio::task::spawn_blocking(move || db.favorites_clear()).await;
                });
                app.favorites.borrow_mut().clear();
                let model = set_model(ListKind::Favorites, Vec::new());
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_favorites_videos(ModelRc::from(model));
                    set_status(&ui, "Favorites cleared.");
                }
            });
    }
}

fn refresh_history(app: &Rc<App>) {
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_history_state(PageState {
        loading: true,
        error: "".into(),
    });
    let db = app.db.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let entries = tokio::task::spawn_blocking(move || db.history_list(200, 0))
            .await
            .unwrap_or_else(|e| Err(ultratube_core::Error::Storage(e.to_string())));
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| finish_history(app, entries));
        });
    });
}

fn finish_history(
    app: &App,
    entries: ultratube_core::Result<Vec<ultratube_storage::history::HistoryEntry>>,
) {
    let Some(ui) = app.ui.upgrade() else { return };
    match entries {
        Ok(entries) => {
            let favorites = app.favorites.borrow();
            let items: Vec<VideoItem> = entries
                .iter()
                .map(|e| {
                    let mut item = VideoItem {
                        video_id: e.video_id.clone().into(),
                        title: e.title.clone().into(),
                        channel: e.channel_title.clone().into(),
                        duration: e
                            .duration_secs
                            .map(format_duration)
                            .unwrap_or_default()
                            .into(),
                        duration_secs: e
                            .duration_secs
                            .map(|d| d.min(i32::MAX as u64) as i32)
                            .unwrap_or(0),
                        published: String::new().into(),
                        thumbnail_url: e.thumbnail_url.clone().unwrap_or_default().into(),
                        thumbnail: slint::Image::default(),
                        favorite: favorites.contains(&e.video_id),
                    };
                    if e.position_secs > 0 {
                        item.published = format!(
                            "Watched · resume at {}",
                            format_duration(e.position_secs.max(0) as u64)
                        )
                        .into();
                    }
                    item
                })
                .collect();
            let urls: Vec<(usize, String)> = entries
                .iter()
                .enumerate()
                .filter_map(|(idx, e)| e.thumbnail_url.clone().map(|url| (idx, url)))
                .collect();
            drop(favorites);
            let model = set_model(ListKind::History, items);
            ui.set_history_videos(ModelRc::from(model));
            ui.set_history_state(PageState {
                loading: false,
                error: "".into(),
            });
            queue_thumbnails(app, ListKind::History, urls);
        }
        Err(e) => {
            ui.set_history_state(PageState {
                loading: false,
                error: e.to_string().into(),
            });
        }
    }
}

fn refresh_favorites(app: &Rc<App>) {
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_favorites_state(PageState {
        loading: true,
        error: "".into(),
    });
    let db = app.db.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let entries = tokio::task::spawn_blocking(move || db.favorites_list(200, 0))
            .await
            .unwrap_or_else(|e| Err(ultratube_core::Error::Storage(e.to_string())));
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| finish_favorites(app, entries));
        });
    });
}

fn finish_favorites(
    app: &App,
    entries: ultratube_core::Result<Vec<ultratube_storage::favorites::FavoriteEntry>>,
) {
    let Some(ui) = app.ui.upgrade() else { return };
    match entries {
        Ok(entries) => {
            let items: Vec<VideoItem> = entries
                .iter()
                .map(|e| VideoItem {
                    video_id: e.video_id.clone().into(),
                    title: e.title.clone().into(),
                    channel: e.channel_title.clone().into(),
                    duration: e
                        .duration_secs
                        .map(format_duration)
                        .unwrap_or_default()
                        .into(),
                    duration_secs: e
                        .duration_secs
                        .map(|d| d.min(i32::MAX as u64) as i32)
                        .unwrap_or(0),
                    published: String::new().into(),
                    thumbnail_url: e.thumbnail_url.clone().unwrap_or_default().into(),
                    thumbnail: slint::Image::default(),
                    favorite: true,
                })
                .collect();
            let urls: Vec<(usize, String)> = entries
                .iter()
                .enumerate()
                .filter_map(|(idx, e)| e.thumbnail_url.clone().map(|url| (idx, url)))
                .collect();
            let model = set_model(ListKind::Favorites, items);
            ui.set_favorites_videos(ModelRc::from(model));
            ui.set_favorites_state(PageState {
                loading: false,
                error: "".into(),
            });
            queue_thumbnails(app, ListKind::Favorites, urls);
        }
        Err(e) => {
            ui.set_favorites_state(PageState {
                loading: false,
                error: e.to_string().into(),
            });
        }
    }
}

fn toggle_favorite(app: &Rc<App>, item: &VideoItem) -> bool {
    let video = video_from_item(item);
    if video.id.is_empty() {
        return false;
    }
    let now_fav = {
        let mut favs = app.favorites.borrow_mut();
        if favs.contains(&video.id) {
            favs.remove(&video.id);
            false
        } else {
            favs.insert(video.id.clone());
            true
        }
    };
    let db = app.db.clone();
    let rt = app.rt.clone();
    let video_clone = video.clone();
    rt.spawn(async move {
        let result = tokio::task::spawn_blocking(move || {
            if now_fav {
                db.favorites_add(&ultratube_storage::favorites::FavoriteEntry::from(
                    &video_clone,
                ))
            } else {
                db.favorites_remove(&video_clone.id).map(|_| ())
            }
        })
        .await;
        if let Err(e) =
            result.unwrap_or_else(|e| Err(ultratube_core::Error::Storage(e.to_string())))
        {
            tracing::warn!(error = %e, "favorite persistence failed");
        }
    });
    for kind in [
        ListKind::Home,
        ListKind::Search,
        ListKind::History,
        ListKind::Favorites,
    ] {
        set_favorite_flag(kind, &video.id, now_fav);
    }
    if let Some(ui) = app.ui.upgrade() {
        let is_current = app
            .current_video
            .borrow()
            .as_ref()
            .map(|v| v.id == video.id)
            .unwrap_or(false);
        if is_current {
            ui.set_player_favorite(now_fav);
        }
    }
    now_fav
}

fn wire_player(app: &Rc<App>) {
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_player_back(move || {
                let back = *app.page_before_player.borrow();
                if let Some(ui) = app.ui.upgrade() {
                    flush_watch_progress(&app, &ui, false);
                }
                playback_stop(&app);
                *app.current_video.borrow_mut() = None;
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_current_page(back);
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_play_pause(move || {
                let playing = !app
                    .ui
                    .upgrade()
                    .map(|ui| ui.get_player_playing())
                    .unwrap_or(false);
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_player_playing(playing);
                }
                player_command(
                    &app,
                    if playing {
                        PlayerCommand::Play
                    } else {
                        PlayerCommand::Pause
                    },
                );
            });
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
                    set_status(
                        &ui,
                        "Fullscreen is handled by the native player surface (target-platform builds).",
                    );
                }
                tracing::debug!("player command fullscreen");
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_player_toggle_favorite(move || {
                let item = {
                    let video = app.current_video.borrow();
                    let Some(video) = video.as_ref() else { return };
                    let favs = app.favorites.borrow();
                    VideoItem {
                        video_id: video.id.clone().into(),
                        title: video.title.clone().into(),
                        channel: video.channel_title.clone().into(),
                        duration: video
                            .duration_secs
                            .map(format_duration)
                            .unwrap_or_default()
                            .into(),
                        duration_secs: video
                            .duration_secs
                            .map(|d| d.min(i32::MAX as u64) as i32)
                            .unwrap_or(0),
                        published: String::new().into(),
                        thumbnail_url: video.thumbnail_url.clone().unwrap_or_default().into(),
                        thumbnail: slint::Image::default(),
                        favorite: favs.contains(&video.id),
                    }
                };
                toggle_favorite(&app, &item);
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_skip_segment(move || {
                let target = app.skip_target.get();
                if target > 0.0 {
                    player_command(&app, PlayerCommand::SeekSeconds(target));
                    if let Some(ui) = app.ui.upgrade() {
                        ui.set_player_skip_available(false);
                    }
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_open_local_file(move || {
                let Some(ui) = app.ui.upgrade() else { return };
                let path = ui.get_player_open_path().trim().to_string();
                if path.is_empty() {
                    set_status(&ui, "Enter a local file path first.");
                    return;
                }
                prepare_for_direct_source(&app, "Opening local file…");
                playback_start(&app, MediaSource::LocalFile(path.into()));
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_open_authorized_url(move || {
                let Some(ui) = app.ui.upgrade() else { return };
                let url = ui.get_player_open_url().trim().to_string();
                if url.is_empty() {
                    set_status(&ui, "Enter a direct media URL first.");
                    return;
                }
                prepare_for_direct_source(&app, "Opening direct stream…");
                playback_start(&app, MediaSource::AuthorizedUrl(url));
            });
    }
}

fn prepare_for_direct_source(app: &App, label: &str) {
    *app.page_before_player.borrow_mut() = Page::Player;
    if let Some(ui) = app.ui.upgrade() {
        ui.set_current_page(Page::Player);
        ui.set_player_state_text(label.into());
        ui.set_player_title("Local / direct source".into());
        ui.set_player_channel("".into());
        ui.set_player_playing(false);
    }
    *app.current_video.borrow_mut() = None;
}

fn open_video(app: &Rc<App>, item: &VideoItem) {
    let Some(ui) = app.ui.upgrade() else { return };
    let video = video_from_item(item);
    let is_youtube = !video.id.is_empty() && validate_video_id(&video.id);
    if video.id.is_empty() {
        set_status(&ui, "Invalid video id.");
        return;
    }
    if ui.get_current_page() != Page::Player {
        *app.page_before_player.borrow_mut() = ui.get_current_page();
    }

    *app.current_video.borrow_mut() = Some(video.clone());
    ui.set_player_title(item.title.clone());
    ui.set_player_channel(item.channel.clone());
    ui.set_player_favorite(app.favorites.borrow().contains(&video.id));
    ui.set_current_page(Page::Player);

    if is_youtube {
        playback_start(app, MediaSource::YouTubeVideoId(video.id.clone()));
    } else {
        ui.set_player_state_text("Invalid video id.".into());
    }

    if app.personalization.get() {
        let db = app.db.clone();
        let rt = app.rt.clone();
        let channel = video.channel_id.clone();
        let video_id = video.id.clone();
        let category = video.category_id.clone();
        rt.spawn(async move {
            let _ = tokio::task::spawn_blocking(move || -> ultratube_core::Result<()> {
                if !channel.is_empty() {
                    let _ = db.channel_weight_add(&channel, 0.1);
                }
                if let Some(category) = category {
                    let _ = db.topic_weight_add(&category, 0.2);
                }
                let _ = db.record_feedback(&video_id, preferences::FEEDBACK_WATCHED);
                Ok(())
            })
            .await;
        });
    }

    *app.skip_controller.borrow_mut() = None;
    app.skip_target.set(0.0);
    if let Some(ui) = app.ui.upgrade() {
        ui.set_player_skip_available(false);
        ui.set_player_skip_label("".into());
    }
    if is_youtube && app.sponsorblock_enabled.get() {
        let sponsorblock = app.sponsorblock.clone();
        let video_id = video.id.clone();
        let rt = app.rt.clone();
        rt.spawn(async move {
            let result = sponsorblock.segments(&video_id).await;
            let _ = slint::invoke_from_event_loop(move || {
                with_app(|app| match result {
                    Ok(segments) if !segments.is_empty() => {
                        *app.skip_controller.borrow_mut() =
                            Some(SkipController::new(segments, &[]));
                    }
                    _ => {
                        *app.skip_controller.borrow_mut() = None;
                    }
                });
            });
        });
    }

    if app.history_enabled.get() {
        let entry = ultratube_storage::history::HistoryEntry::from(&video);
        let db = app.db.clone();
        let rt = app.rt.clone();
        rt.spawn(async move {
            let result = tokio::task::spawn_blocking(move || db.history_upsert(&entry)).await;
            if let Err(e) =
                result.unwrap_or_else(|e| Err(ultratube_core::Error::Storage(e.to_string())))
            {
                tracing::warn!(error = %e, "history write failed");
            }
        });
    }
}

fn playback_start(app: &Rc<App>, source: MediaSource) {
    playback_stop(app);
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_player_state_text("Resolving…".into());
    ui.set_player_playing(false);
    ui.set_player_position(0.0);
    ui.set_player_duration(0.0);
    ui.set_player_position_text("0:00".into());
    ui.set_player_duration_text("".into());
    ui.set_player_decode_text("".into());
    ui.set_player_stats_text("".into());
    let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel::<()>();
    app.player.borrow_mut().resolve_cancel = Some(cancel_tx);
    let ytdlp = app.ytdlp.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let result = match source {
            MediaSource::YouTubeVideoId(_) => ytdlp.resolve(source, cancel_rx).await,
            other => LocalResolver.resolve(other, cancel_rx).await,
        };
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| playback_resolved(app, result));
        });
    });
}

fn playback_resolved(app: &App, result: std::result::Result<ResolvedSource, ResolveError>) {
    let Some(ui) = app.ui.upgrade() else { return };
    match result {
        Ok(source) => {
            ui.set_player_state_text("Buffering…".into());
            #[cfg(feature = "native-playback")]
            match ensure_engine(app).and_then(|()| load_source(app, &source)) {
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
        Err(e) => {
            ui.set_player_state_text(resolve_error_label(&e).into());
            ui.set_player_playing(false);
        }
    }
}

#[cfg(feature = "native-playback")]
fn load_source(app: &App, source: &ResolvedSource) -> ultratube_core::Result<()> {
    let mut player = app.player.borrow_mut();
    match player.engine.as_mut() {
        Some(engine) => engine.load(source),
        None => Err(ultratube_core::Error::Playback(
            "player engine unavailable".into(),
        )),
    }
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
    app.player.borrow_mut().resolve_cancel.take();
    #[cfg(feature = "native-playback")]
    if let Some(mut engine) = app.player.borrow_mut().engine.take() {
        engine.shutdown();
    }
    if let Some(ui) = app.ui.upgrade() {
        ui.set_player_playing(false);
        ui.set_player_state_text("Stopped".into());
        ui.set_player_decode_text("".into());
    }
}

#[cfg(feature = "native-playback")]
fn apply_player_event(app: &App, event: PlayerEvent) {
    let Some(ui) = app.ui.upgrade() else { return };
    match event {
        PlayerEvent::StateChanged(state) => {
            let (label, playing) = match &state {
                PlaybackState::Idle => ("Idle".to_string(), false),
                PlaybackState::Resolving => ("Resolving…".to_string(), false),
                PlaybackState::Buffering => ("Buffering…".to_string(), false),
                PlaybackState::Playing => ("Playing".to_string(), true),
                PlaybackState::Paused => ("Paused".to_string(), false),
                PlaybackState::Ended => ("Ended".to_string(), false),
                PlaybackState::Failed(msg) => (format!("Playback failed: {msg}"), false),
            };
            ui.set_player_state_text(label.into());
            ui.set_player_playing(playing);
            if state == PlaybackState::Ended {
                flush_watch_progress(app, &ui, true);
            }
        }
        PlayerEvent::PositionChanged(position) => {
            ui.set_player_position(position as f32);
            ui.set_player_position_text(format_duration(position.max(0.0) as u64).into());
            app.pending_position.set(position);
            apply_sponsorblock(app, &ui, position);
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

#[cfg(feature = "native-playback")]
fn apply_sponsorblock(app: &App, ui: &AppWindow, position: f64) {
    let _ = ui;
    let controller = app.skip_controller.borrow();
    let Some(controller) = controller.as_ref() else {
        return;
    };
    match app.sponsorblock_mode.get() {
        SkipMode::Disabled => {}
        SkipMode::Manual => {
            let inside = controller.segment_at(position).is_some();
            let upcoming = controller.upcoming_within(position, 5.0).is_some();
            if let Some(segment) = controller.segment_at(position) {
                app.skip_target.set(segment.end_secs);
            } else if let Some(segment) = controller.upcoming_within(position, 5.0) {
                app.skip_target.set(segment.end_secs);
            }
            ui.set_player_skip_available(inside || upcoming);
        }
        SkipMode::Automatic => {
            if let Some(end) = controller.next_action(position) {
                ui.set_player_skip_available(false);
                app.skip_target.set(0.0);
                player_command(app, PlayerCommand::SeekSeconds(end + 0.05));
                if let Some(ui) = app.ui.upgrade() {
                    set_status(&ui, "Skipped a reported segment.");
                }
            }
        }
    }
}

fn flush_watch_progress(app: &App, ui: &AppWindow, completed: bool) {
    if !app.history_enabled.get() {
        return;
    }
    let Some(video) = app.current_video.borrow().clone() else {
        return;
    };
    let position = app.pending_position.get();
    let duration = ui.get_player_position().max(ui.get_player_duration()) as f64;
    let total = if duration > 0.0 {
        duration
    } else {
        video.duration_secs.unwrap_or(0) as f64
    };
    let completion = if total > 0.0 {
        (position / total).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let mut entry = ultratube_storage::history::HistoryEntry::from(&video);
    entry.position_secs = position.max(0.0) as i64;
    if completed {
        entry.position_secs = 0;
    }
    let db = app.db.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let _ =
            tokio::task::spawn_blocking(move || db.history_upsert_completion(&entry, completion))
                .await;
    });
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

fn probe_ytdlp_status(app: &Rc<App>) {
    let ytdlp = app.ytdlp.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let result = ytdlp.available().await;
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|app| {
                let Some(ui) = app.ui.upgrade() else { return };
                let text = match result {
                    Ok(version) => format!("yt-dlp: available (version {version})"),
                    Err(e) => format!("yt-dlp: {e}"),
                };
                ui.set_ytdlp_status_text(text.into());
            });
        });
    });
}

fn start_diagnostics(app: &Rc<App>) {
    sample_diagnostics(app);
    let timer_receiver = Rc::clone(app);
    let sampler = Rc::clone(app);
    timer_receiver.diagnostics_timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(5),
        move || {
            sample_diagnostics(&sampler);
        },
    );
}

fn sample_diagnostics(app: &App) {
    let Some(ui) = app.ui.upgrade() else { return };
    match ultratube_platform::resident_memory_bytes() {
        Some(bytes) => ui.set_diagnostics_text(
            format!(
                "App RSS: {:.1} MB (sampled every 5 s)",
                bytes as f64 / 1_048_576.0
            )
            .into(),
        ),
        None => ui.set_diagnostics_text(
            "App RSS: unavailable on this platform (no estimated values are shown)".into(),
        ),
    }
}

fn wire_settings(app: &Rc<App>, ui: &AppWindow) {
    if let Ok(Some(key)) = app.db.settings_get("api_key")
        && app.config.api_key.is_none()
    {
        ui.set_settings_api_key(key.into());
    }
    ui.set_settings_region(app.region.borrow().clone().into());
    let diagnostics_enabled = app
        .db
        .settings_get("diagnostics_enabled")
        .ok()
        .flatten()
        .map(|value| value != "0")
        .unwrap_or(false);
    ui.set_diagnostics_enabled(diagnostics_enabled);

    {
        let app = Rc::clone(app);
        ui.on_save_api_key(move |key| {
            let key = key.trim().to_string();
            let db = app.db.clone();
            let client = app.client.clone();
            let rt = app.rt.clone();
            if key.is_empty() {
                client.set_api_key(None);
                rt.spawn(async move {
                    let _ =
                        tokio::task::spawn_blocking(move || db.settings_delete("api_key")).await;
                });
                if let Some(ui) = app.ui.upgrade() {
                    set_status(&ui, "API key cleared.");
                }
            } else {
                client.set_api_key(Some(key.clone()));
                rt.spawn(async move {
                    let _ =
                        tokio::task::spawn_blocking(move || db.settings_set("api_key", &key)).await;
                });
                if let Some(ui) = app.ui.upgrade() {
                    set_status(&ui, "API key saved. Loading Explore…");
                }
                refresh_categories(&app);
                refresh_home(&app, false);
            }
        });
    }

    {
        let app = Rc::clone(app);
        ui.on_save_region(move |region| {
            let region = region.trim().to_uppercase();
            if region.len() != 2 || !region.chars().all(|c| c.is_ascii_alphabetic()) {
                if let Some(ui) = app.ui.upgrade() {
                    set_status(&ui, "Region must be a 2-letter ISO code, e.g. US, VN, DE.");
                }
                return;
            }
            *app.region.borrow_mut() = region.clone();
            if let Some(ui) = app.ui.upgrade() {
                ui.set_region_code(region.clone().into());
                set_status(&ui, &format!("Region set to {region}."));
            }
            let db = app.db.clone();
            let rt = app.rt.clone();
            let stored = region.clone();
            rt.spawn(async move {
                let _ =
                    tokio::task::spawn_blocking(move || db.settings_set("region_code", &stored))
                        .await;
            });
            if app.client.has_api_key() {
                refresh_categories(&app);
                refresh_home(&app, false);
            }
        });
    }

    {
        let app = Rc::clone(app);
        ui.on_clear_cache(move || {
            let cache = app.cache.clone();
            let rt = app.rt.clone();
            rt.spawn(async move {
                let freed = tokio::task::spawn_blocking(move || cache.clear())
                    .await
                    .unwrap_or_else(|e| Err(ultratube_core::Error::Storage(e.to_string())));
                let _ = slint::invoke_from_event_loop(move || {
                    with_app(|app| {
                        let Some(ui) = app.ui.upgrade() else { return };
                        match freed {
                            Ok(bytes) => set_status(
                                &ui,
                                &format!(
                                    "Thumbnail cache cleared, {:.1} MB freed.",
                                    bytes as f64 / 1_048_576.0
                                ),
                            ),
                            Err(e) => set_status(&ui, &format!("Cache clear failed: {e}")),
                        }
                    });
                });
            });
        });
    }

    {
        let app = Rc::clone(app);
        ui.on_set_performance_mode(move |index| {
            let mode = PerformanceMode::ALL
                .get(index.max(0) as usize)
                .copied()
                .unwrap_or_default();
            *app.mode.borrow_mut() = mode;
            app.cache
                .set_max_bytes(mode.budgets().thumbnail_cache_bytes);
            let db = app.db.clone();
            let rt = app.rt.clone();
            let key = mode.key().to_string();
            rt.spawn(async move {
                let _ =
                    tokio::task::spawn_blocking(move || db.settings_set("performance_mode", &key))
                        .await;
            });
            if let Some(ui) = app.ui.upgrade() {
                set_status(&ui, &format!("Performance mode: {}.", mode.label()));
            }
        });
    }

    {
        let app = Rc::clone(app);
        ui.on_set_diagnostics_enabled(move |enabled| {
            let db = app.db.clone();
            let rt = app.rt.clone();
            let stored = if enabled { "1" } else { "0" }.to_string();
            rt.spawn(async move {
                let _ = tokio::task::spawn_blocking(move || {
                    db.settings_set("diagnostics_enabled", &stored)
                })
                .await;
            });
            if let Some(ui) = app.ui.upgrade() {
                if enabled {
                    set_status(&ui, "Diagnostics enabled (low-frequency sampling).");
                } else {
                    set_status(&ui, "Diagnostics disabled.");
                    ui.set_diagnostics_text("Diagnostics are disabled.".into());
                }
            }
            if enabled {
                start_diagnostics(&app);
            } else {
                app.diagnostics_timer.stop();
            }
        });
    }

    {
        let app = Rc::clone(app);
        ui.on_set_personalization_enabled(move |enabled| {
            app.personalization.set(enabled);
            let db = app.db.clone();
            let rt = app.rt.clone();
            let stored = if enabled { "1" } else { "0" }.to_string();
            rt.spawn(async move {
                let _ = tokio::task::spawn_blocking(move || {
                    db.settings_set("personalization_enabled", &stored)
                })
                .await;
            });
            render_home(&app);
        });
    }

    {
        let app = Rc::clone(app);
        ui.on_set_history_enabled(move |enabled| {
            app.history_enabled.set(enabled);
            let db = app.db.clone();
            let rt = app.rt.clone();
            let stored = if enabled { "1" } else { "0" }.to_string();
            rt.spawn(async move {
                let _ = tokio::task::spawn_blocking(move || {
                    db.settings_set("history_enabled", &stored)
                })
                .await;
            });
        });
    }

    {
        let app = Rc::clone(app);
        ui.on_set_search_history_enabled(move |enabled| {
            app.search_history_enabled.set(enabled);
            let db = app.db.clone();
            let rt = app.rt.clone();
            let stored = if enabled { "1" } else { "0" }.to_string();
            rt.spawn(async move {
                let _ = tokio::task::spawn_blocking(move || {
                    db.settings_set("search_history_enabled", &stored)
                })
                .await;
            });
        });
    }

    {
        let app = Rc::clone(app);
        ui.on_set_sponsorblock_enabled(move |enabled| {
            app.sponsorblock_enabled.set(enabled);
            let db = app.db.clone();
            let rt = app.rt.clone();
            let stored = if enabled { "1" } else { "0" }.to_string();
            rt.spawn(async move {
                let _ = tokio::task::spawn_blocking(move || {
                    db.settings_set("sponsorblock_enabled", &stored)
                })
                .await;
            });
        });
    }

    {
        let app = Rc::clone(app);
        ui.on_set_sponsorblock_mode(move |index| {
            let mode = SkipMode::ALL
                .get(index.max(0) as usize)
                .copied()
                .unwrap_or_default();
            app.sponsorblock_mode.set(mode);
            let db = app.db.clone();
            let rt = app.rt.clone();
            let key = mode.key().to_string();
            rt.spawn(async move {
                let _ = tokio::task::spawn_blocking(move || {
                    db.settings_set("sponsorblock_skip_mode", &key)
                })
                .await;
            });
            if let Some(ui) = app.ui.upgrade() {
                set_status(&ui, &format!("SponsorBlock skip mode: {}.", mode.label()));
            }
        });
    }

    {
        let app = Rc::clone(app);
        ui.on_reset_recommendations(move || {
            let db = app.db.clone();
            let rt = app.rt.clone();
            rt.spawn(async move {
                let _ = tokio::task::spawn_blocking(move || db.reset_recommendations()).await;
                let _ = slint::invoke_from_event_loop(move || {
                    with_app(|app| {
                        if let Some(ui) = app.ui.upgrade() {
                            set_status(&ui, "Recommendation profile reset.");
                        }
                        render_home(app);
                    });
                });
            });
        });
    }

    {
        let app = Rc::clone(app);
        ui.on_clear_all_data(move || {
            let db = app.db.clone();
            let cache = app.cache.clone();
            let rt = app.rt.clone();
            rt.spawn(async move {
                let _ = tokio::task::spawn_blocking(move || -> ultratube_core::Result<()> {
                    db.reset_recommendations()?;
                    db.history_clear()?;
                    db.favorites_clear()?;
                    cache.clear()?;
                    Ok(())
                })
                .await;
                let _ = slint::invoke_from_event_loop(move || {
                    with_app(|app| {
                        app.favorites.borrow_mut().clear();
                        let model = set_model(ListKind::History, Vec::new());
                        if let Some(ui) = app.ui.upgrade() {
                            ui.set_history_videos(ModelRc::from(model));
                            set_status(&ui, "All local data cleared.");
                        }
                        render_home(app);
                    });
                });
            });
        });
    }

    {
        let app = Rc::clone(app);
        ui.on_set_ytdlp_enabled(move |enabled| {
            app.ytdlp.set_enabled(enabled);
            let db = app.db.clone();
            let rt = app.rt.clone();
            let stored = if enabled { "1" } else { "0" }.to_string();
            rt.spawn(async move {
                let _ =
                    tokio::task::spawn_blocking(move || db.settings_set("ytdlp_enabled", &stored))
                        .await;
            });
            if let Some(ui) = app.ui.upgrade() {
                set_status(
                    &ui,
                    if enabled {
                        "yt-dlp resolution enabled (non-official)."
                    } else {
                        "yt-dlp resolution disabled."
                    },
                );
            }
        });
    }
}
