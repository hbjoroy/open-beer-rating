use leptos::prelude::*;
use open_tappd_domain::codes::{gtin, invitation};
use rxing::{BarcodeFormat, DecodeHints, MultiFormatWriter, Writer};
use url::Url;
use uuid::Uuid;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/src/components/scan.js")]
extern "C" {
    #[wasm_bindgen(catch, js_name=readPhoto)]
    async fn read_photo(file: web_sys::File, label: bool) -> Result<JsValue, JsValue>;
}

use open_tappd_domain::codes::Product;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scan {
    Group(String),
    Product(Product),
}

pub fn classify(raw: &str, origin: &str) -> Option<Scan> {
    let raw = raw.trim();
    if raw.len() > 2048 {
        return None;
    }
    if let Some(value) = gtin(raw) {
        return Some(Scan::Product(Product::Gtin(value)));
    }
    if let Some(code) = invitation(raw) {
        return Some(Scan::Group(code));
    }
    let url = Url::parse(raw).ok()?;
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let base = url.origin().ascii_serialization();
    let path = url.path().trim_end_matches('/');
    if base == origin || base == "https://open-drink.bjoroy.me" {
        if path == "/sessions" {
            let mut codes = url.query_pairs().filter(|(k, _)| k == "code");
            let value = invitation(&codes.next()?.1)?;
            return codes.next().is_none().then_some(Scan::Group(value));
        }
        return Some(Scan::Product(Product::Beer(
            Uuid::parse_str(path.strip_prefix("/beers/")?).ok()?,
        )));
    }
    if matches!(
        base.as_str(),
        "https://untappd.com" | "https://www.untappd.com"
    ) {
        let slug = path.strip_prefix("/b/")?;
        let id = slug.rsplit('/').next()?.parse::<i64>().ok()?;
        return (id > 0).then_some(Scan::Product(Product::Untappd(id)));
    }
    if base == "https://id.gs1.org" {
        return Some(Scan::Product(Product::Gtin(gtin(
            path.strip_prefix("/01/")?.split('/').next()?,
        )?)));
    }
    None
}

fn decode(pixels: Vec<u8>, width: u32, height: u32) -> Option<String> {
    use BarcodeFormat::{EAN_8, EAN_13, QR_CODE, UPC_A};
    if width == 0
        || height == 0
        || width > 1440
        || height > 1440
        || pixels.len() != (width * height) as usize
    {
        return None;
    }
    let mut hints = DecodeHints {
        PossibleFormats: Some([QR_CODE, EAN_8, EAN_13, UPC_A].into_iter().collect()),
        ..Default::default()
    };
    rxing::helpers::detect_in_luma_with_hints(pixels, width, height, None, &mut hints)
        .ok()
        .map(|result| result.getText().to_owned())
}

fn qr_path(value: &str) -> Option<(String, String)> {
    use std::fmt::Write;
    let matrix = MultiFormatWriter
        .encode(value, &BarcodeFormat::QR_CODE, 1, 1)
        .ok()?;
    let mut path = String::new();
    for y in 0..matrix.height() {
        for x in 0..matrix.width() {
            if matrix.get(x, y) {
                write!(path, "M{x} {y}h1v1h-1z").ok()?;
            }
        }
    }
    Some((format!("0 0 {} {}", matrix.width(), matrix.height()), path))
}

#[component]
pub fn QrCode(value: String) -> impl IntoView {
    qr_path(&value).map(|(bounds,path)|view!{
        <svg class="invite-qr" viewBox=bounds role="img" aria-label="QR-kode til gruppa" shape-rendering="crispEdges">
            <path d=path fill="black"/>
        </svg>
    })
}

