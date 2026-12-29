use super::add_beer::validate_beer_fields;
use super::beer_list::{Beer, Catalog, last_tasting};
use crate::components::photo::{AuthenticatedPhoto, ObjectUrl};
use leptos::prelude::*;
use leptos_router::hooks::{use_location, use_query_map};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use wasm_bindgen_futures::JsFuture;

#[derive(Debug, Clone, Deserialize)]
struct TastingCreated {
    id: String,
}

#[derive(Debug, Clone, Deserialize)]
struct LocationItem {
    id: String,
    name: String,
    location_type: String,
    #[serde(default)]
    metadata: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize)]
struct BreweryOption {
    id: String,
    name: String,
}

const SERVING_STYLES: &[(&str, &str)] = &[
    ("draft", "Fat"),
    ("bottle", "Flaske"),
    ("can", "Boks"),
    ("cask", "Cask"),
    ("crowler", "Crowler"),
    ("growler", "Growler"),
    ("nitro", "Nitro"),
    ("taster", "Smaksprøve"),
    ("other", "Anna"),
];

#[component]
pub fn RateBeerPage(
    token: ReadSignal<Option<String>>,
    active_session: ReadSignal<Option<ActiveSession>>,
) -> impl IntoView {
    let (search_query, set_search_query) = signal(String::new());
    let (selected_beer, set_selected_beer) = signal(Option::<Beer>::None);
    let (selected_score, set_selected_score) = signal(Option::<i32>::None);
    let (selected_serving, set_selected_serving) = signal(Option::<String>::None);
    let (notes, set_notes) = signal(String::new());
    let (submitting, set_submitting) = signal(false);
    let (error, set_error) = signal(Option::<String>::None);
    let (success, set_success) = signal(Option::<String>::None);
    // Raw photo bytes exist only in memory, never in a serialized draft.
    let (selected_photo, set_selected_photo) = signal(Option::<Arc<SelectedPhoto>>::None);
    let (reading_photo, set_reading_photo) = signal(false);
    let (photo_error, set_photo_error) = signal(Option::<String>::None);
    let (saved_tasting_id, set_saved_tasting_id) = signal(Option::<String>::None);
    let (photo_uploaded, set_photo_uploaded) = signal(false);
    let photo_generation = RwSignal::new(0_u64);

    // The last location is a suggestion, never a default.
    let location_search = RwSignal::new(String::new());
    let location_request = RwSignal::new(0_u64);
    let location_loading = RwSignal::new(false);
    let location_error = RwSignal::new(None::<String>);
    let (locations, set_locations) = signal(Vec::<LocationItem>::new());
    let (selected_location, set_selected_location) = signal(Option::<String>::None);

    // Session state
    let (sessions, set_sessions) = signal(Vec::<ActiveSession>::new());
    let group = RwSignal::new(None::<ActiveSession>);
    let submission = RwSignal::new(uuid::Uuid::new_v4());
    let pending = RwSignal::new(None::<Beer>);
    let panel = RwSignal::new(None::<Panel>);
    let last_place = RwSignal::new(None::<(String, String)>);
    let group_error = RwSignal::new(false);
    let loading_groups = RwSignal::new(false);
    let reset_extras = move || {
        submission.set(uuid::Uuid::new_v4());
        set_selected_serving.set(None);
        set_selected_location.set(None);
        set_notes.set(String::new());
        set_selected_score.set(None);
        group.set(None);
        panel.set(None);
        location_search.set(String::new());
        photo_generation.update(|n| *n += 1);
        set_selected_photo.set(None);
        set_photo_error.set(None);
        set_reading_photo.set(false);
        set_error.set(None);
    };

    // Inline beer creation state
    let (show_quick_add, set_show_quick_add) = signal(false);
    let (quick_beer_name, set_quick_beer_name) = signal(String::new());
    let (quick_brewery_id, set_quick_brewery_id) = signal(String::new());
    let (quick_new_brewery, set_quick_new_brewery) = signal(false);
    let (quick_brewery_name, set_quick_brewery_name) = signal(String::new());
    let (quick_style, set_quick_style) = signal(String::new());
    let (quick_abv, set_quick_abv) = signal(String::new());
    let (adding_beer, set_adding_beer) = signal(false);
    let (breweries, set_breweries) = signal(Vec::<BreweryOption>::new());

    let query = use_query_map();
    let navigate = leptos_router::hooks::use_navigate();
    let clear_link = Callback::new(move |()| {
        if query.read_untracked().get("beer").is_some()
            || query.read_untracked().get("group").is_some()
        {
            navigate(
                "/tastings/new",
                leptos_router::NavigateOptions {
                    replace: true,
                    ..Default::default()
                },
            );
        }
    });
    let location = use_location();
    let (draft_key, set_draft_key) = signal(String::new());
    Effect::new(move |_| {
        let key = tasting_draft_key(token.get().as_deref());
        let draft = load_draft(&key).unwrap_or_default();
        set_search_query.set(draft.search);
        set_selected_beer.set(draft.beer);
        set_selected_score.set(draft.score);
        set_selected_serving.set(draft.serving);
        set_selected_location.set(draft.location);
        set_notes.set(draft.notes);
        set_show_quick_add.set(draft.quick_add);
        set_quick_beer_name.set(draft.beer_name);
        set_quick_brewery_id.set(draft.brewery_id);
        set_quick_new_brewery.set(draft.new_brewery);
        set_quick_brewery_name.set(draft.brewery_name);
        set_quick_style.set(draft.style);
        set_quick_abv.set(draft.abv);
        set_success.set(None);
        set_error.set(None);
        set_submitting.set(false);
        photo_generation.update(|value| *value = value.wrapping_add(1));
        set_selected_photo.set(None);
        set_reading_photo.set(false);
        set_photo_error.set(None);
        set_saved_tasting_id.set(None);
        set_photo_uploaded.set(false);
        set_adding_beer.set(false);
        submission.set(draft.submission_id.unwrap_or_else(uuid::Uuid::new_v4));
        group.set(draft.group);
        pending.set(None);
        panel.set(None);
        location_search.set(String::new());
        set_draft_key.set(key);
    });
    Effect::new(move |_| {
        let key = draft_key.get();
        if token.get().is_none()
            || key.is_empty()
            || key != tasting_draft_key(token.get().as_deref())
        {
            return;
        }
        save_draft(
            &key,
            &TastingDraft {
                search: search_query.get(),
                group: selected_beer.get().and_then(|_| group.get()),
                submission_id: Some(submission.get()),
                beer: selected_beer.get(),
                score: selected_score.get(),
                serving: selected_serving.get(),
                location: selected_location.get(),
                notes: notes.get(),
                quick_add: show_quick_add.get(),
                beer_name: quick_beer_name.get(),
                brewery_id: quick_brewery_id.get(),
                new_brewery: quick_new_brewery.get(),
                brewery_name: quick_brewery_name.get(),
                style: quick_style.get(),
                abv: quick_abv.get(),
            },
        );
    });
    let (beer_request, set_beer_request) = signal(0_u64);
    let (loading_beer, set_loading_beer) = signal(false);
    let has_edits = move || {
        selected_score.get_untracked().is_some()
            || selected_location.get_untracked().is_some()
            || selected_serving.get_untracked().is_some()
            || !notes.get_untracked().is_empty()
            || selected_photo.get_untracked().is_some()
            || (selected_beer.get_untracked().is_some() && group.get_untracked().is_some())
            || show_quick_add.get_untracked()
    };
    let choose = move |beer: Beer| {
        if has_edits() && selected_beer.get_untracked().as_ref().map(|b| &b.id) != Some(&beer.id) {
            pending.set(Some(beer));
        } else {
            window().scroll_to_with_x_and_y(0.0, 0.0);
            set_selected_beer.set(Some(beer));
        }
    };
    Effect::new(move |_| {
        let beer_id = token.get().and_then(|_| query.read().get("beer"));
        let generation = beer_request.get_untracked() + 1;
        set_beer_request.set(generation);
        pending.set(None);
        set_loading_beer.set(beer_id.is_some());
        if let Some(id) = beer_id {
            set_error.set(None);
            leptos::task::spawn_local(async move {
                let result = fetch_beer(&id).await;
                if beer_request.try_get_untracked() != Some(generation) {
                    return;
                }
                set_loading_beer.set(false);
                match result {
                    Ok(beer) => choose(beer),
                    Err(e) => {
                        set_error.set(Some(e));
                        if !has_edits() {
                            set_selected_beer.set(None);
                        }
                    }
                }
            });
        }
    });
    Effect::new(move |_| {
        set_locations.set(Vec::new());
        set_sessions.set(Vec::new());
        if let Some(tok) = token.get() {
            let tok2 = tok.clone();
            group_error.set(false);
            loading_groups.set(true);
            last_place.set(None);
            leptos::task::spawn_local(async move {
                let result = fetch_active_sessions(&tok2).await;
                if sessions.is_disposed() || token.try_get_untracked().flatten() != Some(tok2) {
                    return;
                }
                loading_groups.set(false);
                match result {
                    Ok(items) => set_sessions.set(items),
                    Err(_) => group_error.set(true),
                }
            });
            leptos::task::spawn_local(async move {
                let place = last_tasting(&tok, None)
                    .await
                    .ok()
                    .flatten()
                    .and_then(|last| last.location_id.zip(last.location_name));
                if !last_place.is_disposed() && token.try_get_untracked().flatten() == Some(tok) {
                    last_place.set(place);
                }
            });
        }
    });
    let group_request = Memo::new(move |_| query.read().get("group"));
    let group_offer = RwSignal::new(None::<ActiveSession>);
    Effect::new(move |_| {
        group_offer.set(None);
        let Some(id) = group_request.get() else {
            return;
        };
        if token.get().is_none() || loading_groups.get() {
            return;
        }
        let Some(target) = sessions.get().into_iter().find(|s| s.id == id) else {
            set_error.set(Some("Gruppa er ikkje tilgjengeleg. Sjekk medlemskapet ditt eller hald fram i eiga dagbok.".into()));
            clear_link.run(());
            return;
        };
        if (selected_beer.get_untracked().is_some() || has_edits())
            && group.get_untracked().is_none_or(|g| g.id != id)
        {
            group_offer.set(Some(target));
        } else {
            group.set(Some(target));
            clear_link.run(());
        }
    });

    Effect::new(move |_| {
        let query = location_search.get();
        let auth = token.get();
        let selected = selected_location.get();
        location_request.update(|v| *v += 1);
        let generation = location_request.get_untracked();
        location_loading.set(false);
        location_error.set(None);
        if let Some(auth) = auth.filter(|_| panel.get() == Some(Panel::Place)) {
            location_loading.set(true);
            leptos::task::spawn_local(async move {
                gloo_timers::future::TimeoutFuture::new(250).await;
                if location_request.try_get_untracked() != Some(generation) {
                    return;
                }
                let result = fetch_locations(&auth, &query, selected.as_deref()).await;
                if location_request.try_get_untracked() != Some(generation)
                    || token.try_get_untracked().flatten().as_deref() != Some(&auth)
                {
                    return;
                }
                match result {
                    Ok(found) => set_locations.set(found),
                    Err(e) => location_error.set(Some(e)),
                }
                location_loading.set(false);
            });
        }
    });

    // Quick add beer handler
    let on_quick_add_beer = move |_| {
        let tok = match token.get() {
            Some(t) => t,
            None => return,
        };
        if adding_beer.get() {
            return;
        }
        let name = quick_beer_name.get().trim().to_string();
        let is_new_brewery = quick_new_brewery.get();
        let brewery_id = quick_brewery_id.get();
        let brewery_name = quick_brewery_name.get().trim().to_string();
        let style_val = quick_style.get();
        let abv_val = quick_abv.get();
        let abv_parsed =
            match validate_beer_fields(&name, &abv_val, is_new_brewery, &brewery_id, &brewery_name)
            {
                Ok(abv) => abv,
                Err(e) => {
                    set_error.set(Some(e));
                    return;
                }
            };
        set_adding_beer.set(true);
        set_error.set(None);

        leptos::task::spawn_local(async move {
            // Resolve brewery
            let bid = if is_new_brewery {
                if brewery_name.is_empty() {
                    set_error.set(Some("Skriv inn namnet på bryggeriet".into()));
                    set_adding_beer.set(false);
                    return;
                }
                match create_brewery_api(&tok, &brewery_name).await {
                    Ok(id) => {
                        if token.get_untracked().as_deref() != Some(&tok) {
                            return;
                        }
                        set_quick_brewery_id.set(id.clone());
                        set_quick_new_brewery.set(false);
                        set_breweries.update(|items| {
                            items.push(BreweryOption {
                                id: id.clone(),
                                name: brewery_name.clone(),
                            })
                        });
                        id
                    }
                    Err(e) => {
                        set_error.set(Some(e));
                        set_adding_beer.set(false);
                        return;
                    }
                }
            } else {
                if brewery_id.is_empty() {
                    set_error.set(Some("Vel bryggeri".into()));
                    set_adding_beer.set(false);
                    return;
                }
                brewery_id
            };

            match create_beer_api(
                &tok,
                &bid,
                &name,
                if style_val.is_empty() {
                    None
                } else {
                    Some(&style_val)
                },
                abv_parsed,
            )
            .await
            {
                Ok(created) => {
                    if token.get_untracked().as_deref() != Some(&tok) {
                        return;
                    }
                    window().scroll_to_with_x_and_y(0.0, 0.0);
                    set_selected_beer.set(Some(created));
                    set_show_quick_add.set(false);
                    set_quick_beer_name.set(String::new());
                    set_quick_brewery_id.set(String::new());
                    set_quick_new_brewery.set(false);
                    set_quick_brewery_name.set(String::new());
                    set_quick_style.set(String::new());
                    set_quick_abv.set(String::new());
                    set_search_query.set(String::new());
                }
                Err(e) => set_error.set(Some(e)),
            }
            set_adding_beer.set(false);
        });
    };

    // Show quick add and pre-fill with search query
    let on_show_quick_add = move |_| {
        set_error.set(None);
        set_show_quick_add.set(true);
        set_quick_beer_name.set(search_query.get());
    };
    Effect::new(move |_| {
        if !show_quick_add.get() {
            return;
        }
        // Load options for new and restored drafts.
        if token.get().is_some() {
            leptos::task::spawn_local(async move {
                if let Ok(list) = fetch_breweries_api().await
                    && !breweries.is_disposed()
                {
                    set_breweries.set(list);
                }
            });
        }
    });

    let on_photo_change = move |ev: leptos::ev::Event| {
        if submitting.get() {
            return;
        }
        let input = event_target::<web_sys::HtmlInputElement>(&ev);
        let file = input.files().and_then(|files| files.get(0));
        // Allow selecting the same file again after removing it or a validation error.
        input.set_value("");
        let Some(file) = file else {
            return;
        };
        photo_generation.update(|value| *value = value.wrapping_add(1));
        let generation = photo_generation.get_untracked();
        let owner = token.get_untracked();
        set_selected_photo.set(None);
        set_reading_photo.set(false);
        set_photo_error.set(None);
        let format = match validate_photo_file(&file.type_(), &file.name(), file.size() as u64) {
            Ok(format) => format,
            Err(message) => {
                set_photo_error.set(Some(message));
                return;
            }
        };
        set_reading_photo.set(true);
        leptos::task::spawn_local(async move {
            let bytes = JsFuture::from(file.array_buffer()).await;
            if photo_generation.try_get_untracked() != Some(generation)
                || token.try_get_untracked().flatten() != owner
            {
                return;
            }
            match bytes {
                Ok(buffer) => {
                    let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
                    // HEIC/HEIF browser decoding varies. Keep the original bounded
                    // bytes for the server and show its JPEG thumbnail after saving.
                    let preview = if format.browser_previewable() {
                        ObjectUrl::from_blob(&file).ok()
                    } else {
                        None
                    };
                    set_selected_photo.set(Some(Arc::new(SelectedPhoto {
                        bytes,
                        mime: format.mime().to_string(),
                        name: file.name(),
                        preview,
                    })));
                }
                Err(_) => {
                    set_photo_error.set(Some("Fekk ikkje lese biletet. Vel det på nytt.".into()))
                }
            }
            set_reading_photo.set(false);
        });
    };

    let on_retry_photo = move |_| {
        if submitting.get() {
            return;
        }
        let (Some(tok), Some(id), Some(photo)) =
            (token.get(), saved_tasting_id.get(), selected_photo.get())
        else {
            return;
        };
        let generation = photo_generation.get_untracked();
        set_submitting.set(true);
        set_photo_error.set(None);
        leptos::task::spawn_local(async move {
            let result = upload_tasting_photo(&tok, &id, &photo).await;
            if photo_generation.try_get_untracked() != Some(generation)
                || token.try_get_untracked().flatten().as_deref() != Some(&tok)
            {
                return;
            }
            match result {
                Ok(()) => {
                    set_selected_photo.set(None);
                    set_photo_uploaded.set(true);
                }
                Err(message) => set_photo_error.set(Some(message)),
            }
            set_submitting.set(false);
        });
    };

    let unavailable_group = move || {
        group_request.get().is_some()
            || group
                .get()
                .is_some_and(|g| !sessions.get().iter().any(|s| s.id == g.id))
    };
    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        // A saved tasting may only retry its photo; never POST it again.
        if submitting.get()
            || reading_photo.get()
            || saved_tasting_id.get().is_some()
            || unavailable_group()
        {
            return;
        }

        let beer = match selected_beer.get() {
            Some(b) => b,
            None => {
                set_error.set(Some("Please select a beer".into()));
                return;
            }
        };
        let score = match selected_score.get() {
            Some(s) => s,
            None => {
                set_error.set(Some("Please select a score".into()));
                return;
            }
        };
        let tok = match token.get() {
            Some(t) => t,
            None => {
                set_error.set(Some("Please log in to rate".into()));
                return;
            }
        };

        set_submitting.set(true);
        set_error.set(None);
        set_success.set(None);
        set_photo_error.set(None);

        let notes_val = notes.get();
        let key = submission.get_untracked();
        let destination = group
            .get_untracked()
            .map(|g| format!("Dagboka og {}", g.name))
            .unwrap_or_else(|| "Dagboka".into());
        let session_id = group.get_untracked().map(|s| s.id);
        let location_id = selected_location.get();
        let serving = selected_serving.get();
        let photo = selected_photo.get();
        let generation = photo_generation.get_untracked();

        leptos::task::spawn_local(async move {
            match submit_tasting(
                &tok,
                &beer.id,
                score,
                serving.as_deref(),
                if notes_val.is_empty() {
                    None
                } else {
                    Some(&notes_val)
                },
                location_id.as_deref(),
                session_id.as_deref(),
                key,
            )
            .await
            {
                Ok(created) => {
                    if photo_generation.try_get_untracked() != Some(generation)
                        || token.try_get_untracked().flatten().as_deref() != Some(&tok)
                    {
                        return;
                    }
                    set_saved_tasting_id.set(Some(created.id.clone()));
                    submission.set(uuid::Uuid::new_v4());
                    clear_link.run(());
                    window().scroll_to_with_x_and_y(0.0, 0.0);
                    set_success.set(Some(format!(
                        "{} · {score} av 10 · {destination}",
                        beer.name
                    )));
                    if let Some(id) = &location_id {
                        last_place.set(
                            locations
                                .get_untracked()
                                .into_iter()
                                .find(|loc| &loc.id == id)
                                .map(|loc| (loc.id, loc.name))
                                .or_else(|| {
                                    last_place.get_untracked().filter(|(prev, _)| prev == id)
                                }),
                        );
                    }
                    set_selected_beer.set(None);
                    set_selected_score.set(None);
                    group.set(None);
                    panel.set(None);
                    location_search.set(String::new());
                    set_selected_location.set(None);
                    set_selected_serving.set(None);
                    set_notes.set(String::new());
                    set_search_query.set(String::new());
                    if let Some(photo) = photo {
                        let result = upload_tasting_photo(&tok, &created.id, &photo).await;
                        if photo_generation.try_get_untracked() != Some(generation)
                            || token.try_get_untracked().flatten().as_deref() != Some(&tok)
                        {
                            return;
                        }
                        match result {
                            Ok(()) => {
                                set_selected_photo.set(None);
                                set_photo_uploaded.set(true);
                            }
                            Err(message) => set_photo_error.set(Some(message)),
                        }
                    }
                }
                Err(e) => {
                    if photo_generation.try_get_untracked() != Some(generation)
                        || token.try_get_untracked().flatten().as_deref() != Some(&tok)
                    {
                        return;
                    }
                    set_error.set(Some(e));
                }
            }
            set_submitting.set(false);
        });
    };

    view! {
        <div class="page journey" lang="nn">
            <h1>{move || if token.get().is_some() && success.get().is_some() {"Smaking lagra"} else {"Registrer"}}</h1>

            {move || {
                if token.get().is_none() {
                    Some(view! { <p class="login-prompt"><a on:click=move |_| mark_guest_draft_for_login() href=move || format!("/login?next={}", js_sys::encode_uri_component(&format!("{}{}", location.pathname.get(), if location.search.get().is_empty() { String::new() } else { format!("?{}", location.search.get()) })))>"Logg inn for å registrere smakinga"</a></p> })
                } else {
                    None
                }
            }}

            {move || success.get().filter(|_| token.get().is_some()).map(|msg| view! {
                <div class="success" role="status">
                    <p>{msg}</p>
                    <Show when=move || !submitting.get()>
                        <a href="/tastings">"Sjå eller endre i dagboka"</a>
                    </Show>
                    {move || (submitting.get() && saved_tasting_id.get().is_some()).then(|| view! {
                        <p role="status">"Smakinga er lagra. Lastar opp biletet …"</p>
                    })}
                    {move || photo_uploaded.get().then(|| view! {
                        <p>"Biletet er lagra."</p>
                        {move || saved_tasting_id.get().map(|id| view! {
                            <AuthenticatedPhoto token=token tasting_id=id alt="Lagra bilete".to_string() />
                        })}
                    })}
                    {move || photo_error.get().map(|message| view! {
                        <div class="photo-error">
                            <p role="alert">"Smakinga er lagra. Opplastinga av biletet feila. "{message}</p>
                            {move || selected_photo.get().map(|photo| view! {
                                {photo_selection_preview(&photo, "Bilete som ventar på opplasting")}
                                <p>{photo.name.clone()}</p>
                            })}
                            <button type="button" disabled=move || submitting.get() on:click=on_retry_photo>"Prøv å laste opp biletet igjen"</button>
                            <button type="button" disabled=move || submitting.get() on:click=move |_| {
                                set_selected_photo.set(None); set_photo_error.set(None);
                            }>"Hald fram utan bilete"</button>
                        </div>
                    })}
                    <button class="btn-primary" type="button" disabled=move || submitting.get() || photo_error.get().is_some() on:click=move |_| {
                        set_success.set(None); set_saved_tasting_id.set(None);
                        set_selected_photo.set(None); set_photo_uploaded.set(false);
                    }>"Registrer ei til"</button>
                </div>
            })}
            {move || error.get().filter(|_|selected_beer.get().is_none()).map(|e| view! { <div class="error" role="alert">{e}</div> })}

            {move || loading_beer.get().then(|| view! { <p role="status">"Hentar ølet …"</p> })}

            {move || (group_request.get().is_some() && loading_groups.get()).then(||view!{<p role="status">"Kontrollerer gruppa …"</p>})}
            {move || group_offer.get().map(|target|view!{
                <section class="personal">
                    <h2>"Uferdig smaking"</h2>
                    <p>{format!("Vil du dele utkastet med {} når du lagrar? Notatet er privat.",target.name)}</p>
                    <button type="button" on:click=move |_|clear_link.run(())>"Hald fram utan å byte"</button>
                    <button type="button" on:click=move |_|{group.set(Some(target.clone()));clear_link.run(());}>"Bruk gruppa"</button>
                </section>
            })}
            {move || group.get().filter(|_|selected_beer.get().is_none() && group_offer.get().is_none()).map(|g|view!{
                <div class="group-destination"><strong>{g.name}</strong><button type="button" on:click=move |_|group.set(None)>"Fjern gruppe"</button></div>
            })}
            {move || pending.get().filter(|_| token.get().is_some()).map(|beer|view!{
                <section class="personal">
                    <h2>"Uferdig smaking"</h2>
                    <p>{format!("Du har eit utkast for {}. Skal du byte til {} frå {}?",selected_beer.get().map(|b|b.name).unwrap_or_else(||"eit nytt øl".into()),beer.name,beer.brewery_name)}</p>
                    <button on:click=move |_| {pending.set(None);clear_link.run(());}>"Hald fram med utkastet"</button>
                    <button on:click=move |_| {
                        reset_extras();
                        set_show_quick_add.set(false);
                        set_selected_beer.set(Some(beer.clone()));
                        pending.set(None);
                    }>"Forkast utkastet og byt øl"</button>
                </section>
            })}
            <Show when=move || token.get().is_some() && group_request.get().is_none() && success.get().is_none() && pending.get().is_none() && !loading_beer.get() && selected_beer.get().is_none()>
                <Show when=move || !show_quick_add.get()>
                    <Catalog token=token search=search_query set_search=set_search_query pick=Callback::new(choose) />
                    <button class="add-missing" type="button" on:click=on_show_quick_add>"＋ Legg til eit øl som manglar"</button>
                </Show>
                // Inline quick-add beer form
                {move || show_quick_add.get().then(|| view! {
                    <div class="quick-add-form">
                        <h4>"Nytt øl"</h4>
                        <div class="form-group">
                            <label for="quick-beer-name">"Ølnamn"</label>
                                    <input
                                type="text"
                                placeholder="Ølnamn"
                                id="quick-beer-name"
                                        prop:value=move || quick_beer_name.get()
                                on:input=move |ev| set_quick_beer_name.set(event_target_value(&ev))
                            />
                        </div>
                        <div class="form-group">
                            {move || {
                                if quick_new_brewery.get() {
                                    view! {
                                        <div class="inline-create">
                                            <label for="quick-brewery-name">"Bryggeri"</label>
                                    <input
                                                type="text"
                                                placeholder="Namn på nytt bryggeri"
                                                id="quick-brewery-name"
                                        prop:value=move || quick_brewery_name.get()
                                                on:input=move |ev| set_quick_brewery_name.set(event_target_value(&ev))
                                            />
                                            <button type="button" class="btn-text" on:click=move |_| set_quick_new_brewery.set(false)>"Avbryt"</button>
                                        </div>
                                    }.into_any()
                                } else {
                                    let brew_list = breweries.get();
                                    view! {
                                        <div class="inline-create">
                                            <label for="quick-beer-brewery">"Bryggeri"</label>
                                            <select id="quick-beer-brewery"
                                                prop:value=move || quick_brewery_id.get()
                                                on:change=move |ev| set_quick_brewery_id.set(event_target_value(&ev))
                                            >
                                                <option value="">"Vel bryggeri"</option>
                                                {brew_list.iter().map(|b| {
                                                    let id = b.id.clone();
                                                    let name = b.name.clone();
                                                    view! { <option selected=quick_brewery_id.get()==id value=id>{name}</option> }
                                                }).collect::<Vec<_>>()}
                                            </select>
                                            <button type="button" class="btn-text" on:click=move |_| set_quick_new_brewery.set(true)>"＋ Nytt"</button>
                                        </div>
                                    }.into_any()
                                }
                            }}
                        </div>
                        <div class="form-row">
                            <div class="form-group">
                                <label for="quick-beer-style">"Stil (valfritt)"</label>
                                    <input
                                    type="text"
                                    placeholder="Stil (valfritt)"
                                    id="quick-beer-style"
                                        prop:value=move || quick_style.get()
                                    on:input=move |ev| set_quick_style.set(event_target_value(&ev))
                                />
                            </div>
                            <div class="form-group">
                                <label for="quick-beer-abv">"Alkohol i % (valfritt)"</label>
                                    <input
                                    type="number"
                                    step="0.1" min="0" max="100"
                                    placeholder="ABV %"
                                    id="quick-beer-abv"
                                        prop:value=move || quick_abv.get()
                                    on:input=move |ev| set_quick_abv.set(event_target_value(&ev))
                                />
                            </div>
                        </div>
                        <div class="quick-add-actions">
                            <button type="button" class="btn-primary" on:click=on_quick_add_beer disabled=move || adding_beer.get()>
                                {move || if adding_beer.get() { "Legg til …" } else { "Legg til og vel" }}
                            </button>
                            <button type="button" class="btn-text" disabled=move ||adding_beer.get() on:click=move |_| {set_error.set(None);set_show_quick_add.set(false);}>"Avbryt"</button>
                        </div>
                    </div>
                })}


            </Show>
            <Show when=move || token.get().is_some() && group_request.get().is_none() && pending.get().is_none() && !loading_beer.get() && selected_beer.get().is_some()>
                <form class="quick-tasting" on:submit=on_submit>
                <fieldset disabled=move || submitting.get()>
                    {move || selected_beer.get().map(|beer|view!{
                        <div class="chosen">
                            <img src="/can.svg" alt="" />
                            <div class="beer-identity">
                                <strong>{beer.name.clone()}</strong>
                                <span>{beer.brewery_name.clone()}</span>
                                <small>{beer.description()}</small>
                            </div>
                            <button type="button" disabled=move || reading_photo.get() on:click=move |_| {
                                if !has_edits() || window().confirm_with_message("Forkaste utkastet og velje eit anna øl?").unwrap_or(false) {
                                    reset_extras();
                                    set_selected_beer.set(None);
                                    clear_link.run(());
                                }
                            }>"Byt øl"</button>
                        </div>
                    })}
                    <ScorePicker selected=selected_score set_score=set_selected_score />
                    <div class="extras">
                        {[(Panel::Photo,"Bilete","M2 7h5l2-3h6l2 3h5v14H2ZM16 13a4 4 0 1 1-8 0 4 4 0 1 1 8 0"),
                          (Panel::Place,"Stad","M12 22Q4 14 4 10a8 8 0 0 1 16 0Q20 14 12 22ZM15 10a3 3 0 1 1-6 0 3 3 0 0 1 6 0"),
                          (Panel::Note,"Notat","M4 4h16v12l-5 5H4ZM15 21v-5h5M8 9h8M8 13h5")]
                            .into_iter().map(|(key,label,path)|view!{
                                <button type="button" aria-expanded=move ||(panel.get()==Some(key)).to_string()
                                    on:click=move |_|panel.update(|p|*p=(*p!=Some(key)).then_some(key))>
                                    <svg viewBox="0 0 24 24" aria-hidden="true"><path d=path/></svg>
                                    {label}
                                    {move || match key {
                                        Panel::Photo=>selected_photo.get().is_some(),
                                        Panel::Place=>selected_location.get().is_some(),
                                        Panel::Note=>!notes.get().trim().is_empty(),
                                    }.then_some(" ✓")}
                                </button>
                            }).collect_view()}
                    </div>
                    <div hidden=move || panel.get()!=Some(Panel::Photo)>
                        <fieldset class="tasting-photo-picker" disabled=move || submitting.get() || reading_photo.get()>
                            <legend>"Bilete"</legend>
                            <p id="photo-help" class="hint">"JPEG, PNG, WebP, HEIC eller HEIF opp til 12 MiB. HEIC og HEIF blir viste etter lagring."</p>
                            <div class="photo-inputs">
                                <div class="form-group">
                                    <label for="tasting-camera">"Ta bilete"</label>
                                    <input id="tasting-camera" type="file" accept="image/*"
                                        capture="environment" aria-describedby="photo-help" on:change=on_photo_change />
                                </div>
                                <div class="form-group">
                                    <label for="tasting-photo-file">"Vel frå biblioteket"</label>
                                    <input id="tasting-photo-file" type="file" accept="image/jpeg,image/png,image/webp,image/heic,image/heif,.jpg,.jpeg,.png,.webp,.heic,.heif"
                                        aria-describedby="photo-help" on:change=on_photo_change />
                                </div>
                            </div>
                            <p class="hint">"Viss kameraet ikkje opnar seg, kan du velje eit bilete frå mobilen."</p>
                            {move || reading_photo.get().then(|| view! { <p role="status">"Les biletet …"</p> })}
                            {move || selected_photo.get().map(|photo| view! {
                                <div class="selected-photo">
                                    {photo_selection_preview(&photo, "Valt bilete")}
                                    <p>{photo.name.clone()}</p>
                                    <button type="button" on:click=move |_| {
                                        photo_generation.update(|value| *value = value.wrapping_add(1));
                                        set_selected_photo.set(None); set_photo_error.set(None);
                                    }>"Fjern biletet"</button>
                                </div>
                            })}
                            {move || photo_error.get().map(|message| view! { <p class="error" role="alert">{message}</p> })}
                        </fieldset>

                    </div>
                    <div hidden=move || panel.get()!=Some(Panel::Place)>
                        {move ||last_place.get().map(|(id,name)|view!{
                            <button type="button" on:click=move |_|set_selected_location.set(Some(id.clone()))>{format!("Sist brukt · {name}")}</button>
                        })}
                        // Location picker
                        <div class="form-group">
                            <label for="location-search">"Finn ein stad"</label>
                            <input id="location-search" type="search" on:keydown=move |ev| {if ev.key()=="Enter"{ev.prevent_default();}} placeholder="Søk på namn eller by" prop:value=move || location_search.get() on:input=move |ev| location_search.set(event_target_value(&ev)) />
                            <p class="muted">"Stadene i lista er felles. Berre du ser kvar du smakte ølet."</p>
                            <Show when=move || location_loading.get()><p role="status">"Søkjer …"</p></Show>
                            {move ||location_error.get().map(|msg|view!{<p role="alert">{msg}</p>})}
                            <label for="tasting-location">"Vel stad"</label>
                            <select id="tasting-location" disabled=move ||location_loading.get()
                                prop:value=move || selected_location.get().unwrap_or_default()
                                on:change=move |ev| {
                                    let val = event_target_value(&ev);
                                    set_selected_location.set(if val.is_empty() { None } else { Some(val) });
                                }
                            >
                                <option value="">"Ingen stad"</option>
                                {move || locations.get().iter().map(|loc| {
                                    view! {
                                        <option value={loc.id.clone()} selected=selected_location.get().as_ref()==Some(&loc.id)>
                                            {{
                                                let city = loc.metadata["city"].as_str().unwrap_or("");
                                                let country = loc.metadata["country"].as_str().unwrap_or("");
                                                let geography = [city, country].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
                                                format!("{} ({})", loc.name, if geography.is_empty() { &loc.location_type } else { &geography })
                                            }}
                                        </option>
                                    }
                                }).collect::<Vec<_>>()}
                            </select>
                        </div>
                    </div>
                    <div hidden=move || panel.get()!=Some(Panel::Note)>
                        <label for="tasting-notes">"Privat notat"</label>
                        <textarea id="tasting-notes" rows="3" prop:value=move ||notes.get() on:input=move |ev|set_notes.set(event_target_value(&ev))></textarea>
                    </div>
                    <label class="journey-select">"Servering"
                        <select on:change=move |ev| {
                            let v=event_target_value(&ev);
                            set_selected_serving.set((!v.is_empty()).then_some(v));
                        }>
                            <option value="">"Valfritt"</option>
                            {SERVING_STYLES.iter().map(|(key,label)|view!{<option value=*key selected=move ||selected_serving.get().as_deref()==Some(*key)>{*label}</option>}).collect_view()}
                        </select>
                    </label>
                    <Show when=move || !sessions.get().is_empty() || group.get().is_some()>
                        <label class="journey-select">"Gruppe"
                            <select on:change=move |ev| {
                                let id=event_target_value(&ev);
                                group.set(sessions.get().into_iter().find(|s|s.id==id));
                            }>
                                <option value="" selected=move ||group.get().is_none()>"Inga gruppe"</option>
                                {move || {
                                    let mut rows=sessions.get();
                                    if let Some(s)=active_session.get(){rows.sort_by_key(|row|row.id!=s.id);}
                                    rows.into_iter().map(|s|view!{<option value=s.id.clone() selected=group.get().is_some_and(|g|g.id==s.id)>{s.name}</option>}).collect_view()
                                }}
                                {move ||group.get().filter(|g|!sessions.get().iter().any(|s|s.id==g.id)).map(|g|view!{<option value=g.id selected=true disabled=true>{g.name}" (utilgjengeleg)"</option>})}
                            </select>
                        </label>
                    </Show>
                    {move ||group_error.get().then(||view!{<p role="status">"Fekk ikkje henta gruppene dine."</p>})}
                    <div class="save-bar">
                        {move ||error.get().map(|msg|view!{<p role="alert">{msg}" "<a href="/tastings">"Dagbok"</a></p>})}
                        <small>{move || if loading_groups.get() && group.get().is_some() {
                            "Kontrollerer gruppa …".into()
                        } else if unavailable_group() {
                            "Gruppa er utilgjengeleg. Vel ei anna eller lagre utan gruppe.".into()
                        } else {
                            group.get().map(|g|format!("Deler øl, poeng, tid og servering med {}.",g.name)).unwrap_or_else(||"Inga gruppe. Siste poeng tel i fellessnittet.".into())
                        }}</small>
                        <button type="submit" class="btn-primary" disabled=move || selected_score.get().is_none() || submitting.get() || reading_photo.get() || unavailable_group()>
                            {move || if submitting.get() {"Lagrar …"} else if reading_photo.get() {"Les biletet …"} else {"Lagre smaking"}}
                        </button>
                    </div>
                </fieldset>
                </form>
            </Show>
        </div>
    }
}

