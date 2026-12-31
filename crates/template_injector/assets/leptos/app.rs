//! The measures screen, in Leptos: a view over `measures.js`, where the arithmetic is.

use leptos::prelude::*;
use wasm_bindgen::prelude::*;

use crate::lepton;

/// The newest reading and the one before it, which the arrows compare.
#[derive(Clone)]
struct Readings {
    current: JsValue,
    previous: JsValue,
}

#[component]
pub fn App() -> impl IntoView {
    // Local: a JavaScript value stays on the thread it came from.
    let readings = RwSignal::new_local(None::<Readings>);

    let listener = Closure::new(move |current: JsValue| {
        readings.update(|readings| {
            let previous = readings
                .take()
                .map_or(JsValue::UNDEFINED, |readings| readings.current);
            *readings = Some(Readings { current, previous });
        });
    });
    lepton::subscribe(&listener);
    // For as long as the page lives: the screen is never taken down.
    listener.forget();

    view! {
        <div class="forme forme--registered">
            <nav class="rail" aria-label="views">
                <div class="rail__label">"forme"</div>
                <button class="rail__item" type="button" aria-current="page">
                    "measures"
                </button>
            </nav>
            <main class="bay">
                <h1 class="bay__title">"this machine"</h1>
                {move || match readings.get() {
                    None => view! { <Waiting /> }.into_any(),
                    Some(readings) => view! { <Measures readings /> }.into_any(),
                }}
            </main>
        </div>
    }
}

/// Shown before the core has published anything.
#[component]
fn Waiting() -> impl IntoView {
    view! {
        <table class="measures">
            <caption>"waiting for the core"</caption>
            <tbody>
                <tr>
                    <td colspan="3">"no reading yet"</td>
                </tr>
            </tbody>
        </table>
    }
}

#[component]
fn Measures(readings: Readings) -> impl IntoView {
    let late = lepton::exceeds_tolerance(&readings.current);
    let rows = lepton::rows(&readings.current, &readings.previous)
        .into_iter()
        .map(|row| {
            let label = row.label();
            let cast = match row.trend().as_deref() {
                _ if late && label == "round trip p50" => {
                    view! { <span class="out-of-tolerance">"out of tolerance"</span> }.into_any()
                }
                Some("rising") => "▲".into_any(),
                Some("falling") => "▼".into_any(),
                _ => ().into_any(),
            };
            view! {
                <tr>
                    <th scope="row">{label}</th>
                    <td class="measures__value" title=row.exact()>
                        {row.value()}
                    </td>
                    <td class="measures__cast">{cast}</td>
                </tr>
            }
        })
        .collect_view();

    view! {
        <table class="measures">
            <caption>"read through the shared channel"</caption>
            <thead>
                <tr>
                    <th scope="col">"measure"</th>
                    <th scope="col">"value"</th>
                    <th scope="col"></th>
                </tr>
            </thead>
            <tbody>{rows}</tbody>
        </table>
    }
}
