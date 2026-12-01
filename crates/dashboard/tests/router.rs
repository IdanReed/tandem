//! Router tests over an in-memory `DashboardData`: status codes, display
//! order, rendered numbers against `habits_domain::cards`, and HTML
//! snapshots (fixed clock) of the overview and three detail pages.

mod support;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use habits_dashboard::{ClockFn, DashboardData, Viewer, router};
use habits_domain::cards::{
    CardPreferences, HistorySquare, ShowHabitCards, show_habit, to_short_string,
};
use habits_domain::{jvm, recompute};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

use support::{Fixture, clock, fixture};

const ALICE: i64 = 1;
const BOB: i64 = 2;

fn app(f: &Fixture) -> Router {
    let clock: ClockFn = Arc::new(clock);
    router(Arc::new(f.data.clone()), clock)
}

struct Page {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

async fn get_with(app: &Router, uri: &str, viewer: Option<&str>, etag: Option<&str>) -> Page {
    let mut req = Request::builder().uri(uri);
    if let Some(etag) = etag {
        req = req.header(header::IF_NONE_MATCH, etag);
    }
    let mut req = req.body(Body::empty()).unwrap();
    if let Some(v) = viewer {
        req.extensions_mut().insert(Viewer(v.to_owned()));
    }
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    Page {
        status,
        headers,
        body: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

async fn get(app: &Router, uri: &str) -> Page {
    get_with(app, uri, None, None).await
}

/// The cards the detail page should show, computed straight from the data.
fn expected_cards(f: &Fixture, user: i64, uuid: &str, prefs: CardPreferences) -> ShowHabitCards {
    let state = f.data.state(user).unwrap();
    let habit = state.habits().into_iter().find(|h| h.uuid == uuid).unwrap();
    let entries = state.entries(uuid);
    let computed = recompute(&habit, &entries, clock());
    show_habit(&habit, &entries, &computed, clock(), prefs)
}

/// Text content of the element with `id`, up to the next tag.
fn text_by_id(html: &str, id: &str) -> String {
    let start = html
        .find(&format!("id=\"{id}\""))
        .unwrap_or_else(|| panic!("no #{id}"));
    let rest = &html[start..];
    let open = rest.find('>').unwrap() + 1;
    let rest = &rest[open..];
    // Skip an inline icon.
    let rest = match rest.strip_prefix("<svg") {
        Some(r) => &r[r.find("</svg>").unwrap() + 6..],
        None => rest,
    };
    rest[..rest.find('<').unwrap()].to_owned()
}

/// The JSON embedded in a `[data-chart=kind]` element.
fn chart_json(html: &str, kind: &str) -> Value {
    let marker = format!("data-chart=\"{kind}\"><script type=\"application/json\">");
    let start = html
        .find(&marker)
        .unwrap_or_else(|| panic!("no {kind} chart"))
        + marker.len();
    let end = start + html[start..].find("</script>").unwrap();
    serde_json::from_str(&html[start..end]).unwrap()
}

fn snapshot(name: &str, html: &str) {
    insta::with_settings!({
        filters => vec![(r"\?v=[0-9a-f]{12}", "?v=[hash]")],
        prepend_module_to_snapshot => false,
    }, {
        insta::assert_snapshot!(name, html);
    });
}

fn html_unescape(s: &str) -> String {
    s.replace("&#43;", "+")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn position(html: &str, needle: &str) -> usize {
    html.find(needle)
        .unwrap_or_else(|| panic!("{needle:?} not in page"))
}

#[tokio::test]
async fn overview_lists_both_users_in_upstream_display_order() {
    let f = fixture();
    let page = get(&app(&f), "/").await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(
        page.headers[header::CONTENT_TYPE],
        "text/html; charset=utf-8"
    );
    let html = &page.body;

    // Uncategorised first, then categories by name, then manual order.
    let order = [
        ">alice</h2>",
        r#"<span class="name">Read</span>"#,
        r#"<div class="cat">Fitness</div>"#,
        r#"<span class="name">Run</span>"#,
        r#"<span class="name">Soda</span>"#,
        r#"<div class="cat">Mind</div>"#,
        r#"<span class="name">Meditate</span>"#,
        r#"<span class="name">Wake up early</span>"#,
        r#"<span class="name">Floss</span>"#,
        ">bob</h2>",
        r#"<span class="name">Walk</span>"#,
        r#"<span class="name">Journal</span>"#,
        r#"<span class="name">Stretch</span>"#,
    ];
    let positions: Vec<usize> = order.iter().map(|n| position(html, n)).collect();
    assert!(
        positions.windows(2).all(|w| w[0] < w[1]),
        "out of order: {positions:?}"
    );

    // Tombstoned habits are gone; archived ones are behind the toggle.
    assert!(!html.contains("Ghost"));
    assert!(html.contains(&format!(
        r#"<a class="row tv archived" href="/u/alice/h/{}""#,
        f.archived
    )));
    assert!(html.contains("Archived (1)"));
    assert!(html.contains(r#"<span class="count">5 habits</span>"#));

    // Rows link to their detail pages.
    assert!(html.contains(&format!(r#"href="/u/alice/h/{}""#, f.yes_no)));
    assert!(html.contains(&format!(r#"href="/u/bob/h/{}""#, f.walk)));

    // Today's state: Read was done today; Soda (AT_MOST) today is 0 cans.
    let read = &html[position(html, ">Read</span>")..];
    assert!(read.contains(r#"<span class="cell on" title="Mon, Nov 30, 2026: Done">"#));
    let soda = &html[position(html, ">Soda</span>")..];
    assert!(soda.contains(
        r#"<span class="cell num on" title="Mon, Nov 30, 2026: 0 cans"><span class="v">0</span>"#
    ));

    snapshot("overview", html);
}

#[tokio::test]
async fn overview_shows_the_viewer() {
    let f = fixture();
    let page = get_with(&app(&f), "/", Some("alice"), None).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.body
            .contains(r#"<div class="viewer" title="Signed in as alice">"#)
    );
    let anonymous = get(&app(&f), "/").await;
    assert!(!anonymous.body.contains("Signed in as"));
}

#[tokio::test]
async fn overview_scores_match_the_list_state() {
    let f = fixture();
    let html = get(&app(&f), "/").await.body;
    let cards = expected_cards(&f, ALICE, &f.yes_no, CardPreferences::default());
    let score = upstream_percent(cards.overview.score_today);
    let meditate = &html[position(&html, &format!("/h/{}", f.yes_no))..];
    assert!(
        meditate.contains(&format!(r#"title="Score {score}""#)),
        "{score}"
    );
}

fn upstream_percent(v: f32) -> String {
    format!("{}%", jvm::format_fixed(f64::from(v * 100.0), 0))
}

#[tokio::test]
async fn yes_no_detail_matches_cards() {
    let f = fixture();
    let page = get(&app(&f), &format!("/u/alice/h/{}", f.yes_no)).await;
    assert_eq!(page.status, StatusCode::OK);
    let html = &page.body;
    let cards = expected_cards(&f, ALICE, &f.yes_no, CardPreferences::default());

    // Subtitle.
    assert_eq!(text_by_id(html, "sub-frequency"), "3 times per week");
    assert_eq!(text_by_id(html, "sub-reminder"), "7:30 AM");
    assert_eq!(text_by_id(html, "sub-category"), "Mind");
    assert!(!html.contains("id=\"sub-target\""));
    assert!(html.contains("<p class=\"question\">Did you meditate this morning?</p>"));

    // Overview card: upstream's formatting of the card values.
    let o = &cards.overview;
    let pct = |v: f32| format!("{}%", jvm::format_fixed(f64::from(v * 100.0), 0));
    let diff = |v: f32| {
        let sign = if v >= 0.0 { "+" } else { "\u{2212}" };
        format!("{sign}{}", pct(v.abs()))
    };
    assert_eq!(text_by_id(html, "ov-score"), pct(o.score_today));
    assert_eq!(
        html_unescape(&text_by_id(html, "ov-month")),
        diff(o.score_month_diff)
    );
    assert_eq!(
        html_unescape(&text_by_id(html, "ov-year")),
        diff(o.score_year_diff)
    );
    assert_eq!(text_by_id(html, "ov-total"), o.total_count.to_string());
    assert_eq!(o.total_count, 44);
    // Yes/no habits have no target card (upstream ShowHabitView).
    assert!(!html.contains("id=\"target\""));

    // Notes card: the habit description.
    assert!(html.contains("<section class=\"card notes\" id=\"notes\"><p>Ten minutes, eyes closed.\nNo apps.</p></section>"));

    // Score chart: the card's buckets, oldest first.
    let score = chart_json(html, "score");
    assert_eq!(score["bucket"], 7);
    let values: Vec<f64> = cards.scores.scores.iter().rev().map(|s| s.value).collect();
    let got: Vec<f64> = score["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert_eq!(got, values);
    assert_eq!(score["labels"].as_array().unwrap().len(), values.len());

    // Bar chart: grouped sums ×1000, oldest first, with upstream captions.
    let bar = chart_json(html, "bar");
    assert_eq!(bar["bucket"], 7);
    let expected: Vec<i64> = cards
        .bar
        .entries
        .iter()
        .rev()
        .map(|e| i64::from(e.value))
        .collect();
    let got: Vec<i64> = bar["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_i64().unwrap())
        .collect();
    assert_eq!(got, expected);
    let texts: Vec<String> = cards
        .bar
        .entries
        .iter()
        .rev()
        .map(|e| to_short_string(f64::from(e.value) / 1000.0))
        .collect();
    assert_eq!(bar["texts"], serde_json::json!(texts));

    // Calendar: one square per series day with the card's state.
    let count = |class: &str| html.matches(&format!("<g class=\"sq {class}\"")).count();
    let series = |sq: HistorySquare| cards.history.series.iter().filter(|s| **s == sq).count();
    assert_eq!(count("on"), series(HistorySquare::On));
    assert_eq!(count("dim"), series(HistorySquare::Dimmed));
    assert_eq!(count("hatch"), series(HistorySquare::Hatched));
    let notes = cards
        .history
        .notes_indicators
        .iter()
        .filter(|n| **n)
        .count();
    assert_eq!(html.matches("data-notes=\"1\"").count(), notes);
    assert_eq!(notes, 1);
    assert!(html.contains("Sun, Nov 29, 2026: Done\nFelt &lt;calm&gt; &amp; rested"));

    // Best streaks: one bar per streak, newest first, with its length.
    let streaks: Vec<&str> = html.split("<g class=\"streak ").skip(1).collect();
    assert_eq!(streaks.len(), cards.streaks.best_streaks.len());
    for (row, s) in streaks.iter().zip(&cards.streaks.best_streaks) {
        let needle = format!(">{}</text><text class=\"from\"", s.length());
        assert!(row.contains(&needle), "{needle} in {row}");
    }

    snapshot("detail_yes_no", html);
}

/// Done / remaining labels of the target card, in order.
fn target_texts(html: &str) -> Vec<(String, Option<String>, Option<String>)> {
    let mut out = Vec::new();
    for row in html.split("<div class=\"trow\"").skip(1) {
        let label = row[row.find("tlabel\">").unwrap() + 8..]
            .split('<')
            .next()
            .unwrap()
            .to_owned();
        let span = |class: &str| {
            let at = row.find(&format!("class=\"{class}\""))?;
            let r = &row[at..];
            let inner = &r[r.find('>')? + 1..];
            inner
                .strip_prefix("<span>")
                .map(|s| s.split('<').next().unwrap().to_owned())
        };
        out.push((label, span("tdone"), span("trem")));
    }
    out
}

fn check_target(html: &str, cards: &ShowHabitCards) {
    let rows = target_texts(html);
    let t = &cards.target;
    assert_eq!(rows.len(), t.intervals.len());
    for (i, (label, done, remaining)) in rows.iter().enumerate() {
        let expected_label = match t.intervals[i] {
            1 => "Today",
            7 => "Week",
            30 => "Month",
            91 => "Quarter",
            _ => "Year",
        };
        assert_eq!(label, expected_label);
        if let Some(done) = done {
            assert_eq!(done, &to_short_string(t.values[i]));
        }
        if let Some(remaining) = remaining {
            assert_eq!(remaining, &to_short_string(t.targets[i] - t.values[i]));
        }
        assert!(done.is_some() || remaining.is_some());
    }
}

#[tokio::test]
async fn at_least_detail_matches_cards() {
    let f = fixture();
    let page = get(&app(&f), &format!("/u/alice/h/{}", f.at_least)).await;
    assert_eq!(page.status, StatusCode::OK);
    let html = &page.body;
    let cards = expected_cards(&f, ALICE, &f.at_least, CardPreferences::default());

    assert!(html.contains(
        "<span id=\"sub-target\"><svg class=\"ic\"><use href=\"#i-up\"/></svg>2 miles</span>"
    ));
    assert_eq!(text_by_id(html, "sub-frequency"), "Every day");
    assert_eq!(text_by_id(html, "sub-reminder"), "Off");
    // Numerical habits show the target card instead of the overview.
    assert!(!html.contains("id=\"overview\""));
    check_target(html, &cards);
    assert_eq!(cards.target.intervals, [1, 7, 30, 91, 365]);

    // Numerical bar chart defaults to days.
    let bar = chart_json(html, "bar");
    assert_eq!(bar["bucket"], 1);
    let expected: Vec<i64> = cards
        .bar
        .entries
        .iter()
        .rev()
        .map(|e| i64::from(e.value))
        .collect();
    let got: Vec<i64> = bar["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_i64().unwrap())
        .collect();
    assert_eq!(got, expected);
    let count = |class: &str| html.matches(&format!("<g class=\"sq {class}\"")).count();
    let series = |sq: HistorySquare| cards.history.series.iter().filter(|s| **s == sq).count();
    assert_eq!(count("grey"), series(HistorySquare::Grey));
    assert_eq!(count("hatch"), series(HistorySquare::Hatched));
    assert!(series(HistorySquare::Grey) > 0);

    snapshot("detail_at_least", html);
}

#[tokio::test]
async fn at_most_detail_matches_cards() {
    let f = fixture();
    let page = get(&app(&f), &format!("/u/alice/h/{}", f.at_most)).await;
    assert_eq!(page.status, StatusCode::OK);
    let html = &page.body;
    let cards = expected_cards(&f, ALICE, &f.at_most, CardPreferences::default());
    assert!(html.contains("<use href=\"#i-down\"/></svg>1 cans</span>"));
    check_target(html, &cards);
    let count = |class: &str| html.matches(&format!("<g class=\"sq {class}\"")).count();
    let series = |sq: HistorySquare| cards.history.series.iter().filter(|s| **s == sq).count();
    assert_eq!(count("on"), series(HistorySquare::On));
    assert_eq!(count("dim"), series(HistorySquare::Dimmed));
    assert_eq!(count("grey"), series(HistorySquare::Grey));
    snapshot("detail_at_most", html);
}

#[tokio::test]
async fn bucket_query_and_fragments() {
    let f = fixture();
    let app = app(&f);
    let base = format!("/u/alice/h/{}", f.yes_no);

    // Full page with explicit buckets.
    let page = get(&app, &format!("{base}?score=month&bar=quarter")).await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(chart_json(&page.body, "score")["bucket"], 31);
    assert_eq!(chart_json(&page.body, "bar")["bucket"], 92);
    assert!(
        page.body
            .contains("<option value=\"month\" selected>Month</option>")
    );

    // htmx fragment: just the card, and the page URL to show.
    let frag = get(&app, &format!("{base}/score?score=year&bar=month")).await;
    assert_eq!(frag.status, StatusCode::OK);
    assert!(
        frag.body
            .starts_with("<section class=\"card chart-card\" id=\"score-card\">")
    );
    assert!(!frag.body.contains("<html"));
    let prefs = CardPreferences {
        score_spinner_position: 4,
        ..CardPreferences::default()
    };
    let cards = expected_cards(&f, ALICE, &f.yes_no, prefs);
    let json = chart_json(&frag.body, "score");
    assert_eq!(json["bucket"], 365);
    assert_eq!(
        json["values"].as_array().unwrap().len(),
        cards.scores.scores.len()
    );
    assert_eq!(
        frag.headers["hx-replace-url"],
        format!("{base}?score=year&bar=month").as_str()
    );

    let bar = get(&app, &format!("{base}/bar?bar=month&score=week")).await;
    assert!(
        bar.body
            .starts_with("<section class=\"card chart-card\" id=\"bar-card\">")
    );
    assert_eq!(chart_json(&bar.body, "bar")["bucket"], 31);
    // Yes/no habits have no daily bar bucket; unknown names fall back.
    let bad = get(&app, &format!("{base}/bar?bar=day")).await;
    assert_eq!(chart_json(&bad.body, "bar")["bucket"], 7);
    let numerical = get(&app, &format!("/u/alice/h/{}/bar?bar=day", f.at_least)).await;
    assert_eq!(chart_json(&numerical.body, "bar")["bucket"], 1);
}

#[tokio::test]
async fn unknown_users_and_habits_are_404() {
    let f = fixture();
    let app = app(&f);
    for uri in [
        "/u/nobody/h/0123".to_owned(),
        format!("/u/alice/h/{}", f.walk),
        format!("/u/alice/h/{}", f.deleted),
        format!("/u/alice/h/{}/score", f.deleted),
        format!("/u/carol/h/{}/bar", f.yes_no),
    ] {
        let page = get_with(&app, &uri, Some("alice"), None).await;
        assert_eq!(page.status, StatusCode::NOT_FOUND, "{uri}");
        assert!(page.body.contains("<h2>404</h2>"), "{uri}");
        assert!(page.body.contains("Signed in as alice"), "{uri}");
    }
    // Archived habits stay reachable.
    let archived = get(&app, &format!("/u/alice/h/{}", f.archived)).await;
    assert_eq!(archived.status, StatusCode::OK);
    let bob = get(&app, &format!("/u/bob/h/{}", f.walk)).await;
    assert_eq!(bob.status, StatusCode::OK);
    assert!(bob.body.contains("<p>bob</p>"));
    let _ = BOB;
}

#[tokio::test]
async fn static_assets_are_embedded_and_cached() {
    let f = fixture();
    let app = app(&f);
    let html = get(&app, &format!("/u/alice/h/{}", f.yes_no)).await.body;
    let css_url = html
        .split("href=\"")
        .find(|s| s.starts_with("/static/app.css?v="))
        .and_then(|s| s.split('"').next())
        .unwrap()
        .to_owned();
    let css = get(&app, &css_url).await;
    assert_eq!(css.status, StatusCode::OK);
    assert_eq!(css.headers[header::CONTENT_TYPE], "text/css; charset=utf-8");
    assert_eq!(
        css.headers[header::CACHE_CONTROL],
        "public, max-age=31536000, immutable"
    );
    assert!(css.body.contains("prefers-color-scheme: dark"));

    for script in [
        "app.js",
        "vendor/uPlot-1.6.32.iife.min.js",
        "vendor/htmx-2.0.11.min.js",
    ] {
        assert!(
            html.contains(&format!("<script src=\"/static/{script}?v=")),
            "{script}"
        );
        let res = get(&app, &format!("/static/{script}")).await;
        assert_eq!(res.status, StatusCode::OK, "{script}");
        assert_eq!(res.headers[header::CACHE_CONTROL], "no-cache");
        let etag = res.headers[header::ETAG].to_str().unwrap().to_owned();
        let again = get_with(&app, &format!("/static/{script}"), None, Some(&etag)).await;
        assert_eq!(again.status, StatusCode::NOT_MODIFIED, "{script}");
    }
    assert_eq!(
        get(&app, "/static/nope.js").await.status,
        StatusCode::NOT_FOUND
    );
    // Pages are never cached.
    assert_eq!(
        get(&app, "/").await.headers[header::CACHE_CONTROL],
        "no-store"
    );
}

#[tokio::test]
async fn usernames_are_url_encoded_and_ids_disambiguate() {
    use habits_dashboard::MemoryData;
    let f = fixture();
    let alice = f.data.state(ALICE).unwrap();
    let data = MemoryData::new()
        .with_user(10, "Dana Q", alice.clone())
        .with_user(11, "", alice.clone())
        .with_user(12, "twin", alice.clone())
        .with_user(13, "twin", alice);
    let app = router(Arc::new(data), Arc::new(clock));
    let html = get(&app, "/").await.body;
    assert!(html.contains(&format!("href=\"/u/Dana%20Q/h/{}\"", f.yes_no)));
    assert!(html.contains(&format!("href=\"/u/11/h/{}\"", f.yes_no)));
    assert!(html.contains(&format!("href=\"/u/12/h/{}\"", f.yes_no)));
    assert!(html.contains(&format!("href=\"/u/13/h/{}\"", f.yes_no)));
    assert!(html.contains(">User 11</h2>"));
    let page = get(&app, &format!("/u/Dana%20Q/h/{}", f.yes_no)).await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(
        get(&app, &format!("/u/twin/h/{}", f.yes_no)).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        get(&app, &format!("/u/13/h/{}", f.yes_no)).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn empty_data_renders() {
    use habits_dashboard::MemoryData;
    let app = router(Arc::new(MemoryData::new()), Arc::new(clock));
    let page = get(&app, "/").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("Nobody has synced any habits yet."));
}

#[tokio::test]
async fn data_errors_are_500() {
    struct Broken;
    impl DashboardData for Broken {
        fn users(&self) -> Result<Vec<habits_dashboard::DashboardUser>, String> {
            Err("database is locked".to_owned())
        }
        fn state(&self, _: i64) -> Result<habits_sync::ReplicaState, String> {
            Err("database is locked".to_owned())
        }
    }
    let app = router(Arc::new(Broken), Arc::new(clock));
    let page = get(&app, "/").await;
    assert_eq!(page.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(page.body.contains("<h2>500</h2>"));
}
