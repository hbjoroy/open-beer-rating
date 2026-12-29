use super::product_scan::{LinkCode, Lookup, ProductScan};
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};
use serde::Deserialize;

pub(super) const PAGE_SIZE: usize = 20;

pub(super) fn page_number(raw: Option<String>) -> usize {
    raw.and_then(|value| value.parse::<usize>().ok())
        .filter(|page| *page > 0 && *page <= (i64::MAX as usize / PAGE_SIZE))
        .unwrap_or(1)
}

// Encode UTF-8 bytes, including reserved query characters, without browser-only APIs.
pub(super) fn query_encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

pub(super) fn list_url(path: &str, key: &str, value: &str, page: usize) -> String {
    if value.is_empty() {
        format!("{path}?page={page}")
    } else {
        format!("{path}?{key}={}&page={page}", query_encode(value))
    }
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub(crate) struct Beer {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub brewery_name: String,
    pub style: Option<String>,
    pub abv: Option<f64>,
}

impl Beer {
    pub fn description(&self) -> String {
        [
            self.style.clone(),
            self.abv.map(|n| format!("{n:.1} %").replace('.', ",")),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

#[derive(Clone, Deserialize)]
pub(super) struct LastTasting {
    pub beer_id: String,
    pub beer_name: String,
    pub brewery_name: String,
    pub score: i32,
    pub notes: Option<String>,
    pub tasted_at: String,
    pub location_id: Option<String>,
    pub location_name: Option<String>,
}

pub(super) async fn last_tasting(
    token: &str,
    beer: Option<&str>,
) -> Result<Option<LastTasting>, ()> {
    let mut url = "/api/tastings?limit=1".to_owned();
    if let Some(id) = beer {
        url.push_str(&format!("&beer_id={}", query_encode(id)));
    }
    let response = gloo_net::http::Request::get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .map_err(|_| ())?;
    if !response.ok() {
        return Err(());
    }
    Ok(response
        .json::<Vec<LastTasting>>()
        .await
        .map_err(|_| ())?
        .pop())
}

#[derive(Clone, Deserialize)]
struct PersonalScore {
    beer_id: String,
    score: i32,
}

async fn scores(token: &str, ids: &[String]) -> Result<Vec<PersonalScore>, ()> {
    let response = gloo_net::http::Request::post("/api/users/me/latest-scores")
        .header("Authorization", &format!("Bearer {token}"))
        .json(ids)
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
pub fn BeerListPage(token: ReadSignal<Option<String>>) -> impl IntoView {
    let query = use_query_map();
    let term = move || query.with(|q| q.get("q")).unwrap_or_default();
    let (search, set_search) = signal(untrack(term));
    Effect::new(move |_| set_search.set(term()));
    view! {
        <div class="page journey" lang="nn">
            <h1>"Finn øl"</h1>
            <Catalog token=token search=search set_search=set_search />
        </div>
    }
}

#[component]
pub(super) fn Catalog(
    token: ReadSignal<Option<String>>,
    search: ReadSignal<String>,
    set_search: WriteSignal<String>,
    #[prop(optional)] pick: Option<Callback<Beer>>,
    #[prop(optional)] add_missing: Option<Callback<()>>,
) -> impl IntoView {
    let query = use_query_map();
    let location = leptos_router::hooks::use_location();
    let navigate = use_navigate();
    let picker_page = RwSignal::new(1usize);
    let page = move || {
        if pick.is_some() {
            picker_page.get()
        } else {
            page_number(query.with(|q| q.get("page")))
        }
    };
    let change = move |value: String, number| {
        if pick.is_some() {
            picker_page.set(number);
            set_search.set(value);
        } else {
            navigate(
                &list_url(&location.pathname.get_untracked(), "q", &value, number),
                leptos_router::NavigateOptions {
                    replace: true,
                    scroll: false,
                    ..Default::default()
                },
            );
        }
    };
    let state = RwSignal::new(Lookup::Idle);
    let input = change.clone();
    let refresh = RwSignal::new(0u32);
    let generation = RwSignal::new(0u64);
    let results = RwSignal::new(None);
    Effect::new(move |_| {
        refresh.get();
        let text = search.get();
        let number = page();
        generation.update(|g| *g += 1);
        let current = generation.get_untracked();
        results.set(None);
        leptos::task::spawn_local(async move {
            if !text.is_empty() {
                gloo_timers::future::TimeoutFuture::new(220).await;
                if generation.try_get_untracked() != Some(current) {
                    return;
                }
            }
            let response = fetch_beers(text.trim().to_owned(), number).await;
            if generation.try_get_untracked() == Some(current) {
                results.set(Some(response));
            }
        });
    });
    let change = StoredValue::new_local(change);
    view! {
        <div class="find-field">
            <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/></svg>
            <input type="search" aria-label="Søk etter øl, bryggeri eller stil" placeholder="Øl, bryggeri eller stil" maxlength="200"
                prop:value=move || search.get() on:input=move |ev| {
                    match state.get_untracked() {
                        Lookup::Match(_)|Lookup::Message(_)=>state.set(Lookup::Idle),
                        Lookup::Unknown(mut info) if !info.manual=>{info.manual=true;state.set(Lookup::Unknown(info));}
                        _=>{}
                    }
                    input(event_target_value(&ev),1);
                } />
        </div>
        <ProductScan state token search find=Callback::new(move |value|change.with_value(|go|go(value,1)))/>
        <Show when=move ||matches!(state.get(),Lookup::Idle) && pick.is_none() && token.get().is_some() && search.get().is_empty() && page()==1>
            <RecentBeer token=token />
        </Show>
        {move ||match state.get(){
            Lookup::Match(beer)=>view!{<BeerRows beers=vec![beer] token pick q=search.get_untracked() number=untrack(page) state/>}.into_any(),
            Lookup::Busy=>().into_any(),
            Lookup::Unknown(info) if !info.manual=>{
                let beers=info.result.candidates;
                if beers.is_empty(){().into_any()}else{
                    view!{<BeerRows beers token pick q=search.get_untracked() number=untrack(page) state/>}.into_any()
                }
            }
            _=>match results.get() {
            None => view!{<p role="status">"Søkjer …"</p>}.into_any(),
            Some(Err(message)) => view!{<p role="alert">{message}</p><button on:click=move |_| refresh.update(|n|*n+=1)>"Prøv igjen"</button>}.into_any(),
            Some(Ok(mut beers)) => {
                let next = beers.len()>PAGE_SIZE;
                beers.truncate(PAGE_SIZE);
                let number = untrack(page);
                let q = search.get_untracked();
                let title = if beers.is_empty() {"Ingen treff"} else if !q.is_empty() {"Søkjetreff"} else if pick.is_some() {"Vel øl"} else {"Øl i katalogen"};
                view!{
                    <div class="result-heading"><h2 role="status">{title}</h2>
                        {(pick.is_none() && token.get().is_some() && !matches!(state.get(),Lookup::Unknown(_))).then(||view!{<a href="/beers/new">"Legg til øl"</a>})}
                    </div>
                    {if beers.is_empty() {view!{<p>"Prøv ein del av namnet eller søk på bryggeriet."</p>}.into_any()} else {
                        view!{<BeerRows beers=beers token=token pick=pick q=q number=number state/>}.into_any()
                    }}
                    {(next || number>1).then(||view!{
                        <nav class="journey-pages" aria-label="Sider">
                            <button disabled=number==1 on:click=move |_| change.with_value(|go|go(search.get(),number-1))>"Førre"</button>
                            <span>{format!("Side {number}")}</span>
                            <button disabled=!next on:click=move |_| change.with_value(|go|go(search.get(),number+1))>"Neste"</button>
                        </nav>
                    })}
                }.into_any()
            }
        }}}
        {add_missing.map(|add| view!{
            <Show when=move ||matches!(state.get(), Lookup::Idle | Lookup::Message(_))>
                <button class="add-missing" type="button" on:click=move |_|add.run(())>"＋ Legg til eit øl som manglar"</button>
            </Show>
        })}
    }
}

#[component]
fn RecentBeer(token: ReadSignal<Option<String>>) -> impl IntoView {
    let recent = LocalResource::new(move || {
        let auth = token.get();
        async move { last_tasting(&auth?, None).await.ok().flatten() }
    });
    view! {<Suspense>{move || recent.get().and_then(|v| (*v).clone()).map(|last| view!{
        <a class="last-beer" href=format!("/beers/{}",last.beer_id)>
            <span class="eyebrow">"Sist smakt"</span>
            <strong>{last.beer_name}</strong>
            <span>{format!("{} · {} av 10",last.brewery_name,last.score)}</span>
            <b>{if last.notes.is_some() {"Sjå notatet →"} else {"Sjå ølet →"}}</b>
            <img alt="" src="/can.svg" />
        </a>
    })}</Suspense>}
}

#[component]
fn BeerRows(
    state: RwSignal<Lookup>,
    beers: Vec<Beer>,
    token: ReadSignal<Option<String>>,
    pick: Option<Callback<Beer>>,
    q: String,
    number: usize,
) -> impl IntoView {
    let ids = beers.iter().map(|b| b.id.clone()).collect::<Vec<_>>();
    let personal = LocalResource::new(move || {
        let auth = token.get();
        let ids = ids.clone();
        async move {
            match auth {
                Some(auth) if pick.is_none() => Some(scores(&auth, &ids).await),
                _ => None,
            }
        }
    });
    view! {
        <ul class="beer-rows">{beers.into_iter().map(|beer|{
            let id = beer.id.clone();
            let detail = list_url(&format!("/beers/{id}"),"q",&q,number);
            let add = format!("/tastings/new?beer={id}");
            let label = format!("Registrer {} frå {}",beer.name,beer.brewery_name);
            let identity = view!{
                <img alt="" src="/can.svg" style=format!("filter:hue-rotate({}deg)",id.bytes().next().unwrap_or(0) as u16 * 29 % 360)/>
                <span class="beer-identity"><strong>{beer.name.clone()}</strong>
                    <span>{beer.brewery_name.clone()}</span><small>{beer.description()}</small>
                </span>
            };
            let product=beer.clone();
            view!{<li>{match pick {
                Some(pick)=>view!{<button type="button" class="beer-hit" on:click=move |_|pick.run(beer.clone())>{identity}<span>"›"</span></button>}.into_any(),
                None=>view!{
                    <a class="beer-hit" href=detail>{identity}
                        <Suspense>{move || personal.get().and_then(|result|result.as_ref().as_ref().map(|result|{
                            let value = result.as_ref().ok().and_then(|list| list.iter().find(|row|row.beer_id==id));
                            view!{<span class="my-last">{value.map(|v|view!{<strong>{v.score}</strong>})}
                                {if result.is_err() {"Ukjent"} else if value.is_some() {"Du sist"} else {"Ikkje smakt"}}
                            </span>}
                        }))}</Suspense>
                    </a>
                    <a class="fast-add" aria-label=label href=add>"+"</a>
                }.into_any(),
            }}<LinkCode state token beer=product/></li>}
        }).collect_view()}</ul>
        <Suspense>{move || personal.get().is_some_and(|v|matches!(&*v,Some(Err(_)))).then(||view!{
            <p role="alert">"Fekk ikkje henta dine poeng. "<button on:click=move |_|personal.refetch()>"Prøv igjen"</button></p>
        })}</Suspense>
    }
}
async fn fetch_beers(search: String, page: usize) -> Result<Vec<Beer>, String> {
    let url = format!(
        "/api/beers?limit={}&offset={}&search={}",
        PAGE_SIZE + 1,
        (page - 1) * PAGE_SIZE,
        query_encode(&search)
    );
    let response = gloo_net::http::Request::get(&url)
        .send()
        .await
        .map_err(|_| "Ingen kontakt med tenaren.".to_string())?;
    if !response.ok() {
        return Err("Klarte ikkje å hente øla.".into());
    }
    response
        .json()
        .await
        .map_err(|_| "Klarte ikkje å lese øllista.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn query_round_trip_preserves_reserved_and_unicode_characters() {
        assert_eq!(
            list_url("/beers", "q", "Mikk øl & IPA+", 2),
            "/beers?q=Mikk%20%C3%B8l%20%26%20IPA%2B&page=2"
        );
    }
    #[test]
    fn invalid_or_overflowing_pages_start_at_first_page() {
        for value in ["0", "-1", "no", "18446744073709551615"] {
            assert_eq!(page_number(Some(value.into())), 1);
        }
        assert_eq!(page_number(Some("3".into())), 3);
    }
}
