use super::beer_list::{PAGE_SIZE, list_url, page_number, query_encode};
use crate::components::scan::{PhotoScan, QrCode, Scan, classify, origin};
use crate::pages::rate_beer::ActiveSession;
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;
use serde::{Deserialize, de::DeserializeOwned};

#[derive(Debug, Clone, Deserialize)]
struct SessionResponse {
    id: String,
    name: String,
    description: Option<String>,
    join_code: String,
    created_by: String,
    ended_at: Option<String>,
    participants: Option<Vec<ParticipantInfo>>,
}
#[derive(Debug, Clone, Deserialize)]
struct ParticipantInfo {
    username: String,
}
#[derive(Debug, Clone, Deserialize)]
struct SessionTasting {
    beer_id: String,
    beer_name: Option<String>,
    score: i32,
}

#[derive(Clone, Deserialize)]
struct Preview {
    name: String,
    started_at: String,
}

fn group_code(text: &str) -> Option<String> {
    match classify(text, &origin()) {
        Some(Scan::Group(code)) => Some(code),
        _ => None,
    }
}

#[component]
pub fn SessionBrowserPage(
    token: ReadSignal<Option<String>>,
    active_session: ReadSignal<Option<ActiveSession>>,
    set_active_session: WriteSignal<Option<ActiveSession>>,
) -> impl IntoView {
    let query = use_query_map();
    let page = Memo::new(move |_| page_number(query.with(|q| q.get("page"))));
    let (code, set_code) = signal(query.with_untracked(|q| q.get("code")).unwrap_or_default());
    Effect::new(move |_| {
        set_code.set(query.with(|q| q.get("code")).unwrap_or_default());
    });
    let (name, set_name) = signal(String::new());
    let (description, set_description) = signal(String::new());
    let (pending, set_pending) = signal(false);
    let (error, set_error) = signal(None::<String>);
    let (success, set_success) = signal(None::<String>);
    let (invitation, set_invitation) = signal(None::<SessionResponse>);
    let preview = RwSignal::new(None::<(String, Result<Preview, String>)>);
    let retry = RwSignal::new(0u32);
    let generation = RwSignal::new(0u64);
    let candidate = Memo::new(move |_| group_code(&code.get()));
    let navigate = leptos_router::hooks::use_navigate();
    let reset_code = Callback::new(move |()| {
        set_code.set(String::new());
        navigate(
            "/sessions",
            leptos_router::NavigateOptions {
                replace: true,
                ..Default::default()
            },
        );
    });
    Effect::new(move |_| {
        let auth = token.get();
        let value = candidate.get();
        retry.get();
        generation.update(|v| *v += 1);
        let current = generation.get_untracked();
        preview.set(None);
        let (Some(auth), Some(value)) = (auth, value) else {
            return;
        };
        leptos::task::spawn_local(async move {
            let result = post_json::<Preview>(
                &auth,
                "/api/tasting-sessions/preview",
                serde_json::json!({"code":value}),
            )
            .await;
            if generation.try_get_untracked() == Some(current) {
                preview.set(Some((value, result)));
            }
        });
    });
    let on_scan = Callback::new(move |raw: String| {
        if pending.get_untracked() {
            return;
        }
        set_success.set(None);
        set_invitation.set(None);
        if let Some(value) = group_code(&raw) {
            set_error.set(None);
            set_code.set(value);
        } else {
            set_code.set(String::new());
            set_error.set(Some(
                "Dette er ikkje ein invitasjon til Open Drinks. Prøv gruppekoden.".into(),
            ));
        }
    });
    let (refresh, set_refresh) = signal(0u32);
    Effect::new(move |_| {
        token.get();
        set_pending.set(false);
        set_error.set(None);
        set_success.set(None);
        set_invitation.set(None);
    });
    let sessions = LocalResource::new(move || {
        let token = token.get();
        let page = page.get();
        refresh.get();
        async move {
            match token {
                None => Ok(Vec::<SessionResponse>::new()),
                Some(token) => {
                    get_json(
                        &token,
                        &format!(
                            "/api/tasting-sessions?limit={}&offset={}",
                            PAGE_SIZE + 1,
                            (page - 1) * PAGE_SIZE
                        ),
                    )
                    .await
                }
            }
        }
    });
    let on_join = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if pending.get() {
            return;
        }
        let Some(auth) = token.get() else {
            return;
        };
        let Some((code, Ok(_))) = preview.get_untracked() else {
            return;
        };
        if candidate.get_untracked() != Some(code.clone()) {
            return;
        }
        set_pending.set(true);
        set_error.set(None);
        set_success.set(None);
        leptos::task::spawn_local(async move {
            let result = post_json::<SessionResponse>(
                &auth,
                "/api/tasting-sessions/join",
                serde_json::json!({"code": code}),
            )
            .await;
            if token.try_get_untracked().flatten().as_deref() != Some(&auth) {
                return;
            }
            match result {
                Ok(session) => {
                    reset_code.run(());
                    set_success.set(Some(format!("Du er med i {}.", session.name)));
                    set_invitation.set(Some(session));
                    set_refresh.update(|n| *n += 1);
                }
                Err(message) => set_error.set(Some(message)),
            }
            set_pending.set(false);
        });
    };
    let on_create = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if pending.get() {
            return;
        }
        let Some(auth) = token.get() else {
            return;
        };
        let name = name.get().trim().to_string();
        if name.is_empty() || name.chars().count() > 200 {
            set_error.set(Some("Bruk 1 til 200 teikn i gruppenamnet.".into()));
            return;
        }
        let description = description.get();
        set_pending.set(true);
        set_error.set(None);
        set_success.set(None);
        leptos::task::spawn_local(async move {
            let result = post_json::<SessionResponse>(&auth, "/api/tasting-sessions", serde_json::json!({"name": name, "description": description, "visibility": "participants"})).await;
            if token.try_get_untracked().flatten().as_deref() != Some(&auth) {
                return;
            }
            match result {
                Ok(session) => {
                    reset_code.run(());
                    set_success.set(Some(format!("Du har oppretta {}.", session.name)));
                    set_invitation.set(Some(session));
                    set_name.set(String::new());
                    set_description.set(String::new());
                    set_refresh.update(|n| *n += 1);
                }
                Err(message) => set_error.set(Some(message)),
            }
            set_pending.set(false);
        });
    };
    view! {
        <div class="page journey groups" lang="nn">
            <h1>"Grupper"</h1>
            {move || if token.get().is_none() {
                view! { <p class="login-prompt"><a href=format!("/login?next={}", query_encode(&list_url("/sessions", "code", &code.get(), page.get())))>"Logg inn for å bli med eller opprette ei gruppe"</a></p> }.into_any()
            } else {
                view! {
                    {move || success.get().map(|message| view! { <p role="status" class="success">{message}</p> })}
                    {move || invitation.get().map(|session| view! {
                        <section class="join-box">
                            <a class="btn-primary" href=format!("/tastings/new?group={}",session.id)>"Registrer i gruppa →"</a>
                            <a href="/tastings/new">"Registrer i eiga dagbok"</a>
                            <Invitation code=session.join_code />
                        </section>
                    })}
                    <form class="join-box" on:submit=on_join>
                        <h2>"Bli med i ei gruppe"</h2>
                        <label for="session-code">"Kode eller invitasjonslenkje"</label>
                        <input id="session-code" placeholder="ABC234" autocapitalize="characters" autocomplete="off" spellcheck="false" required maxlength="2048" prop:value=move || code.get() on:input=move |ev| {
                            set_error.set(None);set_success.set(None);set_invitation.set(None);
                            let text=event_target_value(&ev);
                            set_code.set(group_code(&text).unwrap_or(text));
                        } disabled=move || pending.get() />
                        {move ||error.get().map(|message|view!{<p role="alert" class="error">{message}</p>})}
                        {move || if let Some(value)=candidate.get(){
                            match preview.get().filter(|(key,_)| *key==value){
                                None=>view!{<p role="status">"Hentar invitasjon …"</p>}.into_any(),
                                Some((_,Err(e)))=>view!{<p role="alert">{e}</p><button type="button" on:click=move |_|retry.update(|n|*n+=1)>"Prøv igjen"</button>}.into_any(),
                                Some((_,Ok(info)))=>{
                                    let date=js_sys::Date::new(&info.started_at.into()).to_locale_string("nn-NO",&wasm_bindgen::JsValue::UNDEFINED);
                                    view!{
                                        <div role="status" class="invite-summary"><strong>{info.name}</strong><span>"Starta "{String::from(date)}</span></div>
                                        <p>"Dei andre kan sjå brukarnamnet ditt. Du vel sjølv kva smakingar du deler med gruppa. Notat er private."</p>
                                        <button type="submit" class="btn-primary" disabled=move ||pending.get()>"Bli med"</button>
                                        <button type="button" disabled=move ||pending.get() on:click=move |_|{set_error.set(None);reset_code.run(());}>"Avbryt"</button>
                                    }.into_any()
                                }
                            }
                        }else{
                            view!{
                                <small>{move ||if code.get().is_empty(){"Skriv seks teikn eller skann QR-koden."}else{"Bruk seks bokstavar eller tal, eller lim inn heile lenkja."}}</small>
                                <PhotoScan on_read=on_scan/>
                            }.into_any()
                        }}
                    </form>
                    <details><summary>"Opprett ei gruppe"</summary>
                        <form class="create-session-form" on:submit=on_create>
                            <label for="session-name">"Gruppenamn"</label>
                            <input id="session-name" required maxlength="200" prop:value=move || name.get() on:input=move |ev| set_name.set(event_target_value(&ev)) disabled=move || pending.get() />
                            <label for="session-description">"Om gruppa (valfritt)"</label>
                            <textarea id="session-description" rows="2" prop:value=move || description.get() on:input=move |ev| set_description.set(event_target_value(&ev)) disabled=move || pending.get()></textarea>
                            <button type="submit" disabled=move || pending.get()>"Opprett gruppe"</button>
                        </form>
                    </details>
                    <Show when=move || pending.get()><p role="status">"Lagrar …"</p></Show>
                    <h3>"Dine grupper"</h3>
                    <Suspense fallback=move || view! { <p role="status">"Hentar grupper …"</p> }>
                        {move || sessions.get().map(|result| match &*result {
                            Ok(list) => {
                                let has_next = list.len() > PAGE_SIZE;
                                view! { <div class="session-list">
                                    {list.is_empty().then(|| view! { <p class="empty">"Ingen grupper her enno."</p> })}
                                    {list.iter().take(PAGE_SIZE).cloned().map(|session| view! { <SessionCard session token active_session set_active_session refresh=set_refresh /> }).collect_view()}
                                    <nav class="pagination" aria-label="Gruppesider" hidden=page.get()==1 && !has_next>
                                        {(page.get() > 1).then(|| view! { <a href=list_url("/sessions", "code", &code.get(), page.get() - 1)>"Førre"</a> })}
                                        <span>{format!("Side {}", page.get())}</span>
                                        {has_next.then(|| view! { <a href=list_url("/sessions", "code", &code.get(), page.get() + 1)>"Neste"</a> })}
                                    </nav>
                                </div> }.into_any()
                            },
                            Err(message) => view! { <div><p role="alert" class="error">{message.clone()}</p><button on:click=move |_| set_refresh.update(|n| *n += 1)>"Prøv igjen"</button></div> }.into_any(),
                        })}
                    </Suspense>
                }.into_any()
            }}
        </div>
    }
}

