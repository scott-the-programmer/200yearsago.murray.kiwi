use chrono::NaiveDate;
use gloo_net::http::Request;
use gloo_timers::callback::Timeout;
use maud::{Markup, PreEscaped, html};
use paper::{Article, Edition};
use std::cell::RefCell;
use wasm_bindgen::{JsCast, prelude::*};
use web_sys::{Document, Element, HtmlDialogElement};

const KEY: &str = "200yearsago.saved.v1";
type Item = (NaiveDate, Article);
#[derive(Default)]
struct Reader {
    front: Vec<Item>,
    saved: Vec<Item>,
    open: Option<Item>,
    timer: Option<Timeout>,
}
thread_local! {static STATE:RefCell<Reader> = RefCell::new(Reader::default());}

fn window() -> web_sys::Window {
    web_sys::window().unwrap()
}
fn doc() -> Document {
    window().document().unwrap()
}
fn get(selector: &str) -> Element {
    doc().query_selector(selector).unwrap().unwrap()
}
fn dialog() -> HtmlDialogElement {
    get("dialog").unchecked_into()
}
fn set(selector: &str, markup: Markup) {
    get(selector).set_inner_html(&markup.into_string())
}
fn date_label(day: NaiveDate) -> String {
    day.format("%A, %-d %B %Y").to_string()
}
fn icon(id: &str) -> Markup {
    html! {svg aria-hidden="true" {use href=(format!("#{id}")){}}}
}
fn place(a: &Article) -> Markup {
    html! {
        div.place {(a.place) @if a.place!=a.country {", " (a.country)}}
    }
}
fn key(item: &Item) -> (NaiveDate, &str, &str) {
    (item.0, &item.1.title, &item.1.url)
}

impl Reader {
    fn save_button(&self, item: &Item, idx: &str, full: bool) -> Markup {
        let active = self.saved.iter().any(|x| key(x) == key(item));
        let label = if active {
            "Remove from saved"
        } else {
            "Save article"
        };
        html! {
            button.save data-action="save" data-index=(idx) title=(label)
                aria-label=(format!("{label} — {}",item.1.title)) aria-pressed=(active) {
                (icon("bookmark"))
                @if full {span{(if active {"Saved"}else{"Save article"})}}
            }
        }
    }

    fn clipping(&self, i: usize) -> Markup {
        let item = &self.front[i];
        let a = &item.1;
        let limit = if i == 0 { 54 } else { 33 };
        let first = a.text.lines().next().unwrap_or_default();
        let excerpt = if first.split_whitespace().count() <= limit + 8 && first.len() > 110 {
            first.to_owned()
        } else {
            let mut words = a.text.split_whitespace();
            let mut short = words.by_ref().take(limit).collect::<Vec<_>>().join(" ");
            if words.next().is_some() {
                short.push('…')
            }
            short
        };
        html! {
            article.lead[i==0] {
                @if i==0 {
                    img src="/ship.webp" width="1774" height="887" alt="Illustration of a sailing ship leaving harbour"
                        data-action="read" data-index=(i);
                }
                (place(a))
                h2 {button data-action="read" data-index=(i) {(a.title)}}
                div.paper {(a.paper)}
                p lang=(a.lang) {(excerpt)}
                div.actions {
                    button data-action="read" data-index=(i) aria-label=(format!("Read article — {}",a.title)) {
                        "Read article" (icon("arrow"))
                    }
                    (self.save_button(item,&i.to_string(),false))
                }
            }
        }
    }

    fn render(&self) {
        let n = self.front.len();
        let count = if self.saved.is_empty() {
            String::new()
        } else {
            format!(" ({})", self.saved.len())
        };
        get("#count").set_text_content(Some(&count));
        if n == 0 {
            return;
        }
        set(
            "main",
            html! {
                section.front {
                    (self.clipping(0))
                    @for (start,side) in [(1,"left"),(2,"right")] {
                        @if n>start {
                            div class=(side) {
                                @for i in (start..n.min(5)).step_by(2) {(self.clipping(i))}
                            }
                        }
                    }
                }
                @if n>5 {
                    h2.more {"Further Dispatches"}
                    section.extra {@for i in 5..n {(self.clipping(i))}}
                }
            },
        )
    }

    fn show_saved(&mut self) {
        self.open = None;
        show(html! {
            h2 #dialogTitle {"Saved articles"}
            div.savedList {
                @if self.saved.is_empty() {
                    p {"Select the bookmark beside an article to keep it here, even after tomorrow’s edition arrives."}
                }
                @for (i,(day,a)) in self.saved.iter().enumerate() {
                    div {
                        button data-action="saved-read" data-index=(i) {
                            (a.title) small {(a.paper) " · " (date_label(*day))}
                        }
                        (self.save_button(&self.saved[i],&format!("s{i}"),false))
                    }
                }
            }
        });
    }

