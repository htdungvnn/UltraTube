use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use slint::{ComponentHandle, Model, ModelRc, VecModel};
use ultratube_core::config::Config;
use ultratube_core::models::{format_duration, validate_video_id, Category, Video};
use ultratube_playback::youtube::EmbedServer;
use ultratube_storage::cache::{cache_key, BoundedDiskCache};
use ultratube_storage::Database;
use ultratube_youtube::client::Client;
use ultratube_youtube::{explore, search, ExploreParams, SearchParams};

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

struct App {
    config: Config,
    rt: Rc<tokio::runtime::Runtime>,
    client: Client,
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
    embed_server: RefCell<Option<EmbedServer>>,
    current_video: RefCell<Option<Video>>,
    page_before_player: RefCell<Page>,
}

fn to_ui_item(v: &Video, favorite: bool) -> VideoItem {
    VideoItem {
        video_id: v.id.clone().into(),
        title: v.title.clone().into(),
        channel: v.channel_title.clone().into(),
        duration: v.duration_secs.map(format_duration).unwrap_or_default().into(),
        duration_secs: v.duration_secs.map(|d| d.min(i32::MAX as u64) as i32).unwrap_or(0),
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
        duration_secs: if item.duration_secs > 0 { Some(item.duration_secs as u64) } else { None },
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
                if let Some(mut item) = model.row_data(i) {
                    if item.video_id.as_str() == video_id {
                        item.favorite = fav;
                        model.set_row_data(i, item);
                    }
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
    let sem = Arc::new(tokio::sync::Semaphore::new(app.config.thumbnail_concurrency));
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
                    if let Some(model) = slot.borrow().as_ref() {
                        if let Some(mut item) = model.row_data(idx) {
                            if let Some(path) = &path {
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
    let region = stored_region
        .filter(|r| r.len() == 2 && r.chars().all(|c| c.is_ascii_alphabetic()))
        .unwrap_or_else(|| config.region_code.clone());
    let api_key = config.api_key.clone().or(stored_key);
    let client = Client::new(api_key, config.http_timeout, config.quota_limit)?;
    let favorite_ids: HashSet<String> = db.favorite_ids()?;

    let ui = AppWindow::new()?;
    ui.set_webview_available(ultratube_platform::webview_playback_available());
    ui.set_backend_text(ultratube_platform::webview_backend_name().into());
    ui.set_region_code(region.clone().into());

    let app = Rc::new(App {
        config: config.clone(),
        rt: rt.clone(),
        client,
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
        embed_server: RefCell::new(None),
        current_video: RefCell::new(None),
        page_before_player: RefCell::new(Page::Home),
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
        set_status(&ui, "Set your YouTube Data API key in Settings to load videos.");
    }
    update_quota_text(&ui, &app.client);

    ui.run()?;
    Ok(())
}

fn wire_navigation(app: &Rc<App>) {
    let app = app.clone();
    app.ui
        .upgrade()
        .expect("ui alive during wiring")
        .on_navigate(move |page| {
            if page != Page::Player && app.current_video.borrow().is_some() {
                stop_playback(&app);
            }
            match page {
                Page::History => refresh_history(&app),
                Page::Favorites => refresh_favorites(&app),
                Page::Home => {
                    let empty = existing_model(ListKind::Home)
                        .map(|m| m.row_count() == 0)
                        .unwrap_or(true);
                    if empty && app.client.has_api_key() {
                        refresh_home(&app, false);
                    }
                }
                _ => {}
            }
            if let Some(ui) = app.ui.upgrade() {
                ui.set_current_page(page);
            }
        });
}

fn wire_home(app: &Rc<App>) {
    let app = app.clone();
    app.ui
        .upgrade()
        .expect("ui alive during wiring")
        .on_refresh_home(move || refresh_home(&app, false));

    let app = app.clone();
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

    let app = app.clone();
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

    let app = app.clone();
    app.ui
        .upgrade()
        .expect("ui alive during wiring")
        .on_open_video(move |item| open_video(&app, &item));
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
    ui.set_home_state(PageState { loading: true, error: "".into() });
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
            let thumb_urls = thumbnail_urls(&page.items);
            let items: Vec<VideoItem> = page
                .items
                .iter()
                .map(|v| to_ui_item(v, app.favorites.borrow().contains(&v.id)))
                .collect();
            let existing = if append { existing_model(ListKind::Home) } else { None };
            let offset = match existing {
                Some(model) => {
                    let offset = model.row_count();
                    for item in items {
                        model.push(item);
                    }
                    offset
                }
                None => {
                    let model = set_model(ListKind::Home, items);
                    ui.set_home_videos(ModelRc::from(model));
                    0
                }
            };
            let urls = if offset > 0 {
                thumb_urls.into_iter().map(|(i, u)| (i + offset, u)).collect()
            } else {
                thumb_urls
            };
            queue_thumbnails(app, ListKind::Home, urls);
            ui.set_home_state(PageState { loading: false, error: "".into() });
            ui.set_home_has_more(page.next_page_token.is_some());
            update_quota_text(&ui, &app.client);
        }
        Err(e) => {
            ui.set_home_state(PageState { loading: false, error: e.to_string().into() });
            update_quota_text(&ui, &app.client);
        }
    }
}

fn wire_search(app: &Rc<App>) {
    let app = app.clone();
    app.ui
        .upgrade()
        .expect("ui alive during wiring")
        .on_search_changed(move |text| {
            *app.search_text.borrow_mut() = text.to_string();
            let app = app.clone();
            app.debounce_timer.restart(
                slint::TimerMode::SingleShot,
                app.config.search_debounce,
                move || {
                    let query = app.search_text.borrow().clone();
                    start_search(&app, query);
                },
            );
        });

    let app = app.clone();
    app.ui
        .upgrade()
        .expect("ui alive during wiring")
        .on_submit_search(move |text| {
            app.debounce_timer.stop();
            *app.search_text.borrow_mut() = text.to_string();
            start_search(&app, text.to_string());
        });

    let app = app.clone();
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

    let app = app.clone();
    app.ui
        .upgrade()
        .expect("ui alive during wiring")
        .on_toggle_favorite(move |item| toggle_favorite(&app, &item));
}

fn start_search(app: &Rc<App>, query: String) {
    if query.trim().is_empty() {
        model_slot(ListKind::Search).with(|slot| *slot.borrow_mut() = None);
        app.next_tokens.borrow_mut().insert(ListKind::Search, None);
        if let Some(ui) = app.ui.upgrade() {
            ui.set_search_videos(ModelRc::from(Rc::new(VecModel::<VideoItem>::from(Vec::new()))));
            ui.set_search_state(PageState { loading: false, error: "".into() });
            ui.set_search_has_more(false);
        }
        return;
    }
    run_search(app, query, None, false);
}

fn run_search(app: &Rc<App>, query: String, token: Option<String>, append: bool) {
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_search_state(PageState { loading: true, error: "".into() });
    let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel::<()>();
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
            let items: Vec<VideoItem> = page
                .items
                .iter()
                .map(|v| to_ui_item(v, app.favorites.borrow().contains(&v.id)))
                .collect();
            let existing = if append { existing_model(ListKind::Search) } else { None };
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
                thumb_urls.into_iter().map(|(i, u)| (i + offset, u)).collect()
            } else {
                thumb_urls
            };
            queue_thumbnails(app, ListKind::Search, urls);
            ui.set_search_state(PageState { loading: false, error: "".into() });
            ui.set_search_has_more(page.next_page_token.is_some());
            update_quota_text(&ui, &app.client);
        }
        Err(e) => {
            ui.set_search_state(PageState { loading: false, error: e.to_string().into() });
            update_quota_text(&ui, &app.client);
        }
    }
}

fn wire_local_lists(app: &Rc<App>) {
    let app = app.clone();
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
                        if let Some(entry) = model.row_data(i) {
                            if entry.video_id == item.video_id {
                                model.remove(i);
                                break;
                            }
                        }
                    }
                }
            });
        });

    let app = app.clone();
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

    let app = app.clone();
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