#[component]
fn Invitation(code: String) -> impl IntoView {
    let path = format!("/sessions?code={}", query_encode(&code));
    let url = web_sys::window()
        .and_then(|window| window.location().origin().ok())
        .map(|origin| format!("{origin}{path}"))
        .unwrap_or(path);
    let visible = RwSignal::new(false);
    view! {
        <button type="button" aria-expanded=move ||visible.get().to_string() on:click=move |_|visible.update(|v|*v=!*v)>
            {move ||if visible.get(){"Gøym invitasjon"}else{"Vis QR og kode"}}
        </button>
        {move ||visible.get().then(||view!{
            <div class="session-invitation">
                <QrCode value=url.clone()/>
                <strong>{code.clone()}</strong>
                <a href=url.clone()>{url.clone()}</a>
            </div>
        })}
    }
}

#[component]
fn SessionCard(
    session: SessionResponse,
    token: ReadSignal<Option<String>>,
    active_session: ReadSignal<Option<ActiveSession>>,
    set_active_session: WriteSignal<Option<ActiveSession>>,
    refresh: WriteSignal<u32>,
) -> impl IntoView {
    let row = StoredValue::new(session.clone());
    let (pending, set_pending) = signal(false);
    let (error, set_error) = signal(None::<String>);
    let (confirm, set_confirm) = signal(None::<String>);
    let (show_results, set_show_results) = signal(false);
    let (result_page, set_result_page) = signal(1usize);
    let (result_refresh, set_result_refresh) = signal(0u32);
    let results = LocalResource::new(move || {
        let auth = token.get();
        let show = show_results.get();
        let page = result_page.get();
        result_refresh.get();
        let id = row.with_value(|row| row.id.clone());
        async move {
            if !show || auth.is_none() {
                return Ok(None);
            }
            let auth = auth.unwrap();
            let detail: SessionResponse =
                get_json(&auth, &format!("/api/tasting-sessions/{id}")).await?;
            let tastings: Vec<SessionTasting> = get_json(
                &auth,
                &format!(
                    "/api/tasting-sessions/{id}/tastings?limit={}&offset={}",
                    PAGE_SIZE + 1,
                    (page - 1) * PAGE_SIZE
                ),
            )
            .await?;
            Ok::<_, String>(Some((detail, tastings, page)))
        }
    });
    let on_select = move |_| {
        if pending.get() {
            return;
        }
        let Some(auth) = token.get() else {
            return;
        };
        set_pending.set(true);
        set_error.set(None);
        let id = row.with_value(|row| row.id.clone());
        leptos::task::spawn_local(async move {
            let result =
                get_json::<SessionResponse>(&auth, &format!("/api/tasting-sessions/{id}")).await;
            if token.try_get_untracked().flatten().as_deref() != Some(&auth) {
                return;
            }
            match result {
                Ok(session) if session.ended_at.is_none() => {
                    set_active_session.set(Some(ActiveSession {
                        id: session.id,
                        name: session.name,
                    }))
                }
                Ok(_) => {
                    set_error.set(Some("Gruppa er avslutta. Vel ei aktiv gruppe.".into()));
                    set_active_session.update(|current| {
                        if current.as_ref().is_some_and(|value| value.id == id) {
                            *current = None;
                        }
                    });
                    refresh.update(|n| *n += 1);
                }
                Err(message) => set_error.set(Some(message)),
            }
            set_pending.set(false);
        });
    };
    let on_confirm = move |_| {
        if pending.get() {
            return;
        }
        let Some(action) = confirm.get() else {
            return;
        };
        let Some(auth) = token.get() else {
            return;
        };
        let id = row.with_value(|row| row.id.clone());
        set_pending.set(true);
        set_error.set(None);
        leptos::task::spawn_local(async move {
            let result = post_empty(&auth, &format!("/api/tasting-sessions/{id}/{action}")).await;
            if token.try_get_untracked().flatten().as_deref() != Some(&auth) {
                return;
            }
            match result {
                Ok(()) => {
                    set_active_session.update(|current| {
                        if current.as_ref().is_some_and(|value| value.id == id) {
                            *current = None;
                        }
                    });
                    set_confirm.set(None);
                    refresh.update(|n| *n += 1);
                }
                Err(message) => set_error.set(Some(message)),
            }
            set_pending.set(false);
        });
    };
    let creator = Memo::new(move |_| {
        token
            .get()
            .and_then(|token| token_subject(&token))
            .is_some_and(|id| row.with_value(|row| row.created_by == id))
    });
    view! {
        <article class="session-card" aria-busy=move || pending.get().to_string()>
            <h3>{session.name}</h3>
            {session.ended_at.is_none().then(|| view!{<a class="btn-primary" href=format!("/tastings/new?group={}",session.id)>"Registrer i gruppa →"</a>})}
            <p class="status-badge">{if session.ended_at.is_none() { "Aktiv" } else { "Avslutta" }}</p>
            {session.description.map(|description| view! { <p>{description}</p> })}
            {session.ended_at.is_none().then(|| view! { <Invitation code=session.join_code /> })}
            {move || error.get().map(|message| view! { <p role="alert" class="error">{message}</p> })}
            {session.ended_at.is_none().then(|| view! {
                <button type="button" disabled=move || pending.get() on:click=on_select>
                    {move || if active_session.get().is_some_and(|selected| row.with_value(|row| selected.id == row.id)) { "Vald som forslag" } else { "Foreslå denne gruppa" }}
                </button>
            })}
            <Show when=move || !creator.get()>
                <button type="button" disabled=move || pending.get() on:click=move |_| { set_confirm.set(Some("leave".into())); set_error.set(None); }>"Forlat gruppa"</button>
            </Show>
            <Show when=move || creator.get() && row.with_value(|row| row.ended_at.is_none())>
                <button type="button" disabled=move || pending.get() on:click=move |_| { set_confirm.set(Some("end".into())); set_error.set(None); }>"Avslutt gruppa"</button>
            </Show>
            <div hidden=move || confirm.get().is_none()>
                <p>{move || if confirm.get().as_deref() == Some("end") { "Avslutte for alle? Ingen kan dele fleire smakingar i gruppa." } else { "Forlate gruppa? Du kan då ikkje dele nye smakingar her." }}</p>
                <button type="button" disabled=move || pending.get() on:click=on_confirm>"Stadfest"</button>
                <button type="button" disabled=move || pending.get() on:click=move |_| set_confirm.set(None)>"Avbryt"</button>
            </div>
            <Show when=move || pending.get()><p role="status">"Oppdaterer …"</p></Show>
            <button type="button" aria-expanded=move || show_results.get().to_string() on:click=move |_| set_show_results.update(|show| *show = !*show)>
                {move || if show_results.get() { "Gøym deltakarar og resultat" } else { "Vis deltakarar og resultat" }}
            </button>
            <Show when=move || show_results.get()>
                <Suspense fallback=move || view! { <p role="status">"Hentar resultat …"</p> }>
                    {move || results.get().map(|result| match &*result {
                        Ok(Some((detail, tastings, loaded_page))) => {
                            let has_next = tastings.len() > PAGE_SIZE;
                            let loaded_page = *loaded_page;
                            view! { <section class="session-results">
                                <h4>"Deltakarar"</h4>
                                <p>{detail.participants.as_ref().map(|participants| participants.iter().map(|participant| participant.username.clone()).collect::<Vec<_>>().join(", ")).filter(|names| !names.is_empty()).unwrap_or_else(|| "Deltakarlista er ikkje tilgjengeleg.".into())}</p>
                                <h4>"Smakingar"</h4>
                                {tastings.is_empty().then(|| view! { <p>"Ingen smakingar her enno."</p> })}
                                <ul>{tastings.iter().take(PAGE_SIZE).map(|tasting| view! { <li><a href=format!("/beers/{}", tasting.beer_id)>{tasting.beer_name.clone().unwrap_or_else(|| "Sjå ølet".into())}</a>" - "{format!("{}/10", tasting.score)}</li> }).collect_view()}</ul>
                                <nav aria-label="Resultatsider">
                                    <button type="button" disabled=loaded_page <= 1 on:click=move |_| set_result_page.set(loaded_page.saturating_sub(1).max(1))>"Førre"</button>
                                    <span>{format!("Side {loaded_page}")}</span>
                                    <button type="button" disabled=!has_next on:click=move |_| set_result_page.set(loaded_page + 1)>"Neste"</button>
                                </nav>
                            </section> }.into_any()
                        },
                        Ok(None) => ().into_any(),
                        Err(message) => view! { <div><p role="alert" class="error">{message.clone()}</p><button on:click=move |_| set_result_refresh.update(|n| *n += 1)>"Prøv igjen"</button></div> }.into_any(),
                    })}
                </Suspense>
            </Show>
        </article>
    }
}