#[component]
fn ScorePicker(
    selected: ReadSignal<Option<i32>>,
    set_score: WriteSignal<Option<i32>>,
) -> impl IntoView {
    view! {
        <fieldset class="points">
            <legend>"Dine poeng"<span>{move ||selected.get().map(|s|format!("{s} av 10")).unwrap_or_else(||"Vel 0–10".into())}</span></legend>
            <div>{(0..=10).map(|n|view!{
                <button type="button" aria-pressed=move ||(selected.get()==Some(n)).to_string()
                    on:click=move |_|set_score.set(Some(n))>{n}</button>
            }).collect_view()}</div>
        </fieldset>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Photo,
    Place,
    Note,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveSession {
    pub id: String,
    pub name: String,
}

/// Clear the active session from localStorage.
pub fn clear_persisted_session() {
    if let Some(storage) = web_sys::window()
        .and_then(|w| w.local_storage().ok())
        .flatten()
    {
        let _ = storage.remove_item("open_tappd_session_id");
        let _ = storage.remove_item("open_tappd_session_name");
    }
}

async fn fetch_locations(
    token: &str,
    search: &str,
    selected: Option<&str>,
) -> Result<Vec<LocationItem>, String> {
    let resp = gloo_net::http::Request::get(&format!(
        "/api/locations?limit=100&search={}",
        js_sys::encode_uri_component(search)
            .as_string()
            .unwrap_or_default()
    ))
    .header("Authorization", &format!("Bearer {token}"))
    .send()
    .await
    .map_err(|e| format!("Network error: {e}"))?;

    if resp.ok() {
        let mut rows = resp
            .json::<Vec<LocationItem>>()
            .await
            .map_err(|e| format!("Parse error: {e}"))?;
        if let Some(id) = selected.filter(|id| !rows.iter().any(|r| r.id == *id)) {
            let selected = gloo_net::http::Request::get(&format!("/api/locations/{id}"))
                .header("Authorization", &format!("Bearer {token}"))
                .send()
                .await
                .map_err(|_| "Could not load the saved venue. Your draft is preserved.")?;
            if selected.ok() {
                rows.insert(
                    0,
                    selected
                        .json::<LocationItem>()
                        .await
                        .map_err(|_| "Could not read the saved venue.")?,
                );
            }
        }
        Ok(rows)
    } else {
        Err("Fekk ikkje henta stader. Prøv igjen.".into())
    }
}

async fn fetch_active_sessions(token: &str) -> Result<Vec<ActiveSession>, String> {
    let resp = gloo_net::http::Request::get("/api/tasting-sessions?active_only=true&limit=50")
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;

    if resp.ok() {
        resp.json::<Vec<ActiveSession>>()
            .await
            .map_err(|e| format!("Parse error: {e}"))
    } else {
        Err("Could not load tasting sessions. Your draft is preserved; try again.".into())
    }
}

async fn submit_tasting(
    token: &str,
    beer_id: &str,
    score: i32,
    serving_style: Option<&str>,
    notes: Option<&str>,
    location_id: Option<&str>,
    session_id: Option<&str>,
    submission_id: uuid::Uuid,
) -> Result<TastingCreated, String> {
    let mut body = serde_json::json!({
        "beer_id": beer_id,
        "submission_id": submission_id,
        "score": score,
    });
    if let Some(s) = serving_style {
        body["serving_style"] = serde_json::Value::String(s.to_string());
    }
    if let Some(n) = notes {
        body["notes"] = serde_json::Value::String(n.to_string());
    }
    if let Some(lid) = location_id {
        body["location_id"] = serde_json::Value::String(lid.to_string());
    }
    if let Some(sid) = session_id {
        body["session_id"] = serde_json::Value::String(sid.to_string());
    }

    let resp = gloo_net::http::Request::post("/api/tastings")
        .header("Content-Type", "application/json")
        .header("Authorization", &format!("Bearer {token}"))
        .body(body.to_string())
        .map_err(|e| format!("Request error: {e}"))?
        .send()
        .await
        .map_err(|_| "Fekk ikkje stadfesta lagringa. Prøv igjen med same utkast.")?;

    if resp.ok() {
        resp.json::<TastingCreated>()
            .await
            .map_err(|_| "Fekk ikkje stadfesta lagringa. Prøv igjen med same utkast.".to_owned())
    } else if resp.status() == 409 {
        Err(
            "Smakinga er allereie lagra med andre opplysningar. Sjå dagboka før du gjer endringar."
                .into(),
        )
    } else {
        let data: serde_json::Value = resp
            .json()
            .await
            .unwrap_or(serde_json::json!({"error": "Failed to submit"}));
        Err(data["error"]
            .as_str()
            .unwrap_or("Failed to submit tasting")
            .to_string())
    }
}

// --- API helpers for inline beer creation ---

async fn fetch_breweries_api() -> Result<Vec<BreweryOption>, String> {
    let resp = gloo_net::http::Request::get("/api/breweries")
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;

    if resp.ok() {
        resp.json::<Vec<BreweryOption>>()
            .await
            .map_err(|e| format!("Parse error: {e}"))
    } else {
        Err("Failed to fetch breweries".to_string())
    }
}

async fn create_brewery_api(token: &str, name: &str) -> Result<String, String> {
    let body = serde_json::json!({ "name": name });

    let resp = gloo_net::http::Request::post("/api/breweries")
        .header("Content-Type", "application/json")
        .header("Authorization", &format!("Bearer {token}"))
        .body(body.to_string())
        .map_err(|e| format!("Request error: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;

    if resp.ok() {
        let data: serde_json::Value = resp.json().await.map_err(|e| format!("Parse error: {e}"))?;
        data["id"]
            .as_str()
            .map(|s| s.to_string())
            .ok_or_else(|| "No ID in response".to_string())
    } else {
        let data: serde_json::Value = resp.json().await.unwrap_or_default();
        Err(data["error"]
            .as_str()
            .unwrap_or("Failed to create brewery")
            .to_string())
    }
}

async fn create_beer_api(
    token: &str,
    brewery_id: &str,
    name: &str,
    style: Option<&str>,
    abv: Option<f64>,
) -> Result<Beer, String> {
    let mut body = serde_json::json!({
        "brewery_id": brewery_id,
        "name": name,
    });
    if let Some(s) = style {
        body["style"] = serde_json::Value::String(s.to_string());
    }
    if let Some(a) = abv {
        body["abv"] = serde_json::json!(a);
    }

    let resp = gloo_net::http::Request::post("/api/beers")
        .header("Content-Type", "application/json")
        .header("Authorization", &format!("Bearer {token}"))
        .body(body.to_string())
        .map_err(|e| format!("Request error: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;

    if resp.ok() {
        resp.json::<Beer>()
            .await
            .map_err(|e| format!("Parse error: {e}"))
    } else {
        let data: serde_json::Value = resp.json().await.unwrap_or_default();
        Err(data["error"]
            .as_str()
            .unwrap_or("Failed to create beer")
            .to_string())
    }
}

// Drafts contain private notes. Keep them within this browser tab and clear on logout.
const DRAFT_PREFIX: &str = "open_tappd_tasting_draft:";
const GUEST_TRANSFER: &str = "open_tappd_tasting_guest_login";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct TastingDraft {
    search: String,
    group: Option<ActiveSession>,
    submission_id: Option<uuid::Uuid>,
    beer: Option<Beer>,
    score: Option<i32>,
    serving: Option<String>,
    location: Option<String>,
    notes: String,
    quick_add: bool,
    beer_name: String,
    brewery_id: String,
    new_brewery: bool,
    brewery_name: String,
    style: String,
    abv: String,
}

fn draft_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok().flatten()
}

fn tasting_draft_key(token: Option<&str>) -> String {
    // Read the public subject claim solely as a storage namespace. Never store a token.
    let subject = token
        .and_then(|token| token.split('.').nth(1))
        .and_then(decode_base64url)
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|claims| claims.get("sub")?.as_str().map(str::to_string));
    format!("{DRAFT_PREFIX}{}", subject.as_deref().unwrap_or("guest"))
}

fn decode_base64url(input: &str) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    let (mut buffer, mut bits) = (0_u32, 0_u32);
    for ch in input.bytes() {
        let value = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push((buffer >> bits) as u8);
        }
    }
    Some(output)
}

fn mark_guest_draft_for_login() {
    if let Some(storage) = draft_storage() {
        let _ = storage.set_item(GUEST_TRANSFER, "yes");
    }
}

fn load_draft(key: &str) -> Option<TastingDraft> {
    let storage = draft_storage()?;
    let raw = storage.get_item(key).ok().flatten();
    if key != format!("{DRAFT_PREFIX}guest")
        && storage.get_item(GUEST_TRANSFER).ok().flatten().is_some()
    {
        let _ = storage.remove_item(GUEST_TRANSFER);
        let guest_key = format!("{DRAFT_PREFIX}guest");
        let guest = storage.get_item(&guest_key).ok().flatten();
        let _ = storage.remove_item(&guest_key);
        // A signed-out page saves an empty guest draft too. Never let that
        // replace this account's existing work after reauthentication.
        return raw
            .or(guest)
            .and_then(|raw| serde_json::from_str(&raw).ok());
    }
    raw.and_then(|raw| serde_json::from_str(&raw).ok())
}

fn save_draft(key: &str, draft: &TastingDraft) {
    if let (Some(storage), Ok(raw)) = (draft_storage(), serde_json::to_string(draft)) {
        let _ = storage.set_item(key, &raw);
    }
}

pub fn clear_tasting_drafts() {
    if let Some(storage) = draft_storage() {
        let keys: Vec<_> = (0..storage.length().unwrap_or(0))
            .filter_map(|index| storage.key(index).ok().flatten())
            .filter(|key| key.starts_with(DRAFT_PREFIX) || key == GUEST_TRANSFER)
            .collect();
        for key in keys {
            let _ = storage.remove_item(&key);
        }
    }
}

async fn fetch_beer(id: &str) -> Result<Beer, String> {
    let response =
        gloo_net::http::Request::get(&format!("/api/beers/{}", js_sys::encode_uri_component(id)))
            .send()
            .await
            .map_err(|e| format!("Could not load selected beer: {e}"))?;
    if response.ok() {
        response
            .json()
            .await
            .map_err(|e| format!("Could not read selected beer: {e}"))
    } else {
        Err("Fann ikkje ølet. Søk på nytt eller vel eit anna øl.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_PHOTO_BYTES, PhotoFormat, decode_base64url, tasting_draft_key, validate_photo_file,
    };

    #[test]
    fn photo_selection_accepts_supported_formats_and_enforces_size_before_reading() {
        for mime in [
            "image/jpeg",
            "image/png",
            "image/webp",
            "image/heic",
            "image/heif",
        ] {
            assert!(validate_photo_file(mime, "photo", MAX_PHOTO_BYTES).is_ok());
            assert!(validate_photo_file(mime, "photo", 1).is_ok());
            assert!(validate_photo_file(mime, "photo", 0).is_err());
            assert!(validate_photo_file(mime, "photo", MAX_PHOTO_BYTES + 1).is_err());
        }
        for mime in [
            "image/heic-sequence",
            "image/heif-sequence",
            "image/gif",
            "image/svg+xml",
            "text/plain",
        ] {
            assert!(
                validate_photo_file(mime, "photo.heic", 1024).is_err(),
                "{mime}"
            );
        }
    }

    #[test]
    fn missing_mime_uses_case_insensitive_filename_extension_without_guessing_arbitrary_types() {
        for (filename, expected) in [
            ("camera.JPG", PhotoFormat::Jpeg),
            ("camera.jpeg", PhotoFormat::Jpeg),
            ("camera.PNG", PhotoFormat::Png),
            ("camera.webp", PhotoFormat::WebP),
            ("camera.HEIC", PhotoFormat::Heic),
            ("camera.HeIf", PhotoFormat::Heif),
        ] {
            assert_eq!(validate_photo_file("", filename, 100), Ok(expected));
        }
        for filename in [
            "photo",
            "photo.",
            "photo.heic.exe",
            "photo.gif",
            "photo.svg",
        ] {
            assert!(
                validate_photo_file("", filename, 100).is_err(),
                "{filename}"
            );
        }
        assert_eq!(
            validate_photo_file("IMAGE/HEIC", "camera", 100),
            Ok(PhotoFormat::Heic)
        );
        assert_eq!(
            validate_photo_file("image/jpeg", "camera.heic", 100),
            Ok(PhotoFormat::Jpeg)
        );
    }

    #[test]
    fn heic_is_uploaded_in_original_format_without_a_browser_preview() {
        for format in [PhotoFormat::Heic, PhotoFormat::Heif] {
            assert!(!format.browser_previewable());
            assert!(format.mime().starts_with("image/hei"));
        }
        for format in [PhotoFormat::Jpeg, PhotoFormat::Png, PhotoFormat::WebP] {
            assert!(format.browser_previewable());
        }
    }

    #[test]
    fn drafts_restore_submission_group_and_zero_without_requiring_new_fields() {
        let mut draft: super::TastingDraft = serde_json::from_value(serde_json::json!({
            "beer":{"id":"id","name":"Solsnu"}, "score":0, "location":"place", "serving":"can"
        }))
        .unwrap();
        assert!(draft.group.is_none() && draft.submission_id.is_none());
        let id = uuid::Uuid::new_v4();
        draft.submission_id = Some(id);
        draft.group = Some(super::ActiveSession {
            id: "g".into(),
            name: "Festival".into(),
        });
        let raw = serde_json::to_value(draft).unwrap();
        assert!(raw.get("photo").is_none());
        let restored: super::TastingDraft = serde_json::from_value(raw).unwrap();
        assert_eq!(restored.score, Some(0));
        assert_eq!(restored.submission_id, Some(id));
        assert_eq!(restored.location.as_deref(), Some("place"));
        assert_eq!(restored.serving.as_deref(), Some("can"));
        assert_eq!(restored.group.unwrap().id, "g");
    }

    #[test]
    fn drafts_are_scoped_by_subject_without_persisting_the_token() {
        let account_a = tasting_draft_key(Some("header.eyJzdWIiOiJ1c2VyLWEifQ.signature"));
        let account_b = tasting_draft_key(Some("header.eyJzdWIiOiJ1c2VyLWIifQ.signature"));
        assert_eq!(account_a, "open_tappd_tasting_draft:user-a");
        assert_ne!(account_a, account_b);
        assert_eq!(tasting_draft_key(None), "open_tappd_tasting_draft:guest");
        assert!(decode_base64url("!").is_none());
    }
}

const MAX_PHOTO_BYTES: u64 = 12 * 1024 * 1024;

struct SelectedPhoto {
    bytes: Vec<u8>,
    mime: String,
    name: String,
    preview: Option<ObjectUrl>,
}

fn photo_selection_preview(photo: &SelectedPhoto, alt: &'static str) -> AnyView {
    match &photo.preview {
        Some(preview) => view! {
            <img class="tasting-photo-preview" src=preview.as_str().to_string() alt=alt />
        }.into_any(),
        None => view! {
            <p class="photo-preview-unavailable" role="status">"Biletet er klart og blir vist etter lagring."</p>
        }.into_any(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PhotoFormat {
    Jpeg,
    Png,
    WebP,
    Heic,
    Heif,
}

impl PhotoFormat {
    fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::WebP => "image/webp",
            Self::Heic => "image/heic",
            Self::Heif => "image/heif",
        }
    }

    fn browser_previewable(self) -> bool {
        matches!(self, Self::Jpeg | Self::Png | Self::WebP)
    }
}

fn validate_photo_file(mime: &str, filename: &str, size: u64) -> Result<PhotoFormat, String> {
    if size == 0 {
        return Err("Tom fil. Vel eit anna bilete.".into());
    }
    if size > MAX_PHOTO_BYTES {
        return Err("Biletet er for stort. Grensa er 12 MiB.".into());
    }
    // Some native file providers omit MIME types, especially for HEIC/HEIF.
    // Only use the filename fallback for an omitted type; the server verifies bytes.
    let format = match mime.trim().to_ascii_lowercase().as_str() {
        "image/jpeg" => Some(PhotoFormat::Jpeg),
        "image/png" => Some(PhotoFormat::Png),
        "image/webp" => Some(PhotoFormat::WebP),
        "image/heic" => Some(PhotoFormat::Heic),
        "image/heif" => Some(PhotoFormat::Heif),
        "" => match filename
            .rsplit_once('.')
            .map(|(_, suffix)| suffix.to_ascii_lowercase())
            .as_deref()
        {
            Some("jpg" | "jpeg") => Some(PhotoFormat::Jpeg),
            Some("png") => Some(PhotoFormat::Png),
            Some("webp") => Some(PhotoFormat::WebP),
            Some("heic") => Some(PhotoFormat::Heic),
            Some("heif") => Some(PhotoFormat::Heif),
            _ => None,
        },
        _ => None,
    };
    format.ok_or_else(|| "Vel eit bilete i JPEG, PNG, WebP, HEIC eller HEIF.".to_string())
}

async fn upload_tasting_photo(
    token: &str,
    tasting_id: &str,
    photo: &SelectedPhoto,
) -> Result<(), String> {
    let response = gloo_net::http::Request::put(&format!("/api/tastings/{tasting_id}/photo"))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", &photo.mime)
        .body(js_sys::Uint8Array::from(photo.bytes.as_slice()))
        .map_err(|_| "Klarte ikkje gjere klart biletet. Prøv igjen.".to_string())?
        .send()
        .await
        .map_err(|_| "Ingen kontakt med tenaren. Prøv igjen.".to_string())?;
    if response.ok() {
        return Ok(());
    }
    let status = response.status();
    let data: serde_json::Value = response.json().await.unwrap_or_default();
    Err(data["error"]
        .as_str()
        .unwrap_or(if status == 413 {
            "Biletet er for stort. Grensa er 12 MiB."
        } else {
            "Fekk ikkje lasta opp biletet. Prøv igjen."
        })
        .to_string())
}
