use tauri::State;

use crate::ac_detect;
use crate::error::AppError;
use crate::favourites::{self, ContentKind};
use crate::library::{
    self, CarDetails, CarSummary, Facets, LibraryQuery, TrackDetails, TrackSummary,
};
use crate::scan_task::ScanStatus;
use crate::settings;
use crate::state::{AppState, blocking, lock};
use crate::user_tags;

#[tauri::command]
#[specta::specta]
pub async fn list_cars(
    state: State<'_, AppState>,
    query: LibraryQuery,
) -> Result<Vec<CarSummary>, AppError> {
    let (user, idx) = (state.user_db.clone(), state.index_db.clone());
    blocking(move || {
        let (favs, tagged) = {
            let user = lock(&user)?;
            let tagged = match &query.user_tag {
                Some(tag) => Some(user_tags::ids_with(&user, ContentKind::Car, tag)?),
                None => None,
            };
            (favourites::list(&user, ContentKind::Car)?, tagged)
        };
        let mut cars = library::list_cars(&*lock(&idx)?, &favs, &query)?;
        library::retain_keys(&mut cars, tagged.as_ref(), |c| c.id.clone());
        Ok(cars)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn get_car(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<CarDetails>, AppError> {
    let (user, idx) = (state.user_db.clone(), state.index_db.clone());
    blocking(move || {
        let favs = favourites::list(&*lock(&user)?, ContentKind::Car)?;
        library::car_details(&*lock(&idx)?, &favs, &id)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn list_tracks(
    state: State<'_, AppState>,
    query: LibraryQuery,
) -> Result<Vec<TrackSummary>, AppError> {
    let (user, idx) = (state.user_db.clone(), state.index_db.clone());
    blocking(move || {
        let (favs, tagged) = {
            let user = lock(&user)?;
            let tagged = match &query.user_tag {
                Some(tag) => Some(user_tags::ids_with(&user, ContentKind::Track, tag)?),
                None => None,
            };
            (favourites::list(&user, ContentKind::Track)?, tagged)
        };
        let mut tracks = library::list_tracks(&*lock(&idx)?, &favs, &query)?;
        library::retain_keys(&mut tracks, tagged.as_ref(), |t| {
            library::track_key(&t.id, &t.layout)
        });
        Ok(tracks)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn get_track(
    state: State<'_, AppState>,
    id: String,
    layout: String,
) -> Result<Option<TrackDetails>, AppError> {
    let (user, idx) = (state.user_db.clone(), state.index_db.clone());
    blocking(move || {
        let favs = favourites::list(&*lock(&user)?, ContentKind::Track)?;
        library::track_details(&*lock(&idx)?, &favs, &id, &layout)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn library_facets(
    state: State<'_, AppState>,
    kind: ContentKind,
) -> Result<Facets, AppError> {
    let (user, idx) = (state.user_db.clone(), state.index_db.clone());
    blocking(move || {
        let user_tags = user_tags::all(&*lock(&user)?, kind)?;
        Ok(Facets {
            user_tags,
            ..library::facets(&*lock(&idx)?, kind)?
        })
    })
    .await
}

/// The user's own tags of a car (id) or track layout (track key).
#[tauri::command]
#[specta::specta]
pub async fn get_user_tags(
    state: State<'_, AppState>,
    kind: ContentKind,
    id: String,
) -> Result<Vec<String>, AppError> {
    let user = state.user_db.clone();
    blocking(move || user_tags::for_item(&*lock(&user)?, kind, &id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn set_user_tag(
    state: State<'_, AppState>,
    kind: ContentKind,
    id: String,
    tag: String,
    on: bool,
) -> Result<(), AppError> {
    let user = state.user_db.clone();
    blocking(move || user_tags::set(&*lock(&user)?, kind, &id, &tag, on)).await
}

#[tauri::command]
#[specta::specta]
pub async fn set_favourite(
    state: State<'_, AppState>,
    kind: ContentKind,
    id: String,
    on: bool,
) -> Result<(), AppError> {
    let user = state.user_db.clone();
    blocking(move || favourites::set(&*lock(&user)?, kind, &id, on)).await
}

#[tauri::command]
#[specta::specta]
pub async fn start_scan(state: State<'_, AppState>) -> Result<bool, AppError> {
    let user = state.user_db.clone();
    let ac_root = blocking(move || {
        let saved = settings::load(&*lock(&user)?)?.ac_root;
        Ok(ac_detect::scannable_root(saved))
    })
    .await?;
    Ok(state.start_scan(ac_root))
}

#[tauri::command]
#[specta::specta]
pub async fn get_scan_status(state: State<'_, AppState>) -> Result<ScanStatus, AppError> {
    Ok(state.scan.snapshot())
}