// Display logic only. The API authorizes every session mutation.
fn token_subject(token: &str) -> Option<String> {
    let payload = token.split('.').nth(1)?.replace('-', "+").replace('_', "/");
    let padded = format!("{}{}", payload, "=".repeat((4 - payload.len() % 4) % 4));
    let decoded = web_sys::window()?.atob(&padded).ok()?;
    serde_json::from_str::<serde_json::Value>(&decoded).ok()?["sub"]
        .as_str()
        .map(str::to_string)
}

async fn checked(
    response: Result<gloo_net::http::Response, gloo_net::Error>,
) -> Result<gloo_net::http::Response, String> {
    let response =
        response.map_err(|_| "Fekk ikkje kontakt med tenaren. Prøv igjen.".to_string())?;
    if response.ok() {
        return Ok(response);
    }
    let data = response
        .json::<serde_json::Value>()
        .await
        .unwrap_or_default();
    Err(data["error"]
        .as_str()
        .unwrap_or("Førespurnaden feila. Prøv igjen.")
        .to_string())
}
async fn get_json<T: DeserializeOwned>(token: &str, url: &str) -> Result<T, String> {
    checked(
        gloo_net::http::Request::get(url)
            .header("Authorization", &format!("Bearer {token}"))
            .send()
            .await,
    )
    .await?
    .json()
    .await
    .map_err(|_| "Fekk ikkje lese svaret.".into())
}
async fn post_json<T: DeserializeOwned>(
    token: &str,
    url: &str,
    body: serde_json::Value,
) -> Result<T, String> {
    checked(
        gloo_net::http::Request::post(url)
            .header("Authorization", &format!("Bearer {token}"))
            .json(&body)
            .map_err(|error| error.to_string())?
            .send()
            .await,
    )
    .await?
    .json()
    .await
    .map_err(|_| "Fekk ikkje lese svaret.".into())
}
async fn post_empty(token: &str, url: &str) -> Result<(), String> {
    checked(
        gloo_net::http::Request::post(url)
            .header("Authorization", &format!("Bearer {token}"))
            .send()
            .await,
    )
    .await
    .map(|_| ())
}
