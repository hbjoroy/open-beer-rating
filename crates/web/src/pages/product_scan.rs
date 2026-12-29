use super::beer_list::{Beer, query_encode};
use crate::components::scan::{PhotoScan, Scan, classify, origin};
use gloo_net::http::Request;
use leptos::prelude::*;
use open_tappd_domain::codes::{Product, ProductHint, Source, retail_code};

#[derive(Clone, Default, serde::Deserialize)]
pub(super) struct Discovery {
    known: Option<Beer>,
    hints: Vec<ProductHint>,
    pub candidates: Vec<Beer>,
    unavailable: bool,
}

#[derive(Clone)]
pub(super) struct Unknown {
    code: String,
    pub result: Discovery,
    pub manual: bool,
}

impl Unknown {
    fn source(&self) -> Source {
        self.result
            .hints
            .first()
            .map(|h| h.source)
            .unwrap_or_default()
    }
}

async fn discover(code: &str, token: &str) -> Result<Discovery, ()> {
    let response = Request::post("/api/products/discover")
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({"gtin":code}))
        .map_err(|_| ())?
        .send()
        .await
        .map_err(|_| ())?;
    if !response.ok() {
        return Err(());
    }
    response.json().await.map_err(|_| ())
}

async fn resolve(product: Product, auth: Option<&str>) -> Lookup {
    if let (Product::Gtin(code), Some(token)) = (&product, auth) {
        match discover(code, token).await {
            Ok(Discovery {
                known: Some(beer), ..
            }) => return Lookup::Match(beer),
            Ok(result) => {
                return Lookup::Unknown(Unknown {
                    code: code.clone(),
                    manual: result.hints.is_empty(),
                    result,
                });
            }
            Err(()) => {} // Still try the local endpoint if discovery is down.
        }
    }
    match (lookup(&product).await, product) {
        (Ok(Some(beer)), _) => Lookup::Match(beer),
        (Ok(None), Product::Gtin(code)) => Lookup::Unknown(Unknown {
            code,
            manual: true,
            result: Discovery {
                unavailable: auth.is_some(),
                ..Default::default()
            },
        }),
        (Ok(None), _) => Lookup::Message("Dette ølet finst ikkje i katalogen. Prøv namnet.".into()),
        (Err(()), _) => Lookup::Message("Fekk ikkje slå opp koden. Prøv igjen.".into()),
    }
}

