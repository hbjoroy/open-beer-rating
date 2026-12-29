use super::beer_list::{Beer, query_encode};
use crate::components::scan::{PhotoScan, Scan, classify, origin};
use gloo_net::http::Request;
use leptos::prelude::*;
use open_tappd_domain::codes::Product;

#[derive(Clone, Default)]
pub(super) enum Lookup {
    #[default]
    Idle,
    Busy,
    Match(Beer),
    Unknown(String),
    Message(String),
}

async fn lookup(product: &Product) -> Result<Option<Beer>, ()> {
    let response = Request::post("/api/products/lookup")
        .json(product)
        .map_err(|_| ())?
        .send()
        .await
        .map_err(|_| ())?;
    if !response.ok() {
        return Err(());
    }
    response.json().await.map_err(|_| ())
}

#[component]
pub(super) fn ProductScan(
    state: RwSignal<Lookup>,
    search: ReadSignal<String>,
    find: Callback<String>,
    token: ReadSignal<Option<String>>,
) -> impl IntoView {
    let raw = RwSignal::new(String::new());
    let label = RwSignal::new(false);
    let navigate = leptos_router::hooks::use_navigate();
    let scan = Callback::new(move |value: String| {
        if matches!(state.get_untracked(), Lookup::Busy) {
            return;
        }
        raw.set(value.chars().take(2048).collect());
        let product = match classify(&value, &origin()) {
            Some(Scan::Group(code)) => {
                navigate(&format!("/sessions?code={code}"), Default::default());
                return;
            }
            Some(Scan::Product(product)) => product,
            None => {
                state.set(Lookup::Message(
                    "Ukjend kode. Sjekk tala eller søk på ølnamnet. Ingen lenkjer er opna.".into(),
                ));
                return;
            }
        };
        state.set(Lookup::Busy);
        leptos::task::spawn_local(async move {
            let result = lookup(&product).await;
            if !matches!(state.try_get_untracked(), Some(Lookup::Busy)) {
                return;
            }
            state.set(match (result, product) {
                (Ok(Some(beer)), _) => Lookup::Match(beer),
                (Ok(None), Product::Gtin(code)) => Lookup::Unknown(code),
                (Ok(None), _) => {
                    Lookup::Message("Dette ølet finst ikkje i katalogen. Prøv namnet.".into())
                }
                (Err(()), _) => Lookup::Message("Fekk ikkje slå opp koden. Prøv igjen.".into()),
            });
        });
    });
    let busy = move || matches!(state.get(), Lookup::Busy);
    view! {
        <details class="scan-panel">
            <summary>"Skann QR, strekkode eller etikett"</summary>
            <div class="scanner">
                <div class="scan-actions">
                    <button type="button" disabled=busy aria-pressed=move ||(!label.get()).to_string() on:click=move |_|{label.set(false);state.set(Lookup::Idle);}>"QR / strekkode"</button>
                    <button type="button" disabled=busy aria-pressed=move ||label.get().to_string() on:click=move |_|{label.set(true);state.set(Lookup::Idle);}>"Etikett"</button>
                </div>
                {move || if label.get(){
                    view!{
                        <small>"Les namnet lokalt om mobilen støttar det. Du kan òg lime inn tekst frå biletet i søkjefeltet over."</small>
                        <PhotoScan label=true on_read=Callback::new(move |value:String|find.run(value))/>
                        {move ||(!search.get().trim().is_empty()).then(||view!{
                            <a target="_blank" rel="noopener noreferrer" href=format!("https://www.google.com/search?q={}",query_encode(&search.get()))>
                                {format!("Søk på Google etter «{}» ↗",search.get())}
                            </a>
                        })}
                    }.into_any()
                }else{
                    view!{
                        <small>"Få med heile koden. Biletet blir på eininga."</small>
                        <PhotoScan on_read=scan on_start=Callback::new(move |()|{state.set(Lookup::Idle);raw.set(String::new());})/>
                        <form class="manual-scan" on:submit=move |ev|{ev.prevent_default();scan.run(raw.get_untracked());}>
                            <input aria-label="Strekkode eller lenkje" placeholder="Tal eller lenkje" required maxlength="2048" prop:value=move ||raw.get() disabled=busy on:input=move |ev|{raw.set(event_target_value(&ev));state.set(Lookup::Idle);}/>
                            <button type="submit" disabled=busy>"Slå opp"</button>
                        </form>
                    }.into_any()
                }}
            </div>
        </details>
        {move ||match state.get(){
            Lookup::Idle=>().into_any(),
            Lookup::Busy=>view!{<p role="status">"Slår opp …"</p>}.into_any(),
            Lookup::Message(text)=>view!{<p role="status">{text}</p>}.into_any(),
            Lookup::Match(_)=>view!{<div class="result-heading"><h2 role="status">"Treff på kode"</h2><button type="button" on:click=move |_|state.set(Lookup::Idle)>"Til søket"</button></div>}.into_any(),
            Lookup::Unknown(code)=>view!{<div class="group-destination"><p role="status">{format!("Ukjend strekkode {code}. ")}
                {if token.get().is_some(){"Søk etter ølet og vel «Knyt kode»."}else{"Logg inn for å knyte han til eit øl."}}</p>
                <button type="button" on:click=move |_|state.set(Lookup::Idle)>"Avbryt"</button>
            </div>}.into_any()
        }}
    }
}

#[component]
pub(super) fn LinkCode(
    state: RwSignal<Lookup>,
    token: ReadSignal<Option<String>>,
    beer: Beer,
) -> impl IntoView {
    let link = move |_| {
        let (Lookup::Unknown(code), Some(auth)) = (state.get_untracked(), token.get_untracked())
        else {
            return;
        };
        let question = format!(
            "Knyte {code} til {} frå {} ({}) for alle i Open Drinks?",
            beer.name,
            beer.brewery_name,
            beer.description()
        );
        if !window().confirm_with_message(&question).unwrap_or(false) {
            return;
        }
        state.set(Lookup::Busy);
        let url = format!("/api/beers/{}/gtins", beer.id);
        let beer = beer.clone();
        leptos::task::spawn_local(async move {
            let result = async {
                Request::put(&url)
                    .header("Authorization", &format!("Bearer {auth}"))
                    .json(&serde_json::json!({"gtin":code}))?
                    .send()
                    .await
            }
            .await;
            if !matches!(state.try_get_untracked(), Some(Lookup::Busy)) {
                return;
            }
            state.set(match result {
                Ok(r) if r.ok() => Lookup::Match(beer),
                Ok(r) if r.status() == 409 => {
                    Lookup::Message("Koden er knytt til eit anna øl. Slå opp på nytt.".into())
                }
                _ => Lookup::Message("Fekk ikkje knytt koden til ølet. Slå opp på nytt.".into()),
            });
        });
    };
    view! {
        <Show when=move ||matches!(state.get(),Lookup::Unknown(_)) && token.get().is_some()>
            <button type="button" class="link-code" on:click=link.clone()>"Knyt kode"</button>
        </Show>
    }
}
