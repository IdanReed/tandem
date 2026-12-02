//! Page view models (askama templates) and their construction from domain
//! data. Numbers are formatted here, as upstream's views format them.

use askama::Template;
use axum::http::StatusCode;
use habits_domain::cards::{
    self, BAR_BOOL_BUCKET_SIZES, BAR_NUMERICAL_BUCKET_SIZES, CardPreferences, SCORE_BUCKET_SIZES,
    ShowHabitCards, to_short_string,
};
use habits_domain::list::{HabitCardState, Order, build_list_state};
use habits_domain::{Clock, Entry, LocalDate, TargetType, jvm};

use crate::assets;
use crate::charts;
use crate::format::{self, short_weekday};
use crate::model::{self, LoadedHabit};
use crate::svg;
use crate::theme::Vars;
use crate::{DashboardData, DashboardUser};

/// Days shown in the overview strip (the phone layout shows the newest 5).
pub const STRIP_DAYS: i32 = 7;
/// The app's name, in every page's `<title>`. The overview's heading stays
/// "Habits", the list screen's title.
pub const APP_NAME: &str = "Tandem";
/// The calendar shows at least a year of weeks, the punchcard two years of
/// months, enough to fill a desktop card as upstream fills its view.
const HISTORY_MIN_WEEKS: usize = 53;
const FREQUENCY_MIN_MONTHS: i32 = 24;

/// A page failure, rendered as an error page.
#[derive(Debug)]
pub struct PageError {
    pub status: StatusCode,
    pub message: String,
}

impl PageError {
    pub fn not_found(message: impl Into<String>) -> Self {
        PageError {
            status: StatusCode::NOT_FOUND,
            message: message.into(),
        }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        PageError {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: message.into(),
        }
    }
}

fn render(t: &impl Template) -> Result<String, PageError> {
    t.render()
        .map_err(|e| PageError::internal(format!("template: {e}")))
}

/// What every page's frame needs.
pub struct Chrome {
    pub title: String,
    pub viewer: Option<String>,
    pub viewer_initial: String,
    pub css: String,
    pub favicon: String,
    pub scripts: Vec<String>,
    pub styles: Vec<String>,
    /// `--h-l/--h-d` on the body (the habit accent on detail pages).
    pub body_style: String,
    pub body_class: &'static str,
    pub back: bool,
    pub heading: String,
    pub subheading: String,
}

impl Chrome {
    fn new(title: impl Into<String>, viewer: Option<String>) -> Self {
        let viewer_initial = viewer
            .as_deref()
            .and_then(|v| v.chars().next())
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_default();
        Chrome {
            title: title.into(),
            viewer,
            viewer_initial,
            css: assets::url(assets::APP_CSS),
            favicon: assets::url("favicon.svg"),
            scripts: Vec::new(),
            styles: Vec::new(),
            body_style: String::new(),
            body_class: "",
            back: false,
            heading: "Habits".to_owned(),
            subheading: String::new(),
        }
    }
}

#[derive(Template)]
#[template(path = "error.html")]
pub struct ErrorPage {
    pub chrome: Chrome,
    pub status: u16,
    pub message: String,
}

pub fn error_page(err: &PageError, viewer: Option<String>) -> String {
    let reason = err.status.canonical_reason().unwrap_or("Error");
    let mut chrome = Chrome::new(format!("{reason} · {APP_NAME}"), viewer);
    chrome.back = true;
    let page = ErrorPage {
        chrome,
        status: err.status.as_u16(),
        message: err.message.clone(),
    };
    page.render()
        .unwrap_or_else(|e| format!("{} {reason}: {e}", err.status.as_u16()))
}

// ---------------------------------------------------------------- overview

#[derive(Template)]
#[template(path = "overview.html")]
pub struct OverviewPage {
    pub chrome: Chrome,
    pub days: Vec<DayHead>,
    pub columns: Vec<UserColumn>,
}

pub struct DayHead {
    pub weekday: String,
    pub day: i32,
    pub title: String,
}

pub struct UserColumn {
    pub index: usize,
    pub name: String,
    pub initial: String,
    pub active_count: usize,
    pub archived_count: usize,
    pub rows: Vec<HabitRow>,
}