fn refresh_history(app: &Rc<App>) {
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_history_state(PageState { loading: true, error: "".into() });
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
            ui.set_history_state(PageState { loading: false, error: "".into() });
            queue_thumbnails(app, ListKind::History, urls);
        }
        Err(e) => {
            ui.set_history_state(PageState { loading: false, error: e.to_string().into() });
        }
    }
}

fn refresh_favorites(app: &Rc<App>) {
    let Some(ui) = app.ui.upgrade() else { return };
    ui.set_favorites_state(PageState { loading: true, error: "".into() });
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
            ui.set_favorites_state(PageState { loading: false, error: "".into() });
            queue_thumbnails(app, ListKind::Favorites, urls);
        }
        Err(e) => {
            ui.set_favorites_state(PageState { loading: false, error: e.to_string().into() });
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
                db.favorites_add(&ultratube_storage::favorites::FavoriteEntry::from(&video_clone))
            } else {
                db.favorites_remove(&video_clone.id).map(|_| ())
            }
        })
        .await;
        if let Err(e) = result.flatten() {
            tracing::warn!(error = %e, "favorite persistence failed");
        }
    });
    for kind in [ListKind::Home, ListKind::Search, ListKind::History, ListKind::Favorites] {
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
    let app = app.clone();
    app.ui
        .upgrade()
        .expect("ui alive during wiring")
        .on_player_back(move || {
            let back = *app.page_before_player.borrow();
            stop_playback(&app);
            if let Some(ui) = app.ui.upgrade() {
                ui.set_current_page(back);
            }
        });

    let app = app.clone();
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
                let state = if playing { "Playing" } else { "Paused" };
                ui.set_player_state_text(format!("{state} (official embedded player)").into());
            }
            if let Some(video) = app.current_video.borrow().as_ref() {
                tracing::debug!(video_id = %video.id, playing, "player command play/pause");
            }
        });

    let app = app.clone();
    app.ui
        .upgrade()
        .expect("ui alive during wiring")
        .on_seek(move |seconds| {
            let target = seconds.max(0.0);
            let current = app
                .ui
                .upgrade()
                .map(|ui| ui.get_player_position())
                .unwrap_or(0.0);
            if (target - current).abs() < 0.75 {
                return;
            }
            if let Some(ui) = app.ui.upgrade() {
                ui.set_player_position(target);
            }
            if let Some(video) = app.current_video.borrow().as_ref() {
                tracing::debug!(video_id = %video.id, target, "player command seek");
            }
        });

    let app = app.clone();
    app.ui
        .upgrade()
        .expect("ui alive during wiring")
        .on_volume_changed(move |volume| {
            let volume = volume.clamp(0.0, 1.0);
            if let Some(ui) = app.ui.upgrade() {
                ui.set_player_volume(volume);
            }
            tracing::debug!(volume, "player command volume");
        });

    let app = app.clone();
    app.ui
        .upgrade()
        .expect("ui alive during wiring")
        .on_toggle_fullscreen(move || {
            if let Some(ui) = app.ui.upgrade() {
                set_status(&ui, "Fullscreen toggles in the native player surface (desktop builds).");
            }
            tracing::debug!("player command fullscreen");
        });

    let app = app.clone();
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