#[component]
pub fn PhotoScan(
    on_read: Callback<String>,
    #[prop(optional)] label: bool,
    #[prop(optional)] on_start: Option<Callback<()>>,
) -> impl IntoView {
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let read = move |ev: leptos::ev::Event| {
        let input = event_target::<web_sys::HtmlInputElement>(&ev);
        let Some(file) = input.files().and_then(|files| files.get(0)) else {
            return;
        };
        input.set_value("");
        if busy.get_untracked() {
            return;
        }
        if let Some(start) = on_start {
            start.run(());
        }
        busy.set(true);
        error.set(None);
        leptos::task::spawn_local(async move {
            let decoded = read_photo(file, label).await;
            if busy.is_disposed() {
                return;
            }
            busy.set(false);
            let text = match decoded {
                Ok(text) if label => text.as_string().filter(|s| !s.trim().is_empty()),
                Ok(data) => {
                    let bytes = js_sys::Uint8Array::new(&data).to_vec();
                    let width = u16::from_be_bytes([bytes[0], bytes[1]]) as u32;
                    let height = (bytes.len() - 2) as u32 / width.max(1);
                    decode(bytes[2..].to_vec(), width, height)
                }
                Err(_) => {
                    error.set(Some(
                        "Fekk ikkje lese biletet. Prøv JPEG eller PNG under 20 MiB.".into(),
                    ));
                    return;
                }
            };
            match text {
                Some(text)=>on_read.run(text),
                None if label=>error.set(Some("Fekk ikkje lese tekst her. Kopier namnet frå biletet på mobilen eller skriv det inn.".into())),
                None=>error.set(Some("Fann ingen kode. Få med heile koden i godt lys, eller skriv han inn.".into())),
            }
        });
    };
    view! {
        <div class="scan-actions">
            <label>"Ta bilete"<input type="file" accept="image/*" capture="environment" on:change=read disabled=move ||busy.get()/></label>
            <label>"Vel bilete"<input type="file" accept="image/*" on:change=read disabled=move ||busy.get()/></label>
        </div>
        {move ||busy.get().then(||view!{<p role="status">"Les biletet …"</p>})}
        {move ||error.get().map(|e|view!{<p role="alert">{e}</p>})}
    }
}

pub fn origin() -> String {
    window().location().origin().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    const SITE: &str = "https://open-drink.bjoroy.me";
    #[test]
    fn only_understood_destinations_are_used() {
        assert_eq!(
            classify(&format!("{SITE}/sessions?code=abc-234"), SITE),
            Some(Scan::Group("ABC234".into()))
        );
        assert_eq!(
            classify("https://untappd.com/b/vik-solsnu/123", SITE),
            Some(Scan::Product(Product::Untappd(123)))
        );
        assert_eq!(
            classify("https://id.gs1.org/01/00036000291452", SITE),
            Some(Scan::Product(Product::Gtin("00036000291452".into())))
        );
        for bad in [
            "https://example.org/sessions?code=ABC234",
            "javascript:alert(1)",
            "https://untappd.com.example.org/b/123",
            "https://open-drink.bjoroy.me/sessions?code=123456&code=234567",
            "https://open-drink.bjoroy.me@evil.org/sessions?code=ABC234",
            "036000291459",
        ] {
            assert!(classify(bad, SITE).is_none(), "{bad}");
        }
    }

    #[test]
    fn qr_and_package_pixels_round_trip() {
        for (format, text) in [
            (
                BarcodeFormat::QR_CODE,
                "https://open-drink.bjoroy.me/sessions?code=ABC234",
            ),
            (BarcodeFormat::EAN_13, "4006381333931"),
            (BarcodeFormat::EAN_8, "96385074"),
        ] {
            let grid = MultiFormatWriter.encode(text, &format, 400, 400).unwrap();
            let mut pixels = Vec::new();
            for y in 0..grid.height() {
                for x in 0..grid.width() {
                    pixels.push(if grid.get(x, y) { 0 } else { 255 });
                }
            }
            assert_eq!(
                decode(pixels, grid.width(), grid.height()).as_deref(),
                Some(text)
            );
        }
        assert!(qr_path("https://open-drink.bjoroy.me/sessions?code=ABC234").is_some());
        assert!(decode(vec![255; 6400], 80, 80).is_none());
    }
}