pub struct HabitRow {
    pub href: String,
    pub name: String,
    pub style: String,
    pub archived: bool,
    pub ring: String,
    pub score: String,
    pub unit: String,
    pub cells: Vec<Cell>,
    /// A category header before this row, shown in both modes.
    pub header: Option<String>,
    /// A header shown only when archived habits are shown.
    pub header_all_only: Option<String>,
    /// A header shown only when archived habits are hidden.
    pub header_active_only: Option<String>,
}

pub struct Cell {
    /// `on`, `auto`, `skip`, `off`; numbers add `num`.
    pub class: &'static str,
    /// Sprite id for checkmarks: `check`, `times`, `skip`.
    pub icon: &'static str,
    /// Numerical habits: the amount.
    pub label: String,
    pub notes: bool,
    pub title: String,
}

/// Upstream `CheckmarkButton` / `NumberButton` state for one day, with
/// question marks disabled (upstream default).
fn cell(card: &HabitCardState, i: usize, date: LocalDate) -> Cell {
    let value = card.checkmarks.get(i).copied().unwrap_or(Entry::UNKNOWN);
    let completed = card.completed.get(i).copied().unwrap_or(false);
    let note = card.notes.get(i).cloned().unwrap_or_default();
    let mut title = format::full_date(date);
    if card.is_numerical {
        // Upstream `NumberButton`: the colour is the habit's when the period
        // is completed, low contrast for no entry, medium otherwise.
        let colour = if completed {
            "num on"
        } else if value < 0 {
            "num off"
        } else {
            "num some"
        };
        let (class, icon, label) = if value == Entry::SKIP {
            ("num skip", "skip", String::new())
        } else if value >= 0 {
            (colour, "", to_short_string(f64::from(value) / 1000.0))
        } else {
            (colour, "", "0".to_owned())
        };
        if value == Entry::SKIP {
            title.push_str(": Skipped");
        } else if value < 0 {
            title.push_str(": No entry");
        } else {
            title.push_str(&format!(": {label} {}", card.unit));
        }
        if !note.is_empty() {
            title.push('\n');
            title.push_str(&note);
        }
        return Cell {
            class,
            icon,
            label,
            notes: !note.is_empty(),
            title,
        };
    }
    let (class, icon, what) = match value {
        Entry::YES_MANUAL => ("on", "check", "Done"),
        Entry::YES_AUTO => ("auto", "auto", "Done (auto)"),
        Entry::SKIP => ("skip", "skip", "Skipped"),
        Entry::NO => ("off", "times", "Not done"),
        _ => ("off", "times", "No entry"),
    };
    title.push_str(": ");
    title.push_str(what);
    if !note.is_empty() {
        title.push('\n');
        title.push_str(&note);
    }
    Cell {
        class,
        icon,
        label: String::new(),
        notes: !note.is_empty(),
        title,
    }
}

/// Upstream `HabitCardListAdapter.buildRows`: a header before a habit whose
/// (non-blank) category differs from the last header. Returns, per item,
/// the header shown before it.
fn category_headers<'a>(items: impl Iterator<Item = &'a HabitCardState>) -> Vec<Option<String>> {
    let mut last: Option<&str> = None;
    items
        .map(|card| {
            let cat = card.category.as_str();
            if !jvm::trim(cat).is_empty() && Some(cat) != last {
                last = Some(cat);
                Some(cat.to_owned())
            } else {
                None
            }
        })
        .collect()
}

