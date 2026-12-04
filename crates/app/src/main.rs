use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use slint::{ComponentHandle, Model, ModelRc, VecModel};
use ultratube_core::config::Config;
use ultratube_core::models::{Category, Video, format_duration, validate_video_id};
use ultratube_core::privacy::PrivacyFilter;
use ultratube_discovery::client::Client;
use ultratube_discovery::{ExploreParams, SearchParams, explore, search};
use ultratube_playback::engine::PlayerCommand;
use ultratube_resolver::{
    MediaSource, ResolveError, ResolvedSource, SourceResolver, YtDlpResolver,
};
use ultratube_storage::Database;
use ultratube_storage::cache::{BoundedDiskCache, cache_key};

#[cfg(feature = "native-playback")]
use ultratube_playback::engine::{PlaybackState, PlayerEvent, stats_label};
#[cfg(feature = "native-playback")]
use ultratube_playback::mpv::MpvEngine;

slint::include_modules!();

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum ListKind {
    Home,
    Search,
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

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
    static HOME_MODEL: RefCell<Option<Rc<VecModel<VideoItem>>>> = const { RefCell::new(None) };
    static SEARCH_MODEL: RefCell<Option<Rc<VecModel<VideoItem>>>> = const { RefCell::new(None) };
}

fn model_slot(
    kind: ListKind,
) -> &'static std::thread::LocalKey<RefCell<Option<Rc<VecModel<VideoItem>>>>> {
    match kind {
        ListKind::Home => &HOME_MODEL,
        ListKind::Search => &SEARCH_MODEL,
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

fn set_status(ui: &AppWindow, text: &str) {
    ui.set_status_text(text.into());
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
    let region = config.region_code.clone();
    let api_key = config.api_key.clone().or(stored_key);
    let privacy = PrivacyFilter::new();
    privacy.set_enabled(config.privacy_filter);
    let client = Client::new(api_key, config.http_timeout, config.quota_limit, privacy)?;
    let ytdlp = Arc::new(YtDlpResolver::new());

    let ui = AppWindow::new()?;
    ui.set_region_code(region.clone().into());
    ui.set_has_api_key(client.has_api_key());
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
    });
    APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));

    wire_home(&app);
    wire_search(&app);
    wire_player(&app);

    if app.client.has_api_key() {
        refresh_categories(&app);
        refresh_home(&app);
    } else {
        set_status(
            &ui,
            "Paste a YouTube Data API key below to enable Search and Explore.",
        );
    }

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
            queue_thumbnails(app, ListKind::Home, thumb_urls);
        }
        Err(e) => {
            ui.set_explore_state(PageState {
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
        }
        Err(e) => {
            ui.set_search_state(PageState {
                loading: false,
                error: e.to_string().into(),
            });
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
                playback_stop(&app);
                *app.current_video.borrow_mut() = None;
                *app.queue.borrow_mut() = Vec::new();
                *app.queue_pos.borrow_mut() = None;
                if let Some(ui) = app.ui.upgrade() {
                    let window = ui.window();
                    if window.is_fullscreen() {
                        window.set_fullscreen(false);
                    }
                    ui.set_current_page(Page::Home);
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
                    let window = ui.window();
                    window.set_fullscreen(!window.is_fullscreen());
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_next_track(move || {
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
                    play_queue_index(&app, target);
                }
            });
    }
    {
        let app = Rc::clone(app);
        app.ui
            .upgrade()
            .expect("ui alive during wiring")
            .on_previous_track(move || {
                let pos = app.queue_pos.borrow().unwrap_or(0);
                if pos > 0 {
                    play_queue_index(&app, pos - 1);
                } else {
                    player_command(&app, PlayerCommand::SeekSeconds(0.0));
                }
            });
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
}

fn open_video(app: &Rc<App>, item: &VideoItem) {
    let Some(ui) = app.ui.upgrade() else { return };
    let video = video_from_item(item);
    let is_youtube = validate_video_id(&video.id);
    ui.set_player_title(item.title.clone());
    ui.set_player_channel(item.channel.clone());
    ui.set_player_thumbnail(item.thumbnail.clone());
    ui.set_current_page(Page::Player);

    if !is_youtube {
        ui.set_player_state_text("Invalid video id.".into());
        return;
    }
    let mode = if ui.get_music_tab() {
        PlaybackMode::Music
    } else {
        PlaybackMode::Video
    };
    build_queue(app, item);
    playback_start(app, MediaSource::YouTubeVideoId(video.id.clone()), mode);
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
    sync_queue_ui(app);
    let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel::<()>();
    app.player.borrow_mut().resolve_cancel = Some(cancel_tx);
    let ytdlp = app.ytdlp.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let result = match mode {
            PlaybackMode::Music => ytdlp.resolve_audio(source, cancel_rx).await,
            PlaybackMode::Video => ytdlp.resolve(source, cancel_rx).await,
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
        Err(e) => {
            ui.set_player_state_text(resolve_error_label(&e).into());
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
    app.player.borrow_mut().resolve_cancel.take();
    app.player.borrow_mut().last_source = None;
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
            if state == PlaybackState::Ended && *app.playback_mode.borrow() == PlaybackMode::Music {
                handle_music_end(app);
            }
        }
        PlayerEvent::PositionChanged(position) => {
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
