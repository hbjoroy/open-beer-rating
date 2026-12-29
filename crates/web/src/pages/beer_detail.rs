use super::beer_list::{Beer, last_tasting, list_url, page_number, query_encode};
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;
use serde::Deserialize;

#[derive(Clone, Deserialize)]
struct BeerDetail {
    #[serde(flatten)]
    beer: Beer,
    description: Option<String>,
    average_score: Option<f64>,
    rating_count: i64,
    total_tastings: i64,
    brewery_city: Option<String>,
    brewery_country: Option<String>,
    #[serde(default)]
    product_sources: Vec<open_tappd_domain::codes::Source>,
}

impl BeerDetail {
    fn community(&self) -> String {
        let Some(average) = self.average_score else {
            return "Ingen vurderingar enno".to_owned();
        };
        let people = if self.rating_count == 1 {
            "person"
        } else {
            "personar"
        };
        let tastings = if self.total_tastings == 1 {
            "smaking"
        } else {
            "smakingar"
        };
        format!(
            "{average:.1} av 10 · {} {people} · {} {tastings}",
            self.rating_count, self.total_tastings
        )
        .replace('.', ",")
    }

    fn origin(&self) -> String {
        [
            Some(&self.beer.brewery_name),
            self.brewery_city.as_ref(),
            self.brewery_country.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

#[component]
pub fn BeerDetailPage(beer_id: String, token: ReadSignal<Option<String>>) -> impl IntoView {
    let query = use_query_map();
    let back = move || {
        query.with(|q| {
            list_url(
                "/beers",
                "q",
                &q.get("q").unwrap_or_default(),
                page_number(q.get("page")),
            )
        })
    };
    let id = query_encode(&beer_id);
    let tasting = format!("/tastings/new?beer={id}");
    let login = format!("/login?next={}", query_encode(&format!("/beers/{id}")));
    let detail = LocalResource::new(move || {
        let url = format!("/api/beers/{id}");
        async move {
            let response = gloo_net::http::Request::get(&url)
                .send()
                .await
                .map_err(|_| "Ingen kontakt med tenaren.")?;
            if !response.ok() {
                return Err("Fann ikkje ølet.");
            }
            response
                .json::<BeerDetail>()
                .await
                .map_err(|_| "Fekk ikkje lese ølet.")
        }
    });
    view! {
        <div class="page journey" lang="nn">
            <a class="back-link" href=back>"← Finn øl"</a>
            <Suspense fallback=move || view!{<p role="status">"Hentar øl …"</p>}>
                {move || detail.get().map(|result|match &*result {
                    Ok(row)=>{
                        let login = login.clone();
                        let beer = &row.beer;
                        let history = format!("/tastings?beer={}",beer.id);
                        let id = beer.id.clone();
                        view!{
                            <article class="beer-info">
                                <span class="eyebrow">{row.origin()}</span>
                                <h1>{beer.name.clone()}</h1>
                                <p>{beer.description()}</p>
                                {row.product_sources.iter().copied().map(super::product_scan::credit).collect_view()}
                            </article>
                            {move || if let Some(auth)=token.get(){
                                view!{
                                    <PersonalHistory auth=auth beer=id.clone() />
                                    <a class="history-link" href=history.clone()>"Alle smakingane mine av dette ølet →"</a>
                                }.into_any()
                            }else{view!{<a href=login.clone()>"Logg inn for å sjå dine smakingar"</a>}.into_any()}}
                            <section class="community">
                                <h2>"Fellessnitt"</h2>
                                <p>{row.community()}</p>
                                <small>"Siste poeng frå kvar person tel."</small>
                            </section>
                            {row.description.clone().map(|text|view!{<p>{text}</p>})}
                            <a class="btn-primary register-this" href=tasting.clone()>"＋ Registrer smaking"</a>
                        }.into_any()
                    },
                    Err(message)=>view!{<p role="alert">{*message}</p><button on:click=move |_|detail.refetch()>"Prøv igjen"</button>}.into_any()
                })}
            </Suspense>
        </div>
    }
}

#[component]
fn PersonalHistory(auth: String, beer: String) -> impl IntoView {
    let own = LocalResource::new(move || {
        let (auth, beer) = (auth.clone(), beer.clone());
        async move { last_tasting(&auth, Some(&beer)).await }
    });
    view! {
        <section class="personal">
            <Suspense fallback=move || view!{<p role="status">"Hentar di siste smaking …"</p>}>
                {move || own.get().map(|value| match &*value {
                    Ok(Some(last))=>{
                        let date = js_sys::Date::new(&last.tasted_at.clone().into()).to_locale_date_string("nn-NO",&wasm_bindgen::JsValue::UNDEFINED);
                        view!{
                            <h2>"Du sist"<crate::components::score_badge::ScoreBadge score=last.score/></h2>
                            <p>{String::from(date)}{last.location_name.as_ref().map(|n|format!(" · {n}"))}</p>
                            {last.notes.clone().map(|note|view!{<blockquote>{note}</blockquote>})}
                        }.into_any()
                    },
                    Ok(None)=>view!{<h2>"Ikkje smakt"</h2><p>"Du har ingen smakingar av dette ølet enno."</p>}.into_any(),
                    Err(())=>view!{<p role="alert">"Fekk ikkje henta smakingane dine."</p><button on:click=move |_|own.refetch()>"Prøv igjen"</button>}.into_any()
                })}
            </Suspense>
        </section>
    }
}