    fn read(&mut self, item: Item, from_saved: bool) {
        let (day, a) = &item;
        show(html! {
            article.reading {
                @if from_saved {button.back data-action="saved" {"← Saved articles"}}
                (place(a))
                h2 #dialogTitle {(a.title)}
                div.paper {(a.paper)}
                div.credit {(date_label(*day)) " · " (a.kind)}
                @for line in a.text.lines().filter(|l|!l.is_empty()) {p lang=(a.lang) {(line)}}
                div.actions {
                    @if a.url.starts_with("https://") {
                        a href=(a.url) target="_blank" rel="noopener noreferrer" {"View source ↗"}
                    }
                    (self.save_button(&item,if from_saved {"back"} else {"open"},true))
                }
            }
        });
        self.open = Some(item);
    }

    fn save(&mut self, idx: &str) {
        let item = match idx {
            "open" | "back" => self.open.clone(),
            s if s.starts_with('s') => s[1..]
                .parse::<usize>()
                .ok()
                .and_then(|i| self.saved.get(i).cloned()),
            s => s
                .parse::<usize>()
                .ok()
                .and_then(|i| self.front.get(i).cloned()),
        };
        let Some(item) = item else { return };
        let mut changed = self.saved.clone();
        if let Some(i) = changed.iter().position(|x| key(x) == key(&item)) {
            changed.remove(i);
        } else {
            changed.insert(0, item.clone());
        }
        let storage = window().local_storage().ok().flatten();
        if !storage.is_some_and(|s| {
            s.set_item(KEY, &serde_json::to_string(&changed).unwrap())
                .is_ok()
        }) {
            let _ = window().alert_with_message(
                "Could not update saved articles. Check storage settings for this site.",
            );
            return;
        }
        self.saved = changed;
        self.render();
        if idx.starts_with('s') {
            self.show_saved()
        } else if matches!(idx, "open" | "back") {
            self.read(item, idx == "back")
        }
    }
}

fn show(body: Markup) {
    set("#content", body);
    let modal = dialog();
    if !modal.open() {
        let _ = modal.show_modal();
    }
    modal.set_scroll_top(0);
}

fn click(event: web_sys::Event) {
    let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
        return;
    };
    let Ok(Some(button)) = target.closest("button[id],[data-action]") else {
        return;
    };
    let action = button
        .get_attribute("data-action")
        .unwrap_or_else(|| button.id());
    let idx = button.get_attribute("data-index").unwrap_or_default();
    STATE.with_borrow_mut(|r| match action.as_str() {
        "about" | "sources" => show(PreEscaped(get("#notes").inner_html())),
        "printEdition" => {
            let _ = window().print();
        }
        "saved" => r.show_saved(),
        "save" => r.save(&idx),
        "read" | "saved-read" => {
            let saved = action == "saved-read";
            let group = if saved { &r.saved } else { &r.front };
            if let Some(item) = idx.parse::<usize>().ok().and_then(|i| group.get(i)) {
                r.read(item.clone(), saved);
            }
        }
        "retry" => load(),
        _ => {}
    });
}

async fn fetch() -> Result<Edition, gloo_net::Error> {
    Request::get("/api/today").send().await?.json().await
}

fn load() {
    wasm_bindgen_futures::spawn_local(async {
        let result = fetch().await;
        STATE.with_borrow_mut(|reader|{
            let mut refresh=60;
            reader.front.clear();
            match result {
                Ok(edition)=>{
                    refresh=edition.refresh_in;
                    let label=edition.date.map(date_label).unwrap_or_else(||"Leap Day".into());
                    get("#date").set_text_content(Some(&label));
                    doc().set_title(&format!("200 Years Ago — {label}"));
                    if let Some(day)=edition.date {
                        let _=get("#date").set_attribute("datetime",&day.to_string());
                        reader.front=edition.articles.into_iter().map(|a|(day,a)).collect();
                    }
                    if reader.front.is_empty(){
                        set("main",html!{p.message {"No edition is available for this date."}});
                        refresh=refresh.min(300);
                    }
                }
                Err(_)=>set("main",html!{p.message{"Today’s edition could not be delivered. " button data-action="retry" {"Try again"}}}),
            }
            reader.render();
            reader.timer=Some(Timeout::new(refresh*1000,load));
        });
    })
}

#[wasm_bindgen(start)]
pub fn start() {
    let handler = Closure::<dyn Fn(web_sys::Event)>::new(click);
    doc()
        .add_event_listener_with_callback("click", handler.as_ref().unchecked_ref())
        .unwrap();
    handler.forget();
    STATE.with_borrow_mut(|r| {
        r.saved = window()
            .local_storage()
            .ok()
            .flatten()
            .and_then(|s| s.get_item(KEY).ok().flatten())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        r.render();
    });
    load();
}