fn open_video(app: &Rc<App>, item: &VideoItem) {
    let Some(ui) = app.ui.upgrade() else { return };
    let video = video_from_item(item);
    if video.id.is_empty() || !validate_video_id(&video.id) {
        set_status(&ui, "Invalid video id.");
        return;
    }
    if ui.get_current_page() != Page::Player {
        *app.page_before_player.borrow_mut() = ui.get_current_page();
    }

    {
        let mut server = app.embed_server.borrow_mut();
        if server.is_none() {
            match EmbedServer::start() {
                Ok(s) => *server = Some(s),
                Err(e) => {
                    set_status(&ui, &format!("Player server failed to start: {e}"));
                    return;
                }
            }
        }
        let embed_url = server
            .as_ref()
            .and_then(|s| s.player_url(&video.id).ok())
            .unwrap_or_default();
        ui.set_player_embed_url(embed_url.into());
    }

    *app.current_video.borrow_mut() = Some(video.clone());
    ui.set_player_title(item.title.clone());
    ui.set_player_channel(item.channel.clone());
    ui.set_player_thumbnail(item.thumbnail.clone());
    ui.set_player_playing(true);
    ui.set_player_state_text("Playing (official embedded player)".into());
    ui.set_player_favorite(app.favorites.borrow().contains(&video.id));
    ui.set_player_position(0.0);
    ui.set_player_duration(item.duration_secs.max(0) as f32);
    ui.set_player_position_text("0:00".into());
    ui.set_player_duration_text(
        if item.duration_secs > 0 {
            format_duration(item.duration_secs as u64)
        } else {
            String::new()
        }
        .into(),
    );
    ui.set_current_page(Page::Player);

    let entry = ultratube_storage::history::HistoryEntry::from(&video);
    let db = app.db.clone();
    let rt = app.rt.clone();
    rt.spawn(async move {
        let result = tokio::task::spawn_blocking(move || db.history_upsert(&entry)).await;
        if let Err(e) = result.flatten() {
            tracing::warn!(error = %e, "history write failed");
        }
    });
}

fn stop_playback(app: &Rc<App>) {
    if let Some(server) = app.embed_server.borrow_mut().take() {
        server.shutdown();
    }
    *app.current_video.borrow_mut() = None;
    if let Some(ui) = app.ui.upgrade() {
        ui.set_player_playing(false);
        ui.set_player_state_text("Stopped".into());
    }
}

fn wire_settings(app: &Rc<App>, ui: &AppWindow) {
    if let Ok(Some(key)) = app.db.settings_get("api_key") {
        if app.config.api_key.is_none() {
            ui.set_settings_api_key(key.into());
        }
    }
    ui.set_settings_region(app.region.borrow().clone().into());

    let app = app.clone();
    ui.on_save_api_key(move |key| {
        let key = key.trim().to_string();
        let db = app.db.clone();
        let client = app.client.clone();
        let rt = app.rt.clone();
        if key.is_empty() {
            client.set_api_key(None);
            rt.spawn(async move {
                let _ = tokio::task::spawn_blocking(move || db.settings_delete("api_key")).await;
            });
            if let Some(ui) = app.ui.upgrade() {
                set_status(&ui, "API key cleared.");
            }
        } else {
            client.set_api_key(Some(key.clone()));
            rt.spawn(async move {
                let _ = tokio::task::spawn_blocking(move || db.settings_set("api_key", &key)).await;
            });
            if let Some(ui) = app.ui.upgrade() {
                set_status(&ui, "API key saved. Loading Explore…");
            }
            refresh_categories(&app);
            refresh_home(&app, false);
        }
    });

    let app = app.clone();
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
            let _ = tokio::task::spawn_blocking(move || db.settings_set("region_code", &stored)).await;
        });
        if app.client.has_api_key() {
            refresh_categories(&app);
            refresh_home(&app, false);
        }
    });

    let app = app.clone();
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