fn user_column(
    index: usize,
    user: &DashboardUser,
    key: &str,
    habits: &[LoadedHabit],
    clock: Clock,
) -> UserColumn {
    let today = clock.today;
    let state = build_list_state(
        habits,
        None,
        Order::ByPosition,
        Order::ByNameAsc,
        STRIP_DAYS,
        today,
    );
    let all_headers = category_headers(state.items.iter());
    let active: Vec<&HabitCardState> = state.items.iter().filter(|c| !c.archived).collect();
    let mut active_headers = category_headers(active.iter().copied()).into_iter();

    let mut rows = Vec::new();
    for (card, all_header) in state.items.iter().zip(all_headers) {
        let active_header = if card.archived {
            None
        } else {
            active_headers.next().flatten()
        };
        let (header, header_all_only, header_active_only) = if all_header == active_header {
            (all_header, None, None)
        } else {
            (None, all_header, active_header)
        };
        let cells = (0..STRIP_DAYS as usize)
            .map(|i| cell(card, i, today.minus(i as i32)))
            .collect();
        rows.push(HabitRow {
            href: model::habit_path(key, &card.uuid),
            name: card.name.clone(),
            style: Vars::new().accent(card.color, card.archived).finish(),
            archived: card.archived,
            ring: svg::ring(card.score, 15.0, 3.0, 1.0 / 16.0),
            score: format::percent(card.score as f32),
            unit: card.unit.clone(),
            cells,
            header,
            header_all_only,
            header_active_only,
        });
    }
    let name = model::display_name(user);
    UserColumn {
        index,
        initial: name
            .chars()
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_default(),
        name,
        active_count: state.items.iter().filter(|c| !c.archived).count(),
        archived_count: state.items.iter().filter(|c| c.archived).count(),
        rows,
    }
}

pub fn overview(
    data: &dyn DashboardData,
    clock: Clock,
    viewer: Option<String>,
) -> Result<String, PageError> {
    let users = data.users().map_err(PageError::internal)?;
    let mut columns = Vec::new();
    for (index, user) in users.iter().enumerate() {
        let state = data.state(user.id).map_err(PageError::internal)?;
        let habits = model::load_habits(&state, clock);
        let key = model::user_key(user, &users);
        columns.push(user_column(index, user, &key, &habits, clock));
    }
    let days = (0..STRIP_DAYS)
        .map(|i| {
            let d = clock.today.minus(i);
            DayHead {
                weekday: short_weekday(d.day_of_week()).to_uppercase(),
                day: d.day(),
                title: format::full_date(d),
            }
        })
        .collect();
    let page = OverviewPage {
        chrome: Chrome::new(APP_NAME, viewer),
        days,
        columns,
    };
    render(&page)
}

// ------------------------------------------------------------ habit detail

/// The detail page's bucket choices, as query parameters.
#[derive(Clone, Copy, Debug, Default)]
pub struct Buckets {
    pub score: Option<usize>,
    pub bar: Option<usize>,
}

const BUCKET_NAMES: [(&str, i32); 5] = [
    ("day", 1),
    ("week", 7),
    ("month", 31),
    ("quarter", 92),
    ("year", 365),
];

fn bucket_name(size: i32) -> &'static str {
    BUCKET_NAMES
        .iter()
        .find(|(_, s)| *s == size)
        .map_or("week", |(n, _)| n)
}

fn bucket_label(size: i32) -> &'static str {
    match size {
        1 => "Day",
        7 => "Week",
        31 => "Month",
        92 => "Quarter",
        _ => "Year",
    }
}

/// The spinner position of bucket `name` in `sizes`.
pub fn bucket_position(name: &str, sizes: &[i32]) -> Option<usize> {
    let size = BUCKET_NAMES.iter().find(|(n, _)| *n == name)?.1;
    sizes.iter().position(|s| *s == size)
}

impl Buckets {
    pub fn parse(score: Option<&str>, bar: Option<&str>, numerical: bool) -> Self {
        let bar_sizes: &[i32] = if numerical {
            &BAR_NUMERICAL_BUCKET_SIZES
        } else {
            &BAR_BOOL_BUCKET_SIZES
        };
        Buckets {
            score: score.and_then(|s| bucket_position(s, &SCORE_BUCKET_SIZES)),
            bar: bar.and_then(|s| bucket_position(s, bar_sizes)),
        }
    }

    fn preferences(self) -> CardPreferences {
        let d = CardPreferences::default();
        CardPreferences {
            score_spinner_position: self.score.unwrap_or(d.score_spinner_position),
            bar_bool_spinner_position: self.bar.unwrap_or(d.bar_bool_spinner_position),
            bar_numerical_spinner_position: self.bar.unwrap_or(d.bar_numerical_spinner_position),
        }
    }
}