#[derive(Clone, Default)]
pub(super) enum Lookup {
    #[default]
    Idle,
    Busy,
    Match(Beer),
    Unknown(Unknown),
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
    let panel = NodeRef::<leptos::html::Details>::new();
    let raw = RwSignal::new(String::new());
    let label = RwSignal::new(false);
    Effect::new(move |_| {
        token.get();
        state.set(Lookup::Idle);
        raw.set(String::new());
    });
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
        let auth = token.get_untracked();
        leptos::task::spawn_local(async move {
            let result = resolve(product, auth.as_deref()).await;
            if !matches!(state.try_get_untracked(), Some(Lookup::Busy)) {
                return;
            }
            if auth != token.get_untracked() {
                state.set(Lookup::Idle);
                return;
            }
            if matches!(&result, Lookup::Match(_) | Lookup::Unknown(_))
                && let Some(panel) = panel.get_untracked()
            {
                let _ = panel.remove_attribute("open");
            }
            state.set(result);
        });
    });
    let busy = move || matches!(state.get(), Lookup::Busy);
    view! {
        <details class="scan-panel" node_ref=panel>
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
                        <small>{move ||if token.get().is_some(){"Ukjende strekkodar blir slått opp hos Open Food Facts og Kassalapp. Biletet blir på eininga."}else{"Logg inn for eksterne oppslag. Biletet blir på eininga."}}</small>
                        <fieldset class="scan-controls" disabled=busy>
                            <PhotoScan on_read=scan on_start=Callback::new(move |()|{state.set(Lookup::Idle);raw.set(String::new());})/>
                        </fieldset>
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
            Lookup::Unknown(info)=>view!{<Suggestions state token info/>}.into_any()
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
        let (Lookup::Unknown(info), Some(auth)) = (state.get_untracked(), token.get_untracked())
        else {
            return;
        };
        let source = info.source();
        let strength = if info
            .result
            .hints
            .iter()
            .filter_map(|hint| hint.abv)
            .any(|abv| beer.abv.is_some_and(|n| (n - abv).abs() > 0.05))
        {
            "Åtvaring! Alkoholstyrken er ulik. "
        } else if !info.result.hints.is_empty()
            && info.result.hints.iter().any(|hint| hint.abv.is_none())
        {
            "Kjelda manglar alkoholstyrke. Sjekk boksen. "
        } else {
            ""
        };
        let code = info.code;
        let question = format!(
            "{strength}Knyte {} til {} frå {} ({}) for alle i Open Drinks?",
            retail_code(&code),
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
                    .json(&serde_json::json!({"gtin":code,"source":source}))?
                    .send()
                    .await
            }
            .await;
            if !matches!(state.try_get_untracked(), Some(Lookup::Busy))
                || token.get_untracked().as_deref() != Some(&auth)
            {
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

pub(super) fn credit(source: Source) -> impl IntoView {
    match source {
        Source::Manual => ().into_any(),
        Source::Kassalapp => view! {
            <small>"Strekkodedata frå "<a href="https://kassal.app" rel="noopener noreferrer" target="_blank">"Kassalapp"</a></small>
        }.into_any(),
        Source::OpenFoodFacts => view! {
            <small>"Strekkodedata frå "<a href="https://world.openfoodfacts.org/" rel="noopener noreferrer" target="_blank">"Open Food Facts"</a>
                " · "<a href="https://opendatacommons.org/licenses/odbl/1-0/" rel="noopener noreferrer" target="_blank">"ODbL"</a>
            </small>
        }.into_any(),
    }
}

#[component]
fn Suggestions(
    state: RwSignal<Lookup>,
    token: ReadSignal<Option<String>>,
    info: Unknown,
) -> impl IntoView {
    let source = info.source();
    let code = info.code.clone();
    let missing = info.result.candidates.is_empty();
    let external = !info.result.hints.is_empty();
    let status = if !external {
        if info.result.unavailable {
            "Fekk ikkje sjekka alle kjeldene. Søk etter ølet eller prøv igjen."
        } else {
            "Ukjend strekkode. Søk i katalogen før du legg til eit nytt øl."
        }
    } else if info.manual {
        "Vel rett øl i søket og trykk «Knyt kode»."
    } else if missing {
        "Ingen sikre treff i katalogen. Søk på namnet eller legg til ølet."
    } else {
        "Sjekk variant og styrke mot etiketten."
    };
    let entries = info.result.hints.clone();
    let extra = info.clone();
    view! {
        <section class="discovery">
            <div class="result-heading">
                <span class="eyebrow">{format!("Kode {}",retail_code(&code))}</span>
                <button type="button" class="btn-text" on:click=move |_|state.set(Lookup::Idle)>"Avbryt"</button>
            </div>
            {entries.into_iter().map(|hint|{
                let details=[hint.brand,Some(hint.abv.map(|n|format!("{n} %").replace('.',",")).unwrap_or_else(||"Ukjend styrke".into()))].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                view!{<div><strong>{hint.name}</strong><p>{details}</p></div>}
            }).collect_view()}
            {credit(source)}
            <p role="status">{move || if token.get().is_some(){status}else{"Logg inn for å finne produktet og knyte koden til eit øl."}}</p>
            <div class="discovery-options">
                {(!info.manual).then(||view!{
                    <button type="button" class="btn-text" on:click=move |_|{
                        state.update(|s|if let Lookup::Unknown(info)=s{info.manual=true});
                        if let Some(field)=document().query_selector(".find-field input").ok().flatten(){
                            use wasm_bindgen::JsCast;
                            if let Ok(field)=field.dyn_into::<web_sys::HtmlInputElement>(){let _=field.focus();}
                        }
                    }>"Søk sjølv"</button>
                })}
                {move ||token.get().is_some().then(||view!{<CreateFromCode state token info=extra.clone()/>})}
            </div>
        </section>
        {(!info.manual && !missing).then(||view!{<h2>"Moglege treff"</h2>})}
    }
}

// Prefer a single matching local brewery name over a brand abbreviation.
// The editable field stays blank if the source supplied no brand.
fn brewery_name(brand: Option<&str>, candidates: &[Beer]) -> String {
    let Some(brand) = brand else {
        return String::new();
    };
    let prefix = brand.split_whitespace().next().unwrap_or("").to_lowercase();
    let mut matches = candidates
        .iter()
        .map(|beer| beer.brewery_name.as_str())
        .filter(|name| {
            prefix.chars().count() >= 3
                && name
                    .split_whitespace()
                    .next()
                    .is_some_and(|word| word.to_lowercase() == prefix)
        });
    match matches.next() {
        Some(name) if matches.all(|other| other == name) => name.to_owned(),
        _ => brand.to_owned(),
    }
}

#[component]
fn CreateFromCode(
    state: RwSignal<Lookup>,
    token: ReadSignal<Option<String>>,
    info: Unknown,
) -> impl IntoView {
    let source = info.source();
    let code = info.code;
    let hint = info.result.hints.first();
    let name = RwSignal::new(hint.map(|h| h.name.clone()).unwrap_or_default());
    let brewery = RwSignal::new(brewery_name(
        hint.and_then(|h| h.brand.as_deref()),
        &info.result.candidates,
    ));
    let style = RwSignal::new(hint.and_then(|h| h.style.clone()).unwrap_or_default());
    let abv = RwSignal::new(
        hint.and_then(|h| h.abv)
            .map(|n| n.to_string())
            .unwrap_or_default(),
    );
    let variants = (info.result.hints.len() > 1).then(|| {
        let options = info
            .result
            .hints
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let label = format!("{} · {}", h.name, h.brand.as_deref().unwrap_or_default());
                view! { <option value=i.to_string()>{label}</option> }
            })
            .collect_view();
        let change = move |ev| {
            let Ok(index) = event_target_value(&ev).parse::<usize>() else {
                return;
            };
            if let Some(h) = info.result.hints.get(index) {
                name.set(h.name.clone());
                brewery.set(brewery_name(h.brand.as_deref(), &info.result.candidates));
                style.set(h.style.clone().unwrap_or_default());
                abv.set(h.abv.map(|n| n.to_string()).unwrap_or_default());
            }
        };
        view! { <label>"Vel variant"<select on:change=change>{options}</select></label> }
    });
    let saving = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let create = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(auth) = token.get_untracked() else {
            return;
        };
        if saving.get_untracked() {
            return;
        }
        let strength = abv.get_untracked().replace(',', ".");
        let value = match strength.trim() {
            "" => None,
            text => match text.parse::<f64>() {
                Ok(n) if (0.0..=100.0).contains(&n) => Some(n),
                _ => {
                    error.set(Some("Bruk ein alkoholstyrke mellom 0 og 100.".into()));
                    return;
                }
            },
        };
        let payload = serde_json::json!({"gtin":code,"source":source,"name":name.get_untracked(),"brewery":brewery.get_untracked(),"style":style.get_untracked(),"abv":value});
        saving.set(true);
        error.set(None);
        leptos::task::spawn_local(async move {
            let result = create_product(&auth, &payload).await;
            if saving.is_disposed() || token.try_get_untracked().flatten() != Some(auth) {
                return;
            }
            saving.set(false);
            match result {
                Ok(beer) => state.set(Lookup::Match(beer)),
                Err(message) => error.set(Some(message)),
            }
        });
    };
    view! {
        <details>
            <summary>"Legg til nytt øl"</summary>
            <form class="scanner" on:submit=create>
                <small>"Sjekk opplysningane mot etiketten. Ølet og koplinga blir felles for alle."</small>
                {variants}
                <label>"Ølnamn"<input required maxlength="200" prop:value=move ||name.get() on:input=move |e|name.set(event_target_value(&e))/></label>
                <label>"Bryggeri"<input required maxlength="200" prop:value=move ||brewery.get() on:input=move |e|brewery.set(event_target_value(&e))/></label>
                <label>"Stil (valfritt)"<input maxlength="100" prop:value=move ||style.get() on:input=move |e|style.set(event_target_value(&e))/></label>
                <label>"Alkohol i % (valfritt)"<input inputmode="decimal" prop:value=move ||abv.get() on:input=move |e|abv.set(event_target_value(&e))/></label>
                {move ||error.get().map(|e|view!{<p role="alert">{e}</p>})}
                <button class="btn-primary" type="submit" disabled=move ||saving.get()>{move ||if saving.get(){"Lagrar …"}else{"Opprett øl og knyt kode"}}</button>
            </form>
        </details>
    }
}

async fn create_product(auth: &str, payload: &serde_json::Value) -> Result<Beer, String> {
    let failed = "Fekk ikkje lagra. Slå opp på nytt for å sjekke koden.";
    let response = Request::post("/api/products/create")
        .header("Authorization", &format!("Bearer {auth}"))
        .json(payload)
        .map_err(|_| failed)?
        .send()
        .await
        .map_err(|_| failed)?;
    if !response.ok() {
        let message = response
            .json::<serde_json::Value>()
            .await
            .unwrap_or_default();
        return Err(message["error"].as_str().unwrap_or(failed).into());
    }
    response.json().await.map_err(|_| failed.into())
}