pub struct BucketOption {
    pub value: &'static str,
    pub label: &'static str,
    pub selected: bool,
}

fn options(sizes: &[i32], selected: i32) -> Vec<BucketOption> {
    sizes
        .iter()
        .map(|&s| BucketOption {
            value: bucket_name(s),
            label: bucket_label(s),
            selected: s == selected,
        })
        .collect()
}

/// The score card (also served alone for htmx bucket changes).
#[derive(Template)]
#[template(path = "score_card.html")]
pub struct ScoreCardView {
    pub path: String,
    pub bar: &'static str,
    pub options: Vec<BucketOption>,
    pub json: String,
    pub empty: bool,
}

/// The bar card ("History" upstream; also served alone).
#[derive(Template)]
#[template(path = "bar_card.html")]
pub struct BarCardView {
    pub path: String,
    pub score: &'static str,
    pub options: Vec<BucketOption>,
    pub json: String,
    pub empty: bool,
}

pub struct SubtitleView {
    pub question: String,
    /// Numerical habits: (at least?, "2 miles").
    pub target: Option<(bool, String)>,
    pub frequency: String,
    pub reminder: String,
    pub category: String,
}

pub struct OverviewView {
    pub ring: String,
    pub score: String,
    pub month: String,
    pub month_up: bool,
    pub year: String,
    pub year_up: bool,
    pub total: String,
}

pub struct TargetRow {
    pub label: &'static str,
    pub pct: String,
    pub done: Option<String>,
    pub remaining: Option<String>,
    pub title: String,
}

#[derive(Template)]
#[template(path = "habit.html")]
pub struct HabitPage {
    pub chrome: Chrome,
    pub subtitle: SubtitleView,
    pub notes: String,
    pub overview: Option<OverviewView>,
    pub target: Vec<TargetRow>,
    pub score_card: String,
    pub bar_card: String,
    pub history: String,
    pub streaks: String,
    pub frequency: String,
}

/// The habit, its cards and its page path, or a 404.
pub struct HabitContext {
    pub user: DashboardUser,
    pub path: String,
    pub loaded: LoadedHabit,
    pub cards: ShowHabitCards,
    pub clock: Clock,
}

pub fn habit_context(
    data: &dyn DashboardData,
    clock: Clock,
    user_key: &str,
    uuid: &str,
    score: Option<&str>,
    bar: Option<&str>,
) -> Result<HabitContext, PageError> {
    let user = model::find_user(data, user_key)
        .map_err(PageError::internal)?
        .ok_or_else(|| PageError::not_found(format!("No user \u{201c}{user_key}\u{201d}.")))?;
    let state = data.state(user.id).map_err(PageError::internal)?;
    let loaded = model::load_habit(&state, uuid, clock)
        .ok_or_else(|| PageError::not_found("No such habit."))?;
    let buckets = Buckets::parse(score, bar, loaded.habit.is_numerical());
    let cards = cards::show_habit(
        &loaded.habit,
        &loaded.entries,
        &loaded.computed,
        clock,
        buckets.preferences(),
    );
    Ok(HabitContext {
        path: model::habit_path(user_key, uuid),
        user,
        loaded,
        cards,
        clock,
    })
}

impl HabitContext {
    fn bar_sizes(&self) -> &'static [i32] {
        if self.cards.is_numerical {
            &BAR_NUMERICAL_BUCKET_SIZES
        } else {
            &BAR_BOOL_BUCKET_SIZES
        }
    }

    pub fn score_card(&self) -> ScoreCardView {
        let data = charts::score_data(&self.cards.scores);
        ScoreCardView {
            path: self.path.clone(),
            bar: bucket_name(self.cards.bar.bucket_size),
            options: options(&SCORE_BUCKET_SIZES, self.cards.scores.bucket_size),
            empty: data.values.is_empty(),
            json: script_json(&data),
        }
    }

    pub fn bar_card(&self) -> BarCardView {
        let data = charts::bar_data(&self.cards.bar);
        BarCardView {
            path: self.path.clone(),
            score: bucket_name(self.cards.scores.bucket_size),
            options: options(self.bar_sizes(), self.cards.bar.bucket_size),
            empty: data.values.is_empty(),
            json: script_json(&data),
        }
    }

    /// The full page URL with the current buckets (for `HX-Replace-Url`).
    pub fn page_url(&self) -> String {
        format!(
            "{}?score={}&bar={}",
            self.path,
            bucket_name(self.cards.scores.bucket_size),
            bucket_name(self.cards.bar.bucket_size)
        )
    }

    pub fn page(&self, viewer: Option<String>) -> Result<String, PageError> {
        let c = &self.cards;
        let owner = model::display_name(&self.user);
        let mut chrome = Chrome::new(format!("{} · {owner} · {APP_NAME}", c.title), viewer);
        chrome.back = true;
        chrome.heading = c.title.clone();
        chrome.subheading = owner;
        chrome.body_class = "detail";
        chrome.body_style = Vars::new().accent(c.color, false).finish();
        chrome.styles = vec![assets::url(assets::UPLOT_CSS)];
        chrome.scripts = vec![
            assets::url(assets::HTMX_JS),
            assets::url(assets::UPLOT_JS),
            assets::url(assets::APP_JS),
        ];

        let s = &c.subtitle;
        let subtitle = SubtitleView {
            question: s.question.clone(),
            target: s.is_numerical.then(|| {
                (
                    s.target_type == TargetType::AtLeast,
                    format!("{} {}", to_short_string(s.target_value), s.unit),
                )
            }),
            frequency: format::frequency(s.frequency),
            reminder: format::reminder(s.reminder),
            category: if jvm::trim(&s.category).is_empty() {
                String::new()
            } else {
                s.category.clone()
            },
        };

        // Upstream `ShowHabitView`: the overview card for yes/no habits, the
        // target card for numerical ones.
        let overview = (!c.is_numerical).then(|| {
            let o = &c.overview;
            OverviewView {
                ring: svg::ring(f64::from(o.score_today), 30.0, 5.0, 0.01),
                score: format::percent(o.score_today),
                month: format::percent_diff(o.score_month_diff),
                month_up: o.score_month_diff >= 0.0,
                year: format::percent_diff(o.score_year_diff),
                year_up: o.score_year_diff >= 0.0,
                total: o.total_count.to_string(),
            }
        });
        let target = if c.is_numerical {
            target_rows(&c.target)
        } else {
            Vec::new()
        };

        let entries = &self.loaded.computed.computed_entries;
        let notes_for = |d: LocalDate| entries.get(d).notes;
        let page = HabitPage {
            subtitle,
            notes: c.notes.description.clone(),
            overview,
            target,
            score_card: render(&self.score_card())?,
            bar_card: render(&self.bar_card())?,
            history: svg::history(&c.history, HISTORY_MIN_WEEKS, &notes_for),
            streaks: svg::streaks(&c.streaks),
            frequency: svg::frequency(&c.frequency, self.clock.today, FREQUENCY_MIN_MONTHS),
            chrome,
        };
        render(&page)
    }
}

/// Upstream `TargetChart.drawRow` per period.
fn target_rows(card: &cards::TargetCard) -> Vec<TargetRow> {
    card.intervals
        .iter()
        .zip(&card.values)
        .zip(&card.targets)
        .map(|((&interval, &value), &target)| {
            let label = match interval {
                1 => "Today",
                7 => "Week",
                30 => "Month",
                91 => "Quarter",
                _ => "Year",
            };
            let fraction = if target > 0.0 {
                ((value / target) as f32).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let done = to_short_string(value);
            let remaining = to_short_string(target - value);
            // Upstream draws each number only where it fits.
            TargetRow {
                label,
                pct: format!("{:.2}", fraction * 100.0),
                done: (fraction >= 0.14).then(|| done.clone()),
                remaining: (fraction <= 0.86).then(|| remaining.clone()),
                title: format!("{label}: {done} of {}", to_short_string(target)),
            }
        })
        .collect()
}

/// JSON for a `<script type="application/json">` element.
fn script_json(v: &impl serde::Serialize) -> String {
    serde_json::to_string(v)
        .unwrap_or_else(|_| "null".to_owned())
        .replace('<', "\\u003c")
}
