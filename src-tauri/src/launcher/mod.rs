//! Search results and what running them does.
//!
//! A `Provider` turns a query into candidates and resolves one of its own
//! keys into an `Action`. Providers never touch windows or the OS: the core
//! executes the action (see `action::execute`), so every side effect a result
//! can have is listed in one place. A result id is `"<provider>:<key>"`.
//!
//! The `Registry` asks every provider at once, each on a blocking thread
//! with its own time budget, so a slow provider (Spotlight) can neither
//! block the async runtime nor hold the panel's answer for longer than its
//! budget. It ranks the merged candidates by match score plus a usage boost
//! (`usage`), puts apps that match well first (`leads`), and
//! remembers which ids it handed out (`issued`): `run_result` accepts
//! nothing else. A trailing provider (web search) is not ranked: its rows
//! follow all the others, in its own order.
//!
//! Adding a source of results means implementing
//! `Provider`, adding its actions to `Action`, and registering it where the
//! registry is built (`lib.rs`).

pub mod action;
pub mod address;
pub mod apps;
pub mod bookmarks;
pub mod builtin;
pub mod calculator;
pub mod files;
pub mod hangul;
pub mod icons;
pub mod issued;
pub mod matcher;
pub mod quicklinks;
mod scan;
pub mod scripts;
pub mod system_settings;
pub mod translate;
pub mod usage;
pub mod web;
pub mod window_commands;

use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use self::{action::Action, issued::IssuedIds, matcher::Score, usage::Usage};

/// Longest query accepted over IPC, in characters.
pub const MAX_QUERY_CHARS: usize = 256;
/// Longest result id accepted over IPC, in bytes.
pub const MAX_RESULT_ID_BYTES: usize = 512;
/// Most results returned for one query.
pub const MAX_RESULTS: usize = 50;
/// How long the registry waits for a provider that does not say otherwise.
pub const DEFAULT_TIME_BUDGET: Duration = Duration::from_millis(250);
/// A late answer is reused for the same text this long, and only until the
/// panel opens again.
const LATE_ANSWER_LIFETIME: Duration = Duration::from_secs(30);
/// Late answers kept, for the last few texts searched.
const MAX_LATE_ANSWERS: usize = 8;
/// Indexes are rebuilt when the panel opens if they are older than this.
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(60);
const ID_SEPARATOR: char = ':';

/// UI language, so providers can return titles the user can read.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    En,
    Ko,
}

/// Which providers a search asks (`SearchScope` in `CONTRACT.md`): the
/// panel's default mode searches everything but files, its file mode only
/// files.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum SearchScope {
    /// Apps, commands, scripts, quicklinks and web search.
    Apps,
    /// Files only.
    Files,
}

/// `search` argument; see `CONTRACT.md`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchRequest {
    pub query: String,
    pub locale: Locale,
    /// Grows with every search the panel sends; see `CancelToken`.
    pub sequence: u64,
    pub scope: SearchScope,
}

impl SearchRequest {
    pub fn validate(&self) -> Result<(), String> {
        if self.query.chars().count() > MAX_QUERY_CHARS {
            return Err(format!(
                "The query is longer than {MAX_QUERY_CHARS} characters."
            ));
        }
        Ok(())
    }
}

/// Tells a provider that a newer search has started, so it can stop early.
///
/// "Newer" is decided by the `sequence` the panel puts in each request, not
/// by arrival: the core cancels a search once it has seen a larger
/// sequence. Requests sent back to back may start in either order on the
/// async runtime; the one the UI sent last is never cancelled by an earlier
/// one that happened to start after it.
#[derive(Clone, Debug)]
pub struct CancelToken {
    /// The largest sequence seen so far.
    newest: Arc<AtomicU64>,
    mine: u64,
}

impl CancelToken {
    /// A token that is never cancelled.
    #[cfg(test)]
    pub fn never() -> Self {
        Self {
            newest: Arc::new(AtomicU64::new(0)),
            mine: 0,
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.newest.load(Ordering::Acquire) > self.mine
    }
}

/// What a provider receives: the normalized text, the prepared matcher
/// pattern, the UI language and a cancellation token.
#[derive(Clone, Debug)]
pub struct Query {
    /// NFC, trimmed and lower-cased; empty means "show suggestions".
    pub text: String,
    /// NFC and trimmed, in the case the user typed (a quicklink's query).
    pub raw: String,
    pub pattern: matcher::Pattern,
    pub locale: Locale,
    pub cancel: CancelToken,
}

impl Query {
    #[cfg(test)]
    pub fn new(raw: &str, locale: Locale) -> Self {
        Self::with_cancel(raw, locale, CancelToken::never())
    }

    fn with_cancel(raw: &str, locale: Locale, cancel: CancelToken) -> Self {
        Self {
            text: matcher::normalize(raw),
            raw: raw.nfc().collect::<String>().trim().to_owned(),
            pattern: matcher::Pattern::new(raw),
            locale,
            cancel,
        }
    }
}

/// Icon family and label of a result, chosen by the UI.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ResultKind {
    Command,
    App,
    File,
    /// A directory found in file mode (`folder`); packages stay `File`.
    Folder,
    Script,
    Quicklink,
    /// A system settings pane (`setting`).
    Setting,
    /// The typed text on a translation site (`translate`).
    Translate,
    /// The result of the arithmetic typed (`calculator`).
    Calculator,
    /// A browser bookmark (`bookmark`).
    Bookmark,
    /// The web address typed, to open in the default browser (`url`).
    Url,
    /// A web search with the typed query (`web`), listed after every
    /// other kind.
    Web,
}

/// The one argument a result takes (`ResultArgument` in `CONTRACT.md`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultArgument {
    /// Shown in the empty argument field.
    pub placeholder: String,
    /// Running it without an argument is not possible (a quicklink's
    /// `{query}`); the panel asks for one first.
    pub required: bool,
    /// The argument the query already carries (`g rust` → `rust`), run
    /// with the result by Enter.
    pub value: Option<String>,
}

/// `search` answer (`SearchResponse` in `CONTRACT.md`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub results: Vec<SearchResult>,
    /// False while a slow provider is still searching; `search-updated`
    /// follows when its results can be fetched.
    pub complete: bool,
}

/// Payload of `search-updated`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchUpdated {
    /// The query exactly as the UI sent it.
    pub query: String,
}

/// One row in the panel (`SearchResult` in `CONTRACT.md`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub kind: ResultKind,
    /// URL of the result's icon (`icons::url`), if it has its own.
    pub icon: Option<String>,
    /// Whether `reveal_result` can show it in Finder or Explorer.
    pub revealable: bool,
    pub argument: Option<ResultArgument>,
}

/// A provider's answer: a result keyed within the provider, and its score.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Candidate {
    pub key: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub kind: ResultKind,
    pub icon: Option<String>,
    pub revealable: bool,
    pub argument: Option<ResultArgument>,
    pub score: Score,
}

pub trait Provider: Send + Sync {
    /// Lower-case ASCII letters, digits and `-`; unique within the registry.
    fn id(&self) -> &'static str;
    /// Runs on a blocking thread. A slow provider should check
    /// `query.cancel` and stop within `time_budget`.
    fn search(&self, query: &Query) -> Vec<Candidate>;
    /// The action for one of this provider's keys, or `None` if it has none.
    fn resolve(&self, key: &str) -> Option<Action>;
    /// The searches that ask this provider; see `SearchScope`.
    fn scope(&self) -> SearchScope {
        SearchScope::Apps
    }
    /// How long a search waits for this provider before it answers.
    fn time_budget(&self) -> Duration {
        DEFAULT_TIME_BUDGET
    }
    /// How long, counted from the start, a search that missed `time_budget`
    /// may keep running in the background. Its answer is kept for the next
    /// search of the same text and the UI is told to search again. `None`
    /// drops late answers.
    fn late_budget(&self) -> Option<Duration> {
        None
    }
    /// Rebuilds the provider's index, if it has one. Runs on a background
    /// thread while searches continue against the previous index.
    fn refresh(&self) {}
    /// The panel is opening (called every time, unlike `refresh`). Must not
    /// block: a provider with work to do starts it in the background.
    fn panel_opened(&self) {}
    /// A trailing provider's rows are not ranked: they follow every ranked
    /// row, in the provider's own order, and get no usage boost (their
    /// score is ignored). It must answer within its budget: late answers
    /// are not kept for it.
    fn trailing(&self) -> bool {
        false
    }
    /// For a trailing provider: the usage entry a run of `key` counts
    /// toward, or None to count nothing. (A ranked provider's run counts
    /// toward its result id, which ranks it.)
    fn usage_id(&self, _key: &str) -> Option<String> {
        None
    }
    /// Whether a run of a ranked provider's row counts for ranking (under
    /// its result id). False for rows whose key comes from what was typed.
    fn counts_use(&self) -> bool {
        true
    }
    /// For a ranked provider: how many of its rows an answer keeps at most,
    /// the best in ranking order (match level, apps first, then score plus
    /// usage boost: see `Registry::rank`). The provider should return more
    /// candidates than this, so a row the user runs often can still make
    /// it in. None keeps every row that fits.
    fn max_rows(&self) -> Option<usize> {
        None
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum ResolveError {
    /// Not of the form `<provider>:<key>` or too long.
    Malformed(String),
    /// Well formed, but not issued by a recent search or no longer known.
    Unknown,
    /// Known, but it has no location to show.
    NotRevealable,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Default)]
struct RefreshState {
    running: AtomicBool,
    last: Mutex<Option<Instant>>,
}

/// Clears `running` even if a provider panics while refreshing.
struct RefreshGuard(Arc<RefreshState>);

impl Drop for RefreshGuard {
    fn drop(&mut self) {
        self.0.running.store(false, Ordering::Release);
    }
}

/// A provider's work for one search: already known, or running.
enum Work {
    Ready(Vec<Candidate>),
    Running(tokio::task::JoinHandle<Vec<Candidate>>),
}

type LateTask = (
    &'static str,
    tokio::task::JoinHandle<Vec<Candidate>>,
    tokio::time::Instant,
);

/// Answers that arrived after a search returned, kept for the next search
/// of the same text. Only the latest text is kept, briefly.
#[derive(Default)]
struct LateAnswers {
    entries: Mutex<Vec<LateAnswer>>,
}

struct LateAnswer {
    text: String,
    provider: &'static str,
    candidates: Vec<Candidate>,
    stored: Instant,
    /// Stands in for a provider that failed or ran out of time: it completes
    /// the next search of the text only, after which the provider is asked
    /// again.
    once: bool,
}

impl LateAnswers {
    fn answer(&self, text: &str, provider: &str) -> Option<Vec<Candidate>> {
        let mut entries = lock(&self.entries);
        let index = entries.iter().position(|entry| {
            entry.text == text
                && entry.provider == provider
                && entry.stored.elapsed() < LATE_ANSWER_LIFETIME
        })?;
        if entries[index].once {
            return Some(entries.remove(index).candidates);
        }
        Some(entries[index].candidates.clone())
    }

    fn store(&self, text: &str, provider: &'static str, candidates: Vec<Candidate>, once: bool) {
        let mut entries = lock(&self.entries);
        entries.retain(|entry| {
            !(entry.text == text && entry.provider == provider)
                && entry.stored.elapsed() < LATE_ANSWER_LIFETIME
        });
        entries.push(LateAnswer {
            text: text.to_owned(),
            provider,
            candidates,
            stored: Instant::now(),
            once,
        });
        let excess = entries.len().saturating_sub(MAX_LATE_ANSWERS);
        entries.drain(..excess);
    }

    fn clear(&self) {
        lock(&self.entries).clear();
    }
}

/// Waits for providers that missed their budget and stores their answers.
/// A provider that fails or runs out of time is stored as answering
/// nothing for the next search of the text only, so that search gives a
/// complete answer and later ones ask the provider again. True unless a
/// newer search started meanwhile (then nothing is stored).
async fn wait_for_late(pending: Vec<LateTask>, query: Arc<Query>, late: Arc<LateAnswers>) -> bool {
    for (id, task, deadline) in pending {
        let (candidates, once) = match tokio::time::timeout_at(deadline, task).await {
            Ok(Ok(candidates)) => (candidates, false),
            Ok(Err(error)) => {
                log::error!("The {id} provider failed: {error}");
                (Vec::new(), true)
            }
            Err(_) => {
                log::warn!("The {id} provider did not finish; its results were left out.");
                (Vec::new(), true)
            }
        };
        if query.cancel.is_cancelled() {
            return false;
        }
        late.store(&query.text, id, candidates, once);
    }
    !query.cancel.is_cancelled()
}

/// Resolves when late answers for a search are ready to be fetched.
pub struct LateResults(std::pin::Pin<Box<dyn std::future::Future<Output = bool> + Send>>);

impl LateResults {
    fn new(future: impl std::future::Future<Output = bool> + Send + 'static) -> Self {
        Self(Box::pin(future))
    }

    /// True when searching the same text again now returns more results.
    pub async fn arrived(self) -> bool {
        self.0.await
    }
}

pub struct SearchOutcome {
    pub results: Vec<SearchResult>,
    /// Set while a slow provider is still working on this query.
    pub late: Option<LateResults>,
}

pub struct Registry {
    providers: Vec<Arc<dyn Provider>>,
    late: Arc<LateAnswers>,
    issued: Mutex<IssuedIds>,
    usage: Arc<Usage>,
    /// The largest search sequence seen in this panel session.
    newest_sequence: Arc<AtomicU64>,
    refresh: Arc<RefreshState>,
}

impl Registry {
    /// Fails when two providers share an id or an id is not well formed.
    #[cfg(test)]
    pub fn new(providers: Vec<Arc<dyn Provider>>, usage: Usage) -> Result<Self, String> {
        Self::with_usage(providers, Arc::new(usage))
    }

    /// As `new`, with usage history shared with a provider (web search
    /// orders browsers by it).
    pub fn with_usage(
        providers: Vec<Arc<dyn Provider>>,
        usage: Arc<Usage>,
    ) -> Result<Self, String> {
        for (index, provider) in providers.iter().enumerate() {
            let id = provider.id();
            if !is_provider_id(id) {
                return Err(format!("\"{id}\" is not a valid provider id."));
            }
            if providers[..index].iter().any(|other| other.id() == id) {
                return Err(format!("The provider id \"{id}\" is used twice."));
            }
        }
        Ok(Self {
            providers,
            late: Arc::new(LateAnswers::default()),
            issued: Mutex::new(IssuedIds::default()),
            usage,
            newest_sequence: Arc::new(AtomicU64::new(0)),
            refresh: Arc::new(RefreshState::default()),
        })
    }

    /// Results of every provider that answered within its budget, best
    /// first (see `rank`): match level, then apps before other kinds, then
    /// match score plus usage boost. Rows still equal keep provider order,
    /// then each provider's own order. Starting a search cancels the
    /// previous one.
    ///
    /// A provider that misses its budget but has a `late_budget` keeps
    /// running; `SearchOutcome::late` resolves once its answer is stored, and
    /// the next search for the same text includes it at once.
    ///
    /// Only the providers of `scope` are asked. Both scopes share the
    /// sequence, so a search in one cancels an older one in the other.
    pub async fn search(
        &self,
        raw: &str,
        locale: Locale,
        sequence: u64,
        scope: SearchScope,
    ) -> SearchOutcome {
        self.newest_sequence.fetch_max(sequence, Ordering::AcqRel);
        let cancel = CancelToken {
            newest: Arc::clone(&self.newest_sequence),
            mine: sequence,
        };
        let query = Arc::new(Query::with_cancel(raw, locale, cancel));
        let started = tokio::time::Instant::now();
        let tasks: Vec<_> = self
            .providers
            .iter()
            .filter(|provider| provider.scope() == scope)
            .map(|provider| {
                let work = match self.late.answer(&query.text, provider.id()) {
                    Some(candidates) => Work::Ready(candidates),
                    None => {
                        let provider = Arc::clone(provider);
                        let query = Arc::clone(&query);
                        Work::Running(tokio::task::spawn_blocking(move || provider.search(&query)))
                    }
                };
                (Arc::clone(provider), work)
            })
            .collect();
        let mut scored = Vec::new();
        let mut trailing = Vec::new();
        let mut pending = Vec::new();
        // The tasks run in parallel; each deadline counts from the start.
        for (provider, work) in tasks {
            let id = provider.id();
            let budget = provider.time_budget();
            let rows = if provider.trailing() {
                &mut trailing
            } else {
                &mut scored
            };
            let mut task = match work {
                Work::Ready(candidates) => {
                    rows.extend(candidates.into_iter().filter_map(|c| into_result(id, c)));
                    continue;
                }
                Work::Running(task) => task,
            };
            match tokio::time::timeout_at(started + budget, &mut task).await {
                Ok(Ok(candidates)) => {
                    rows.extend(candidates.into_iter().filter_map(|c| into_result(id, c)))
                }
                Ok(Err(error)) => log::error!("The {id} provider failed: {error}"),
                Err(_) => match provider.late_budget().filter(|_| !provider.trailing()) {
                    Some(late) => pending.push((id, task, started + late)),
                    None => log::warn!(
                        "The {id} provider took longer than {budget:?}; its results were left out."
                    ),
                },
            }
        }
        let results = self.rank(scored, trailing);
        // Issued even if a newer search started: the UI may keep this answer
        // (searches can start out of order), and every id here is the core's.
        {
            let mut issued = lock(&self.issued);
            for result in &results {
                issued.issue(&result.id);
            }
        }
        let late = (!pending.is_empty()).then(|| {
            LateResults::new(wait_for_late(
                pending,
                Arc::clone(&query),
                Arc::clone(&self.late),
            ))
        });
        SearchOutcome { results, late }
    }

    /// Adds the usage boost, orders the rows by match level, apps first
    /// within a level, then score plus usage, keeps the first ones, moves
    /// the leading rows (`leads`) before the rest when there is an app among
    /// them, and puts the trailing rows after them: `MAX_RESULTS` in all,
    /// the trailing rows always included (they are few).
    fn rank(
        &self,
        scored: Vec<(Score, SearchResult)>,
        trailing: Vec<(Score, SearchResult)>,
    ) -> Vec<SearchResult> {
        let trailing: Vec<SearchResult> = trailing
            .into_iter()
            .take(MAX_RESULTS)
            .map(|(_, result)| result)
            .collect();
        let room = MAX_RESULTS - trailing.len();
        let now = usage::now_seconds();
        // (match score, match score plus usage boost, row)
        let mut boosted: Vec<(Score, Score, SearchResult)> = scored
            .into_iter()
            .map(|(score, result)| {
                let boost = self.usage.boost(&result.id, now);
                (score, score + boost, result)
            })
            .collect();
        // Better match level first; within a level, apps before the other
        // kinds, then score plus usage. Usage never moves a row to another
        // level, so it orders rows within a level only.
        boosted.sort_by(
            |(left_score, left, left_row), (right_score, right, right_row)| {
                row_level(*right_score, right_row)
                    .cmp(&row_level(*left_score, left_row))
                    .then_with(|| {
                        (right_row.kind == ResultKind::App).cmp(&(left_row.kind == ResultKind::App))
                    })
                    .then_with(|| right.cmp(left))
            },
        );
        self.keep_max_rows(&mut boosted);
        // The first `room` rows in that order are kept, whatever their kind,
        // so many apps matching one letter never crowd out a command that
        // matches better (they do crowd out other rows of their own level);
        // the leading rows are then moved up among them.
        boosted.truncate(room);
        let leading_app = boosted
            .iter()
            .any(|(score, _, result)| result.kind == ResultKind::App && leads(*score, result));
        if leading_app {
            // Stable: each group keeps the order above.
            let (leading, rest): (Vec<_>, Vec<_>) = boosted
                .into_iter()
                .partition(|(score, _, result)| leads(*score, result));
            boosted = leading.into_iter().chain(rest).collect();
        }
        boosted
            .into_iter()
            .map(|(_, _, result)| result)
            .chain(trailing)
            .collect()
    }

    /// Drops the rows past each provider's `max_rows`, from rows sorted
    /// best first (with the usage boost).
    fn keep_max_rows(&self, sorted: &mut Vec<(Score, Score, SearchResult)>) {
        let caps: Vec<(&str, usize)> = self
            .providers
            .iter()
            .filter_map(|provider| provider.max_rows().map(|rows| (provider.id(), rows)))
            .collect();
        if caps.is_empty() {
            return;
        }
        let mut kept = vec![0_usize; caps.len()];
        sorted.retain(|(_, _, result)| {
            let Ok((provider_id, _)) = split_result_id(&result.id) else {
                return true;
            };
            let Some(position) = caps.iter().position(|(id, _)| *id == provider_id) else {
                return true;
            };
            kept[position] += 1;
            kept[position] <= caps[position].1
        });
    }

    /// The action of a result a recent search returned. Ids the core did not
    /// issue are `Unknown`, whatever they look like.
    pub fn resolve(&self, id: &str) -> Result<Action, ResolveError> {
        let (provider_id, key) = split_result_id(id).map_err(ResolveError::Malformed)?;
        if !lock(&self.issued).contains(id) {
            return Err(ResolveError::Unknown);
        }
        self.providers
            .iter()
            .find(|provider| provider.id() == provider_id)
            .and_then(|provider| provider.resolve(key))
            .ok_or(ResolveError::Unknown)
    }

    /// The "Show in Finder/Explorer" action of an issued result.
    pub fn resolve_reveal(&self, id: &str) -> Result<Action, ResolveError> {
        self.resolve(id)?
            .reveal()
            .ok_or(ResolveError::NotRevealable)
    }

    /// Counts a run for ranking, under the result id, or for a trailing
    /// provider under the id it names (if any). True if something was
    /// counted; the caller then persists `usage()` off the async runtime.
    pub fn record_use(&self, id: &str) -> bool {
        let uncounted = split_result_id(id).is_ok_and(|(provider_id, _)| {
            self.providers
                .iter()
                .any(|provider| provider.id() == provider_id && !provider.counts_use())
        });
        if uncounted {
            return false;
        }
        let trailing = split_result_id(id).ok().and_then(|(provider_id, key)| {
            self.providers
                .iter()
                .find(|provider| provider.id() == provider_id && provider.trailing())
                .map(|provider| provider.usage_id(key))
        });
        let counted = match trailing {
            Some(Some(usage_id)) => usage_id,
            Some(None) => return false,
            None => id.to_owned(),
        };
        self.usage.record(&counted, usage::now_seconds());
        true
    }

    pub fn usage(&self) -> Arc<Usage> {
        Arc::clone(&self.usage)
    }

    /// The panel opened: late answers belong to the previous session. The
    /// sequence is forgotten too, so a panel page that was reloaded (and
    /// counts from 1 again) is not taken for an old one; the UI keeps
    /// counting up across openings, so a late request from the previous
    /// session is still older than the new ones.
    pub fn panel_opened(&self) {
        self.late.clear();
        self.newest_sequence.store(0, Ordering::Release);
        for provider in &self.providers {
            provider.panel_opened();
        }
        self.refresh_in_background(false);
    }

    /// Rebuilds provider indexes on a background thread, unless a rebuild is
    /// running or (without `force`) one finished within `REFRESH_INTERVAL`.
    pub fn refresh_in_background(&self, force: bool) {
        let fresh = lock(&self.refresh.last).is_some_and(|last| last.elapsed() < REFRESH_INTERVAL);
        if (fresh && !force) || self.refresh.running.swap(true, Ordering::AcqRel) {
            return;
        }
        let providers = self.providers.clone();
        let state = Arc::clone(&self.refresh);
        let spawned = std::thread::Builder::new()
            .name("ratelpaw-index".into())
            .spawn(move || {
                let guard = RefreshGuard(state);
                let started = Instant::now();
                for provider in &providers {
                    provider.refresh();
                }
                *lock(&guard.0.last) = Some(Instant::now());
                log::info!("Indexes refreshed in {:?}.", started.elapsed());
            });
        if let Err(error) = spawned {
            log::error!("The index could not be refreshed: {error}");
            self.refresh.running.store(false, Ordering::Release);
        }
    }

    /// A search with the next sequence, as the panel would send it in its
    /// default mode.
    #[cfg(test)]
    async fn search_next(&self, raw: &str, locale: Locale) -> SearchOutcome {
        self.search_next_in(raw, locale, SearchScope::Apps).await
    }

    /// `search_next` in `scope`.
    #[cfg(test)]
    async fn search_next_in(&self, raw: &str, locale: Locale, scope: SearchScope) -> SearchOutcome {
        let sequence = self.newest_sequence.load(Ordering::Acquire) + 1;
        self.search(raw, locale, sequence, scope).await
    }

    #[cfg(test)]
    fn is_refreshing(&self) -> bool {
        self.refresh.running.load(Ordering::Acquire)
    }
}

/// How far below a match a row can score and stay at that match's level:
/// room for the other keyboard layout (`LAYOUT_PENALTY`, 50) and for the
/// steps between a bookmark's title, folder and URL (40, see
/// `bookmarks`), while the next weaker match (200 below) is a level down.
const LEVEL_SPAN: Score = 99;
/// The lowest score of each level, best first: above any exact title with
/// its usage (the calculator's), then exact, prefix, word prefix and
/// substring. Below the last is scattered letters.
const LEVEL_FLOORS: [Score; 5] = [
    matcher::EXACT + usage::MAX_BOOST + 1,
    matcher::EXACT - LEVEL_SPAN,
    matcher::PREFIX - LEVEL_SPAN,
    matcher::WORD_PREFIX - LEVEL_SPAN,
    matcher::SUBSTRING - LEVEL_SPAN,
];
// Each level holds its match read with the other layout, and stops above
// the next weaker match.
const _: () = assert!(LEVEL_SPAN >= matcher::LAYOUT_PENALTY);
const _: () = assert!(matcher::PREFIX < matcher::EXACT - LEVEL_SPAN);
const _: () = assert!(matcher::WORD_PREFIX < matcher::PREFIX - LEVEL_SPAN);
const _: () = assert!(matcher::SUBSTRING < matcher::WORD_PREFIX - LEVEL_SPAN);
const _: () = assert!(matcher::SUBSEQUENCE < matcher::SUBSTRING - LEVEL_SPAN);

/// The match level of a score (`LEVEL_FLOORS`): exact, prefix, word
/// prefix, substring or scattered letters, each including its reading in
/// the other keyboard layout, and the calculator's level above them. A
/// higher level is a better match.
fn match_level(score: Score) -> u8 {
    let below = LEVEL_FLOORS.iter().filter(|&&floor| score < floor).count();
    (LEVEL_FLOORS.len() - below) as u8
}

/// The level a row is ranked by. Files and folders (`SearchScope::Files`) all
/// share one: their scores are halved (`files`), so the match levels do not
/// apply, and they rank by score plus usage alone.
fn row_level(score: Score, result: &SearchResult) -> u8 {
    if matches!(result.kind, ResultKind::File | ResultKind::Folder) {
        0
    } else {
        match_level(score)
    }
}

/// The weakest match that lets an app lead: the start of its name or of a
/// word in it. An app found by a substring or scattered letters (`quit` in
/// QuickTime Player) does not lead: it stays at its match level, first
/// among the rows of that level. Text typed with
/// the other keyboard layout costs `LAYOUT_PENALTY`, so `ㅊㅗㄱㅐㅡㄷ` (chrome)
/// leads like `chrome`; both thresholds stay above the next weaker match.
const APP_LEAD_SCORE: Score = matcher::WORD_PREFIX - matcher::LAYOUT_PENALTY;
/// The weakest match for which any other row leads: its title or keyword
/// exactly, in either keyboard layout.
const EXACT_LEAD_SCORE: Score = matcher::EXACT - matcher::LAYOUT_PENALTY;

/// Rows listed before the others when the query found an app that leads
/// (`match_score` is without the usage boost, so use never moves a row
/// into the group): apps matching at least at `APP_LEAD_SCORE`, any row
/// whose title or keyword is exactly what was typed (`quit` → Quit
/// ratelpaw), and a quicklink its keyword filled in (`g rust`); the user
/// named the last two. Within the group the ranking order (match level,
/// apps first, score and usage) stays. An empty query finds no app, so the suggestions list is
/// unchanged.
fn leads(match_score: Score, result: &SearchResult) -> bool {
    match result.kind {
        ResultKind::App => match_score >= APP_LEAD_SCORE,
        ResultKind::Quicklink
            if result
                .argument
                .as_ref()
                .is_some_and(|argument| argument.value.is_some()) =>
        {
            true
        }
        // Named by its keyword (`tr hello`), like a filled-in quicklink.
        ResultKind::Translate => true,
        // Arithmetic is not a name: what was typed asks for its result.
        ResultKind::Calculator => true,
        // An address typed asks to be opened, like arithmetic its result.
        ResultKind::Url => true,
        // Ranked a level below other rows (see `bookmarks`), so even an
        // exact title stays out of the group.
        ResultKind::Bookmark => false,
        _ => match_score >= EXACT_LEAD_SCORE,
    }
}

/// `None` when the id would be longer than the UI accepts; such a result
/// could never be run, so it is not shown.
fn into_result(provider_id: &str, candidate: Candidate) -> Option<(Score, SearchResult)> {
    let id = format!("{provider_id}{ID_SEPARATOR}{}", candidate.key);
    if id.len() > MAX_RESULT_ID_BYTES {
        return None;
    }
    let result = SearchResult {
        id,
        title: candidate.title,
        subtitle: candidate.subtitle,
        kind: candidate.kind,
        icon: candidate.icon,
        revealable: candidate.revealable,
        argument: candidate.argument,
    };
    Some((candidate.score, result))
}

fn is_provider_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Splits `"<provider>:<key>"`. The key may itself contain `:`.
pub fn split_result_id(id: &str) -> Result<(&str, &str), String> {
    if id.len() > MAX_RESULT_ID_BYTES {
        return Err(format!(
            "A result id is longer than {MAX_RESULT_ID_BYTES} bytes."
        ));
    }
    match id.split_once(ID_SEPARATOR) {
        Some((provider, key)) if is_provider_id(provider) && !key.is_empty() => Ok((provider, key)),
        _ => Err("A result id must look like \"provider:key\".".into()),
    }
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, sync::atomic::AtomicUsize};

    use super::*;

    /// A provider with fixed candidates, to test merging and resolving.
    struct Fixed {
        id: &'static str,
        candidates: Vec<(&'static str, Score)>,
    }

    impl Provider for Fixed {
        fn id(&self) -> &'static str {
            self.id
        }

        fn search(&self, _query: &Query) -> Vec<Candidate> {
            self.candidates
                .iter()
                .map(|(key, score)| candidate(key, *score))
                .collect()
        }

        fn resolve(&self, key: &str) -> Option<Action> {
            match key {
                "quit" => Some(Action::Quit),
                "file" => Some(Action::Open(PathBuf::from("/tmp/file.txt"))),
                _ => None,
            }
        }
    }

    fn candidate(key: &str, score: Score) -> Candidate {
        Candidate {
            key: key.into(),
            title: key.into(),
            subtitle: None,
            kind: ResultKind::Command,
            icon: None,
            revealable: false,
            argument: None,
            score,
        }
    }

    /// A provider that takes `delay` and stops early when cancelled.
    struct Slow {
        delay: Duration,
        budget: Duration,
        late: Option<Duration>,
        finished: Arc<AtomicUsize>,
        cancelled: Arc<AtomicUsize>,
    }

    impl Slow {
        fn new(delay: Duration, budget: Duration, late: Option<Duration>) -> Self {
            Self {
                delay,
                budget,
                late,
                finished: Arc::new(AtomicUsize::new(0)),
                cancelled: Arc::new(AtomicUsize::new(0)),
            }
        }
    }

    impl Provider for Slow {
        fn id(&self) -> &'static str {
            "slow"
        }

        fn search(&self, query: &Query) -> Vec<Candidate> {
            let deadline = Instant::now() + self.delay;
            while Instant::now() < deadline {
                if query.cancel.is_cancelled() {
                    self.cancelled.fetch_add(1, Ordering::SeqCst);
                    return Vec::new();
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            self.finished.fetch_add(1, Ordering::SeqCst);
            vec![candidate("late", 10_000)]
        }

        fn resolve(&self, _key: &str) -> Option<Action> {
            None
        }

        fn time_budget(&self) -> Duration {
            self.budget
        }

        fn late_budget(&self) -> Option<Duration> {
            self.late
        }
    }

    fn fixed(id: &'static str, candidates: Vec<(&'static str, Score)>) -> Arc<dyn Provider> {
        Arc::new(Fixed { id, candidates })
    }

    fn registry(providers: Vec<Arc<dyn Provider>>) -> Registry {
        Registry::new(providers, Usage::in_memory()).unwrap()
    }

    async fn ids(registry: &Registry, text: &str) -> Vec<String> {
        registry
            .search_next(text, Locale::En)
            .await
            .results
            .into_iter()
            .map(|result| result.id)
            .collect()
    }

    #[tokio::test]
    async fn merges_providers_best_first_and_keeps_ties_in_order() {
        let registry = registry(vec![
            fixed("first", vec![("a", 100), ("b", 500)]),
            fixed("second", vec![("c", 500), ("d", 900)]),
        ]);
        assert_eq!(
            ids(&registry, "x").await,
            ["second:d", "first:b", "second:c", "first:a"]
        );
    }

    #[tokio::test]
    async fn caps_the_number_of_results() {
        let many: Vec<(&'static str, Score)> = vec![("same", 1); MAX_RESULTS + 10];
        let registry = registry(vec![fixed("many", many)]);
        assert_eq!(
            registry.search_next("x", Locale::En).await.results.len(),
            MAX_RESULTS
        );
    }

    #[test]
    fn refuses_duplicate_or_malformed_provider_ids() {
        let usage = Usage::in_memory;
        assert!(Registry::new(vec![fixed("a", vec![]), fixed("a", vec![])], usage()).is_err());
        assert!(Registry::new(vec![fixed("Bad:Id", vec![])], usage()).is_err());
        assert!(Registry::new(vec![fixed("", vec![])], usage()).is_err());
    }

    #[tokio::test]
    async fn resolves_only_ids_a_search_issued() {
        let registry = registry(vec![fixed("cmd", vec![("quit", 1), ("nope", 1)])]);
        // Well formed and known to the provider, but never shown.
        assert_eq!(registry.resolve("cmd:quit"), Err(ResolveError::Unknown));
        registry.search_next("q", Locale::En).await;
        assert_eq!(registry.resolve("cmd:quit"), Ok(Action::Quit));
        // Issued, but the provider no longer knows it.
        assert_eq!(registry.resolve("cmd:nope"), Err(ResolveError::Unknown));
        assert_eq!(registry.resolve("other:quit"), Err(ResolveError::Unknown));
        // A made-up path is not run even though the provider could open it.
        assert_eq!(registry.resolve("cmd:file"), Err(ResolveError::Unknown));
        for malformed in ["", "cmd", "cmd:", ":quit", "CMD:quit", "c d:quit"] {
            assert!(
                matches!(registry.resolve(malformed), Err(ResolveError::Malformed(_))),
                "{malformed}"
            );
        }
        let long = format!("cmd:{}", "x".repeat(MAX_RESULT_ID_BYTES));
        assert!(matches!(
            registry.resolve(&long),
            Err(ResolveError::Malformed(_))
        ));
    }

    #[tokio::test]
    async fn reveals_only_results_with_a_location() {
        let registry = registry(vec![fixed("cmd", vec![("quit", 1), ("file", 1)])]);
        registry.search_next("x", Locale::En).await;
        assert_eq!(
            registry.resolve_reveal("cmd:file"),
            Ok(Action::Reveal(PathBuf::from("/tmp/file.txt")))
        );
        assert_eq!(
            registry.resolve_reveal("cmd:quit"),
            Err(ResolveError::NotRevealable)
        );
    }

    #[tokio::test]
    async fn leaves_out_ids_too_long_to_run() {
        let long: &'static str = "k".repeat(MAX_RESULT_ID_BYTES).leak();
        let registry = registry(vec![fixed("cmd", vec![(long, 5), ("ok", 1)])]);
        assert_eq!(ids(&registry, "x").await, ["cmd:ok"]);
    }

    #[tokio::test]
    async fn usage_orders_equal_matches_but_never_crosses_a_match_level() {
        let registry = registry(vec![fixed(
            "app",
            vec![("first", matcher::PREFIX), ("second", matcher::PREFIX)],
        )]);
        assert_eq!(ids(&registry, "x").await, ["app:first", "app:second"]);
        registry.record_use("app:second");
        assert_eq!(ids(&registry, "x").await, ["app:second", "app:first"]);
        // "safari": Safari is exact; Safari Technology Preview, a prefix
        // match, never passes it however often it is used.
        let registry = registry_with_usage(
            vec![fixed(
                "app",
                vec![
                    ("/Applications/Safari.app", matcher::EXACT),
                    (
                        "/Applications/Safari Technology Preview.app",
                        matcher::PREFIX,
                    ),
                ],
            )],
            &["app:/Applications/Safari Technology Preview.app"; 500],
        );
        assert_eq!(
            ids(&registry, "x").await,
            [
                "app:/Applications/Safari.app",
                "app:/Applications/Safari Technology Preview.app"
            ]
        );
        let gaps = [
            matcher::EXACT - matcher::PREFIX,
            matcher::PREFIX - matcher::WORD_PREFIX,
            matcher::WORD_PREFIX - matcher::SUBSTRING,
            matcher::SUBSTRING - matcher::SUBSEQUENCE,
        ];
        assert!(gaps.iter().all(|gap| usage::MAX_BOOST < *gap));
    }

    /// A provider whose candidates have their own kinds and arguments.
    struct Kinded {
        id: &'static str,
        candidates: Vec<Candidate>,
    }

    impl Provider for Kinded {
        fn id(&self) -> &'static str {
            self.id
        }

        fn search(&self, query: &Query) -> Vec<Candidate> {
            if query.text.is_empty() {
                return Vec::new();
            }
            self.candidates.clone()
        }

        fn resolve(&self, _key: &str) -> Option<Action> {
            None
        }
    }

    fn kinded(id: &'static str, candidates: Vec<(&str, ResultKind, Score)>) -> Arc<dyn Provider> {
        Arc::new(Kinded {
            id,
            candidates: candidates
                .into_iter()
                .map(|(key, kind, score)| Candidate {
                    kind,
                    ..candidate(key, score)
                })
                .collect(),
        })
    }

    #[tokio::test]
    async fn apps_come_first_when_the_query_finds_one() {
        // "sc": the screen saver command (keyword "screensaver"), a bookmark
        // and a script match as well as Screenshot, and come first by
        // provider order; the apps still lead.
        let registry = registry(vec![
            kinded(
                "builtin",
                vec![
                    ("screen-saver", ResultKind::Command, matcher::PREFIX),
                    ("settings", ResultKind::Command, matcher::SUBSEQUENCE),
                ],
            ),
            kinded(
                "app",
                vec![
                    ("Screenshot", ResultKind::App, matcher::PREFIX),
                    ("Script Editor", ResultKind::App, matcher::PREFIX),
                ],
            ),
            kinded(
                "bookmark",
                vec![("scanner", ResultKind::Bookmark, matcher::PREFIX)],
            ),
            kinded(
                "script",
                vec![("scale.sh", ResultKind::Script, matcher::PREFIX)],
            ),
        ]);
        assert_eq!(
            ids(&registry, "sc").await,
            [
                "app:Screenshot",
                "app:Script Editor",
                "builtin:screen-saver",
                "bookmark:scanner",
                "script:scale.sh",
                "builtin:settings",
            ]
        );
        // Usage still orders equal apps among themselves.
        registry.record_use("app:Script Editor");
        let found = ids(&registry, "sc").await;
        assert_eq!(found[..2], ["app:Script Editor", "app:Screenshot"]);
    }

    #[tokio::test]
    async fn an_app_matching_only_scattered_letters_does_not_lead() {
        // "quit": Quit ratelpaw by its keyword, QuickTime Player by
        // scattered letters, and a script by a substring.
        let registry = registry(vec![
            kinded(
                "app",
                vec![("QuickTime Player", ResultKind::App, matcher::SUBSEQUENCE)],
            ),
            kinded(
                "script",
                vec![("requite.sh", ResultKind::Script, matcher::SUBSTRING)],
            ),
            kinded(
                "builtin",
                vec![("quit", ResultKind::Command, matcher::EXACT)],
            ),
        ]);
        assert_eq!(
            ids(&registry, "quit").await,
            ["builtin:quit", "script:requite.sh", "app:QuickTime Player"]
        );
        // A substring app is no stronger: it stays below a better match.
        let registry = registry_with_usage(
            vec![
                kinded(
                    "app",
                    vec![("Print Centerline", ResultKind::App, matcher::SUBSTRING)],
                ),
                kinded(
                    "window",
                    vec![("center-third", ResultKind::Command, matcher::PREFIX)],
                ),
            ],
            &["app:Print Centerline"; 50],
        );
        assert_eq!(
            ids(&registry, "enter").await,
            ["window:center-third", "app:Print Centerline"]
        );
    }

    #[tokio::test]
    async fn a_match_typed_with_the_other_layout_still_leads() {
        // `ㅊㅗㄱㅐㅡㄷ`: Google Chrome by a word in the other layout, and a
        // file that starts with the converted text.
        let chrome = registry(vec![
            kinded(
                "file",
                vec![(
                    "chrome-notes.txt",
                    ResultKind::File,
                    matcher::PREFIX - matcher::LAYOUT_PENALTY,
                )],
            ),
            kinded(
                "app",
                vec![(
                    "Google Chrome",
                    ResultKind::App,
                    matcher::WORD_PREFIX - matcher::LAYOUT_PENALTY,
                )],
            ),
        ]);
        assert_eq!(
            ids(&chrome, "ㅊㅗㄱㅐㅡㄷ").await,
            ["app:Google Chrome", "file:chrome-notes.txt"]
        );
        // The thresholds stay above the next weaker match.
        const { assert!(APP_LEAD_SCORE > matcher::SUBSTRING) };
        const { assert!(EXACT_LEAD_SCORE > matcher::PREFIX) };
    }

    #[tokio::test]
    async fn an_exact_name_or_keyword_leads_with_the_apps() {
        // "settings": the command's keyword is exact, System Settings
        // matches a word; a script that starts with the text matches better
        // than System Settings but is not exact, so it follows the group.
        let settings = registry(vec![
            kinded(
                "script",
                vec![("settings-sync.sh", ResultKind::Script, matcher::PREFIX)],
            ),
            kinded(
                "app",
                vec![("System Settings", ResultKind::App, matcher::WORD_PREFIX)],
            ),
            kinded(
                "builtin",
                vec![("open-settings", ResultKind::Command, matcher::EXACT)],
            ),
        ]);
        assert_eq!(
            ids(&settings, "settings").await,
            [
                "builtin:open-settings",
                "app:System Settings",
                "script:settings-sync.sh"
            ]
        );
        // "center": Center Window by its keyword, Print Center by a word.
        let center = registry(vec![
            kinded(
                "app",
                vec![("Print Center", ResultKind::App, matcher::WORD_PREFIX)],
            ),
            kinded(
                "window",
                vec![
                    ("center", ResultKind::Command, matcher::EXACT),
                    ("center-third", ResultKind::Command, matcher::PREFIX),
                ],
            ),
        ]);
        assert_eq!(
            ids(&center, "center").await,
            ["window:center", "app:Print Center", "window:center-third"]
        );
    }

    #[tokio::test]
    async fn many_apps_never_crowd_out_a_better_row() {
        // One letter: more apps than fit, all matching a word, and a
        // command that matches better.
        let names: Vec<String> = (0..MAX_RESULTS + 10)
            .map(|index| format!("App {index:02}"))
            .collect();
        let apps = names
            .iter()
            .map(|name| (name.as_str(), ResultKind::App, matcher::WORD_PREFIX))
            .collect();
        let registry = registry(vec![
            kinded("app", apps),
            kinded(
                "builtin",
                vec![
                    ("restart", ResultKind::Command, matcher::PREFIX),
                    ("weak", ResultKind::Command, matcher::SUBSEQUENCE),
                ],
            ),
        ]);
        let found = ids(&registry, "r").await;
        assert_eq!(found.len(), MAX_RESULTS);
        // The first 50: the better command and 49 apps, apps first.
        assert_eq!(found[MAX_RESULTS - 1], "builtin:restart");
        assert!(found[..MAX_RESULTS - 1]
            .iter()
            .all(|id| id.starts_with("app:")));
        assert!(!found.contains(&"builtin:weak".to_owned()));
    }

    #[tokio::test]
    async fn without_an_app_the_order_is_by_score() {
        let registry = registry(vec![
            kinded(
                "bookmark",
                vec![("a", ResultKind::Bookmark, matcher::EXACT)],
            ),
            kinded(
                "builtin",
                vec![("quit", ResultKind::Command, matcher::PREFIX)],
            ),
        ]);
        assert_eq!(ids(&registry, "a").await, ["bookmark:a", "builtin:quit"]);
        // An empty query lists what it did before: no app answers it.
        assert!(ids(&registry, "").await.is_empty());
    }

    #[tokio::test]
    async fn a_quicklink_filled_in_by_its_keyword_stays_among_the_apps() {
        let filled = Candidate {
            kind: ResultKind::Quicklink,
            argument: Some(ResultArgument {
                placeholder: "Query".into(),
                required: true,
                value: Some("rust".into()),
            }),
            ..candidate("google", matcher::EXACT - 1)
        };
        let plain_link = Candidate {
            kind: ResultKind::Quicklink,
            ..candidate("github", matcher::PREFIX)
        };
        let registry = registry(vec![
            Arc::new(Kinded {
                id: "quicklink",
                candidates: vec![filled, plain_link],
            }),
            kinded(
                "app",
                vec![
                    ("Rust Tool", ResultKind::App, matcher::SUBSEQUENCE),
                    ("G", ResultKind::App, matcher::EXACT),
                ],
            ),
        ]);
        assert_eq!(
            ids(&registry, "g rust").await,
            [
                "app:G",
                "quicklink:google",
                "quicklink:github",
                "app:Rust Tool"
            ]
        );
    }

    #[tokio::test]
    async fn trailing_rows_stay_last_after_the_apps() {
        let registry = registry(vec![
            kinded(
                "builtin",
                vec![("screen-saver", ResultKind::Command, matcher::PREFIX)],
            ),
            kinded(
                "app",
                vec![("Screenshot", ResultKind::App, matcher::PREFIX)],
            ),
            Arc::new(Trailing),
        ]);
        assert_eq!(
            ids(&registry, "sc").await,
            ["app:Screenshot", "builtin:screen-saver", "web:search"]
        );
    }

    #[tokio::test]
    async fn a_translation_named_by_its_keyword_leads_and_is_never_counted() {
        // "tr hello" also finds an app well (say an app named "Tr Hello"):
        // the translation row was asked for by name, so it joins the lead.
        let translate: Arc<dyn Provider> = Arc::new(translate::Translate::new(
            crate::translator::Translator::Google,
        ));
        let registry = registry(vec![
            kinded(
                "app",
                vec![("Trello", ResultKind::App, matcher::WORD_PREFIX)],
            ),
            kinded(
                "builtin",
                vec![("restart", ResultKind::Command, matcher::PREFIX)],
            ),
            Arc::clone(&translate),
        ]);
        let found = ids(&registry, "tr hello").await;
        assert_eq!(found.len(), 3);
        assert!(found[0].starts_with("translate:"), "{found:?}");
        assert_eq!(found[1], "app:Trello");
        assert!(!registry.record_use(&found[0]));
        assert!(registry.record_use("app:Trello"));
        let usage = registry.usage();
        assert!(usage.boost(&found[0], usage::now_seconds()) == 0);
    }

    #[tokio::test]
    async fn a_calculation_comes_first_and_is_never_counted() {
        // Even above an exact title the user runs all the time, and with
        // an app leading.
        let registry = registry_with_usage(
            vec![
                kinded("app", vec![("1+1", ResultKind::App, matcher::EXACT)]),
                kinded(
                    "builtin",
                    vec![("one", ResultKind::Command, matcher::EXACT)],
                ),
                Arc::new(calculator::Calculator),
                Arc::new(Trailing),
            ],
            &[
                "app:1+1",
                "app:1+1",
                "app:1+1",
                "builtin:one",
                "builtin:one",
            ],
        );
        let found = ids(&registry, "1+1").await;
        assert_eq!(found, ["calc:2", "app:1+1", "builtin:one", "web:search"]);
        assert_eq!(registry.resolve("calc:2"), Ok(Action::CopyText("2".into())));
        assert!(!registry.record_use("calc:2"));
        let usage = registry.usage();
        assert_eq!(usage.boost("calc:2", usage::now_seconds()), 0);
        // A lone number is no calculation.
        assert!(!ids(&registry, "770000")
            .await
            .iter()
            .any(|id| id.starts_with("calc:")));
    }

    #[tokio::test]
    async fn an_address_comes_first_and_is_never_counted() {
        // Above a much-used row that merely starts with the text, and with
        // an app leading.
        let registry = registry_with_usage(
            vec![
                kinded(
                    "app",
                    vec![("naver.com helper", ResultKind::App, matcher::PREFIX)],
                ),
                kinded(
                    "builtin",
                    vec![("naver.com tool", ResultKind::Command, matcher::PREFIX)],
                ),
                Arc::new(calculator::Calculator),
                Arc::new(address::Addresses::new()),
                Arc::new(Trailing),
            ],
            &[
                "app:naver.com helper",
                "app:naver.com helper",
                "app:naver.com helper",
                "builtin:naver.com tool",
                "builtin:naver.com tool",
            ],
        );
        let found = ids(&registry, "naver.com").await;
        assert_eq!(found.len(), 4);
        assert!(found[0].starts_with("url:"), "{found:?}");
        assert_eq!(
            found[1..],
            [
                "app:naver.com helper",
                "builtin:naver.com tool",
                "web:search"
            ]
        );
        assert_eq!(
            registry.resolve(&found[0]),
            Ok(Action::OpenUrl("https://naver.com/".into()))
        );
        assert!(!registry.record_use(&found[0]));
        let usage = registry.usage();
        assert_eq!(usage.boost(&found[0], usage::now_seconds()), 0);
        // A file name is no address.
        assert!(!ids(&registry, "file.txt")
            .await
            .iter()
            .any(|id| id.starts_with("url:")));
    }

    #[tokio::test]
    async fn an_app_comes_first_among_equal_matches() {
        // Both found inside a word; the command was run often, the app never.
        let used = registry_with_usage(
            vec![
                kinded(
                    "app",
                    vec![("Big Reader", ResultKind::App, matcher::SUBSTRING)],
                ),
                kinded(
                    "builtin",
                    vec![("Open Reader", ResultKind::Command, matcher::SUBSTRING)],
                ),
            ],
            &[
                "builtin:Open Reader",
                "builtin:Open Reader",
                "builtin:Open Reader",
            ],
        );
        assert_eq!(
            ids(&used, "eader").await,
            ["app:Big Reader", "builtin:Open Reader"]
        );
        // A better match still comes first, app or not.
        let better = registry(vec![
            kinded(
                "app",
                vec![("Big Reader", ResultKind::App, matcher::SUBSTRING)],
            ),
            kinded(
                "builtin",
                vec![("Open Reader", ResultKind::Command, matcher::PREFIX)],
            ),
        ]);
        assert_eq!(
            ids(&better, "eader").await,
            ["builtin:Open Reader", "app:Big Reader"]
        );
        // `git`: RatelGit by the word its capital starts, a bookmark by its
        // title's start less the bookmark penalty; the app comes first.
        let git = registry(vec![
            kinded(
                "bookmark",
                vec![(
                    "GitHub Actions",
                    ResultKind::Bookmark,
                    matcher::PREFIX - 200,
                )],
            ),
            kinded(
                "app",
                vec![("RatelGit", ResultKind::App, matcher::WORD_PREFIX)],
            ),
        ]);
        assert_eq!(
            ids(&git, "git").await,
            ["app:RatelGit", "bookmark:GitHub Actions"]
        );
    }

    #[test]
    fn each_match_has_its_own_level() {
        use matcher::{EXACT, LAYOUT_PENALTY, PREFIX, SUBSEQUENCE, SUBSTRING, WORD_PREFIX};
        // Each match, as typed and read with the other layout, is at its own
        // level; floors 1151, 901, 701, 501 and 301.
        let matches = [EXACT, PREFIX, WORD_PREFIX, SUBSTRING, SUBSEQUENCE];
        for (index, score) in matches.into_iter().enumerate() {
            let level = match_level(score);
            assert_eq!(match_level(score - LAYOUT_PENALTY), level, "{score}");
            assert_eq!(match_level(score - LEVEL_SPAN), level, "{score}");
            if let Some(&weaker) = matches.get(index + 1) {
                assert_eq!(match_level(weaker), level - 1, "{score}");
            }
        }
        assert_eq!(match_level(0), match_level(SUBSEQUENCE));
        assert_eq!(
            match_level(SUBSTRING - LEVEL_SPAN - 1),
            match_level(SUBSEQUENCE)
        );
        // A keyword (quicklink, translation) or a typed address: exact.
        assert_eq!(match_level(EXACT - 1), match_level(EXACT));
        // The calculator, above any exact title with its usage.
        let calculator = EXACT + usage::MAX_BOOST + 1;
        assert_eq!(match_level(calculator), match_level(EXACT) + 1);
        assert_eq!(match_level(EXACT + usage::MAX_BOOST), match_level(EXACT));
        assert_eq!(LEVEL_FLOORS, [calculator, 901, 701, 501, 301]);
    }

    #[tokio::test]
    async fn files_rank_by_score_and_usage_alone() {
        // File scores are halved, so the match levels do not apply: a file
        // or folder run often that matches a word can pass one that starts
        // with the text.
        let registry = registry_with_usage(
            vec![kinded(
                "file",
                vec![
                    ("report.txt", ResultKind::File, matcher::PREFIX / 2),
                    ("old report.txt", ResultKind::File, matcher::WORD_PREFIX / 2),
                    ("old reports", ResultKind::Folder, matcher::WORD_PREFIX / 2),
                ],
            )],
            &[
                &["file:old report.txt"; 20][..],
                &["file:old reports"; 10][..],
            ]
            .concat(),
        );
        assert_eq!(
            ids(&registry, "rep").await,
            ["file:old report.txt", "file:old reports", "file:report.txt"]
        );
    }

    #[tokio::test]
    async fn an_app_named_exactly_like_an_address_stays_first() {
        // Never used, against a much-used prefix match: the exact app is
        // first, the address second.
        let with_app = registry_with_usage(
            vec![
                kinded("app", vec![("zoom.us", ResultKind::App, matcher::EXACT)]),
                kinded(
                    "builtin",
                    vec![("zoom.us tool", ResultKind::Command, matcher::PREFIX)],
                ),
                Arc::new(address::Addresses::new()),
            ],
            &["builtin:zoom.us tool", "builtin:zoom.us tool"],
        );
        let found = ids(&with_app, "zoom.us").await;
        assert_eq!(found.len(), 3);
        assert_eq!(found[0], "app:zoom.us");
        assert!(found[1].starts_with("url:"), "{found:?}");
        assert_eq!(found[2], "builtin:zoom.us tool");
        // A command named exactly so, with no app leading, too.
        let command = registry(vec![
            kinded(
                "builtin",
                vec![("draw.io", ResultKind::Command, matcher::EXACT)],
            ),
            Arc::new(address::Addresses::new()),
        ]);
        let found = ids(&command, "draw.io").await;
        assert_eq!(found[0], "builtin:draw.io");
        assert!(found[1].starts_with("url:"), "{found:?}");
        // Without such an app, the address is first.
        let without = registry(vec![
            kinded("app", vec![("zoom", ResultKind::App, matcher::PREFIX)]),
            Arc::new(address::Addresses::new()),
        ]);
        let found = ids(&without, "zoom.us").await;
        assert!(found[0].starts_with("url:"), "{found:?}");
        assert_eq!(found[1], "app:zoom");
    }

    #[tokio::test]
    async fn settings_rows_rank_by_score_with_apps_leading() {
        let registry = registry(vec![
            kinded(
                "app",
                vec![("Display Menu", ResultKind::App, matcher::PREFIX)],
            ),
            Arc::new(system_settings::SystemSettings::for_platform()),
        ]);
        // Both start with "displ": the app leads.
        let found = ids(&registry, "displ").await;
        assert_eq!(found[0], "app:Display Menu");
        if cfg!(target_os = "macos") {
            assert!(found.contains(&"setting:displays".to_owned()), "{found:?}");
            // Named exactly ("display" is a keyword of Displays), the pane
            // joins the lead, before an app that only starts with it.
            let found = ids(&registry, "display").await;
            assert_eq!(found[..2], ["setting:displays", "app:Display Menu"]);
        }
    }

    /// A trailing provider, like web search.
    struct Trailing;

    impl Provider for Trailing {
        fn id(&self) -> &'static str {
            "web"
        }

        fn search(&self, _query: &Query) -> Vec<Candidate> {
            vec![Candidate {
                kind: ResultKind::Web,
                ..candidate("search", matcher::EXACT * 10)
            }]
        }

        fn resolve(&self, _key: &str) -> Option<Action> {
            None
        }

        fn trailing(&self) -> bool {
            true
        }
    }

    fn registry_with_usage(providers: Vec<Arc<dyn Provider>>, runs: &[&str]) -> Registry {
        let registry = registry(providers);
        for id in runs {
            registry.record_use(id);
        }
        registry
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_slow_provider_is_dropped_after_its_budget() {
        let slow = Arc::new(Slow::new(
            Duration::from_millis(600),
            Duration::from_millis(50),
            None,
        ));
        let registry = registry(vec![fixed("fast", vec![("a", 1)]), slow]);
        let started = Instant::now();
        let outcome = registry.search_next("x", Locale::En).await;
        assert!(outcome.late.is_none());
        let found: Vec<String> = outcome
            .results
            .into_iter()
            .map(|result| result.id)
            .collect();
        assert_eq!(found, ["fast:a"]);
        let waited = started.elapsed();
        assert!(waited < Duration::from_millis(400), "waited {waited:?}");
        // Its late answer cannot be run either.
        assert_eq!(registry.resolve("slow:late"), Err(ResolveError::Unknown));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_new_search_cancels_the_previous_one() {
        let slow = Arc::new(Slow::new(
            Duration::from_millis(800),
            Duration::from_millis(3000),
            None,
        ));
        let cancelled = Arc::clone(&slow.cancelled);
        let registry = Arc::new(registry(vec![slow]));
        let first = {
            let registry = Arc::clone(&registry);
            tokio::spawn(async move { registry.search_next("a", Locale::En).await.results })
        };
        tokio::time::sleep(Duration::from_millis(50)).await;
        let second = {
            let registry = Arc::clone(&registry);
            tokio::spawn(async move { registry.search_next("ab", Locale::En).await.results })
        };
        let started = Instant::now();
        assert!(first.await.unwrap().is_empty());
        assert!(started.elapsed() < Duration::from_millis(600));
        assert_eq!(cancelled.load(Ordering::SeqCst), 1);
        second.abort();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_late_answer_is_offered_to_the_next_search_of_the_same_text() {
        let slow = Arc::new(Slow::new(
            Duration::from_millis(150),
            Duration::from_millis(20),
            Some(Duration::from_secs(2)),
        ));
        let finished = Arc::clone(&slow.finished);
        let registry = registry(vec![fixed("fast", vec![("a", 1)]), slow]);
        let first = registry.search_next("x", Locale::En).await;
        assert_eq!(first.results.len(), 1, "answers with the fast rows first");
        assert!(!lock(&registry.issued).contains("slow:late"));
        assert!(first.late.expect("a late answer is coming").arrived().await);
        assert_eq!(finished.load(Ordering::SeqCst), 1);
        let started = Instant::now();
        let second = registry.search_next("x", Locale::En).await;
        assert!(
            started.elapsed() < Duration::from_millis(100),
            "served from the late answer"
        );
        assert!(second.late.is_none());
        let found: Vec<String> = second.results.into_iter().map(|result| result.id).collect();
        assert_eq!(found, ["slow:late", "fast:a"]);
        assert_eq!(finished.load(Ordering::SeqCst), 1, "not searched again");
        // Only now that it was shown may it be run.
        assert!(lock(&registry.issued).contains("slow:late"));
        // Another text searches again.
        let other = registry.search_next("y", Locale::En).await;
        assert!(other.late.is_some());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_late_answer_for_an_abandoned_query_is_not_announced() {
        let slow = Arc::new(Slow::new(
            Duration::from_millis(300),
            Duration::from_millis(20),
            Some(Duration::from_secs(2)),
        ));
        let registry = registry(vec![slow]);
        let first = registry.search_next("x", Locale::En).await;
        let late = first.late.expect("still running");
        // The user typed on: the first search is cancelled.
        tokio::time::sleep(Duration::from_millis(30)).await;
        let _second = registry.search_next("xy", Locale::En).await;
        assert!(!late.arrived().await);
    }

    /// Answers with the query text as its key, to tell searches apart.
    struct Echo;

    impl Provider for Echo {
        fn id(&self) -> &'static str {
            "echo"
        }

        fn search(&self, query: &Query) -> Vec<Candidate> {
            vec![candidate(&query.text, 1)]
        }

        fn resolve(&self, _key: &str) -> Option<Action> {
            Some(Action::Quit)
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ids_of_a_superseded_search_are_still_issued() {
        let slow = Arc::new(Slow::new(
            Duration::from_millis(300),
            Duration::from_millis(1000),
            None,
        ));
        let registry = Arc::new(registry(vec![Arc::new(Echo), slow]));
        let first = {
            let registry = Arc::clone(&registry);
            tokio::spawn(async move { registry.search_next("a", Locale::En).await.results })
        };
        tokio::time::sleep(Duration::from_millis(50)).await;
        registry.search_next("ab", Locale::En).await;
        let first = first.await.unwrap();
        assert_eq!(first[0].id, "echo:a");
        // The UI may still show the older answer; its rows can be run.
        assert_eq!(registry.resolve("echo:a"), Ok(Action::Quit));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn only_searches_with_a_smaller_sequence_are_cancelled() {
        let slow = Arc::new(Slow::new(
            Duration::from_millis(150),
            Duration::from_millis(1000),
            None,
        ));
        let cancelled = Arc::clone(&slow.cancelled);
        let registry = Arc::new(registry(vec![slow]));
        // The UI sent 1 ("ab") then 2 ("abc"); the core receives 2 first.
        let newer = {
            let registry = Arc::clone(&registry);
            tokio::spawn(async move {
                registry
                    .search("abc", Locale::En, 2, SearchScope::Apps)
                    .await
                    .results
            })
        };
        tokio::time::sleep(Duration::from_millis(30)).await;
        let older = registry
            .search("ab", Locale::En, 1, SearchScope::Apps)
            .await
            .results;
        let newer = newer.await.unwrap();
        assert_eq!(newer.len(), 1, "2 is not cancelled by 1 arriving later");
        assert!(older.is_empty(), "1 is cancelled: 2 was already seen");
        assert_eq!(cancelled.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_reopened_panel_starts_counting_again() {
        let registry = registry(vec![Arc::new(Echo)]);
        registry
            .search("a", Locale::En, 50, SearchScope::Apps)
            .await;
        registry.panel_opened();
        let outcome = registry.search("b", Locale::En, 1, SearchScope::Apps).await;
        assert!(outcome.late.is_none());
        assert_eq!(outcome.results[0].id, "echo:b");
        let token = CancelToken {
            newest: Arc::clone(&registry.newest_sequence),
            mine: 1,
        };
        assert!(!token.is_cancelled());
        while registry.is_refreshing() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_late_provider_that_runs_out_of_time_still_completes_the_query() {
        let slow = Arc::new(Slow::new(
            Duration::from_millis(400),
            Duration::from_millis(20),
            Some(Duration::from_millis(100)),
        ));
        let registry = registry(vec![fixed("fast", vec![("a", 1)]), slow]);
        let first = registry.search_next("x", Locale::En).await;
        assert!(
            first.late.expect("late").arrived().await,
            "announced anyway"
        );
        let again = registry.search_next("x", Locale::En).await;
        assert!(
            again.late.is_none(),
            "complete: the slow provider answered nothing"
        );
        assert_eq!(again.results.len(), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn opening_the_panel_forgets_late_answers() {
        let slow = Arc::new(Slow::new(
            Duration::from_millis(60),
            Duration::from_millis(10),
            Some(Duration::from_secs(1)),
        ));
        let finished = Arc::clone(&slow.finished);
        let registry = registry(vec![slow]);
        let first = registry.search_next("x", Locale::En).await;
        assert!(first.late.unwrap().arrived().await);
        registry.panel_opened();
        let again = registry.search_next("x", Locale::En).await;
        assert!(
            again.late.is_some(),
            "searched again, not served from memory"
        );
        assert!(again.late.unwrap().arrived().await);
        assert_eq!(finished.load(Ordering::SeqCst), 2);
        while registry.is_refreshing() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn refreshes_in_the_background_once_at_a_time() {
        struct Counting(Arc<AtomicUsize>);
        impl Provider for Counting {
            fn id(&self) -> &'static str {
                "counting"
            }
            fn search(&self, _query: &Query) -> Vec<Candidate> {
                Vec::new()
            }
            fn resolve(&self, _key: &str) -> Option<Action> {
                None
            }
            fn refresh(&self) {
                std::thread::sleep(Duration::from_millis(50));
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let count = Arc::new(AtomicUsize::new(0));
        let registry = registry(vec![Arc::new(Counting(Arc::clone(&count)))]);
        registry.refresh_in_background(true);
        // Already running: ignored.
        registry.refresh_in_background(true);
        while registry.is_refreshing() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(count.load(Ordering::SeqCst), 1);
        // Fresh enough: not rebuilt when the panel opens again.
        registry.refresh_in_background(false);
        assert!(!registry.is_refreshing());
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    /// The registry as the app builds it, against this Mac's apps and
    /// Spotlight. Run with `cargo test -- --ignored real_registry`.
    #[cfg(target_os = "macos")]
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "reads this Mac's apps and Spotlight index"]
    async fn real_registry_finds_apps_and_files() {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let index = Arc::new(apps::AppIndex::default());
        let app_provider = Arc::new(apps::Apps::for_platform(Arc::clone(&index), home.clone()));
        app_provider.refresh();
        let files = files::Files::for_platform(home, Vec::new()).expect("Spotlight");
        let registry = registry(vec![
            Arc::new(builtin::BuiltinCommands),
            app_provider,
            Arc::new(files),
        ]);
        for (query, expected) in [
            ("safari", "app:/Applications/Safari.app"),
            ("계산기", "app:/System/Applications/Calculator.app"),
            ("calculator", "app:/System/Applications/Calculator.app"),
            ("ㄱㅅㄱ", "app:/System/Applications/Calculator.app"),
            ("rPtksrl", "app:/System/Applications/Calculator.app"),
            ("ㄴㅁㄹㅁ갸", "app:/Applications/Safari.app"),
        ] {
            let started = Instant::now();
            let outcome = registry.search_next(query, Locale::Ko).await;
            let ids: Vec<&str> = outcome.results.iter().map(|r| r.id.as_str()).collect();
            eprintln!(
                "{query}: {:?} in {:?} -> {:?}",
                ids.first(),
                started.elapsed(),
                &ids[..ids.len().min(4)]
            );
            assert_eq!(ids.first().copied(), Some(expected), "{query}");
            assert!(registry.resolve(expected).is_ok());
        }
        let outcome = registry
            .search_next_in("package.json", Locale::En, SearchScope::Files)
            .await;
        let mut files: Vec<String> = outcome
            .results
            .iter()
            .filter(|result| result.kind == ResultKind::File)
            .map(|result| result.id.clone())
            .collect();
        if let Some(late) = outcome.late {
            eprintln!("waiting for late Spotlight results");
            if late.arrived().await {
                files = registry
                    .search_next_in("package.json", Locale::En, SearchScope::Files)
                    .await
                    .results
                    .into_iter()
                    .filter(|result| result.kind == ResultKind::File)
                    .map(|result| result.id)
                    .collect();
            }
        }
        eprintln!("files: {:?}", &files[..files.len().min(5)]);
        assert!(!files.is_empty(), "Spotlight returned files");
    }

    /// `Fixed`, asked only by searches of `scope`.
    struct Scoped {
        inner: Fixed,
        scope: SearchScope,
    }

    impl Provider for Scoped {
        fn id(&self) -> &'static str {
            self.inner.id()
        }

        fn search(&self, query: &Query) -> Vec<Candidate> {
            self.inner.search(query)
        }

        fn resolve(&self, key: &str) -> Option<Action> {
            self.inner.resolve(key)
        }

        fn scope(&self) -> SearchScope {
            self.scope
        }
    }

    fn scoped(
        id: &'static str,
        candidates: Vec<(&'static str, Score)>,
        scope: SearchScope,
    ) -> Arc<dyn Provider> {
        Arc::new(Scoped {
            inner: Fixed { id, candidates },
            scope,
        })
    }

    #[tokio::test]
    async fn each_scope_asks_only_its_own_providers() {
        let registry = registry(vec![
            fixed("builtin", vec![("quit", 30)]),
            scoped("file", vec![("file", 90)], SearchScope::Files),
            fixed("app", vec![("safari", 20)]),
        ]);
        // The default mode: everything but files.
        let apps = registry
            .search_next_in("x", Locale::En, SearchScope::Apps)
            .await;
        let ids: Vec<&str> = apps.results.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["builtin:quit", "app:safari"]);
        assert!(apps.late.is_none());
        // A file id was never issued by a default search.
        assert_eq!(registry.resolve("file:file"), Err(ResolveError::Unknown));
        // File mode: files only.
        let files = registry
            .search_next_in("x", Locale::En, SearchScope::Files)
            .await;
        let ids: Vec<&str> = files.results.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["file:file"]);
        assert_eq!(
            registry.resolve("file:file"),
            Ok(Action::Open(PathBuf::from("/tmp/file.txt")))
        );
    }

    #[tokio::test]
    async fn late_answers_reach_the_scope_of_their_provider_only() {
        let slow = Arc::new(Slow::new(
            Duration::from_millis(80),
            Duration::from_millis(10),
            Some(Duration::from_secs(2)),
        ));
        let registry = registry(vec![
            fixed("builtin", vec![("quit", 30)]),
            Arc::new(SlowFiles(Arc::clone(&slow))),
        ]);
        // The default mode never waits for the slow file provider.
        let apps = registry
            .search_next_in("x", Locale::En, SearchScope::Apps)
            .await;
        assert!(apps.late.is_none());
        assert_eq!(slow.finished.load(Ordering::SeqCst), 0);
        // File mode answers incomplete, then complete with the late rows.
        let first = registry
            .search_next_in("x", Locale::En, SearchScope::Files)
            .await;
        assert!(first.results.is_empty());
        assert!(first.late.expect("late files").arrived().await);
        let again = registry
            .search_next_in("x", Locale::En, SearchScope::Files)
            .await;
        let ids: Vec<&str> = again.results.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["slow:late"]);
        assert!(again.late.is_none());
        // The same text in the default mode still has no file rows.
        let apps = registry
            .search_next_in("x", Locale::En, SearchScope::Apps)
            .await;
        let ids: Vec<&str> = apps.results.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["builtin:quit"]);
    }

    /// `Slow`, in the file scope.
    struct SlowFiles(Arc<Slow>);

    impl Provider for SlowFiles {
        fn id(&self) -> &'static str {
            self.0.id()
        }

        fn search(&self, query: &Query) -> Vec<Candidate> {
            self.0.search(query)
        }

        fn resolve(&self, key: &str) -> Option<Action> {
            self.0.resolve(key)
        }

        fn time_budget(&self) -> Duration {
            self.0.time_budget()
        }

        fn late_budget(&self) -> Option<Duration> {
            self.0.late_budget()
        }

        fn scope(&self) -> SearchScope {
            SearchScope::Files
        }
    }

    #[test]
    fn a_key_may_contain_the_separator() {
        assert_eq!(
            split_result_id("file:C:/Users/me"),
            Ok(("file", "C:/Users/me"))
        );
    }

    #[test]
    fn validates_the_query_length_in_characters() {
        let at_limit = SearchRequest {
            query: "가".repeat(MAX_QUERY_CHARS),
            locale: Locale::Ko,
            sequence: 1,
            scope: SearchScope::Apps,
        };
        assert!(at_limit.validate().is_ok());
        let over = SearchRequest {
            query: "a".repeat(MAX_QUERY_CHARS + 1),
            locale: Locale::En,
            sequence: 1,
            scope: SearchScope::Files,
        };
        assert!(over.validate().is_err());
    }

    #[test]
    fn search_requests_reject_unknown_fields_and_locales() {
        let ok =
            serde_json::json!({ "query": "set", "locale": "ko", "sequence": 7, "scope": "apps" });
        assert_eq!(
            serde_json::from_value::<SearchRequest>(ok).unwrap().scope,
            SearchScope::Apps
        );
        let files =
            serde_json::json!({ "query": "set", "locale": "ko", "sequence": 7, "scope": "files" });
        assert_eq!(
            serde_json::from_value::<SearchRequest>(files)
                .unwrap()
                .scope,
            SearchScope::Files
        );
        let extra = serde_json::json!({
            "query": "set", "locale": "en", "sequence": 1, "scope": "apps", "limit": 5
        });
        assert!(serde_json::from_value::<SearchRequest>(extra).is_err());
        let locale =
            serde_json::json!({ "query": "set", "locale": "fr", "sequence": 1, "scope": "apps" });
        assert!(serde_json::from_value::<SearchRequest>(locale).is_err());
        let no_scope = serde_json::json!({ "query": "set", "locale": "en", "sequence": 1 });
        assert!(serde_json::from_value::<SearchRequest>(no_scope).is_err());
        for scope in ["all", "Files", "", "web"] {
            let bad = serde_json::json!({
                "query": "set", "locale": "en", "sequence": 1, "scope": scope
            });
            assert!(
                serde_json::from_value::<SearchRequest>(bad).is_err(),
                "{scope}"
            );
        }
    }

    #[test]
    fn query_is_normalized() {
        let query = Query::new("  SeT ", Locale::En);
        assert_eq!(query.text, "set");
        assert_eq!(query.raw, "SeT");
    }

    #[test]
    fn results_serialize_with_icon_and_reveal_flags() {
        let (_, result) = into_result(
            "app",
            Candidate {
                key: "/Applications/Safari.app".into(),
                title: "Safari".into(),
                subtitle: None,
                kind: ResultKind::App,
                icon: Some(icons::url("0123456789abcdef")),
                revealable: true,
                argument: None,
                score: 1,
            },
        )
        .unwrap();
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["kind"], "app");
        assert_eq!(json["revealable"], true);
        assert_eq!(json["argument"], serde_json::Value::Null);
        assert!(json["icon"]
            .as_str()
            .unwrap()
            .ends_with("/0123456789abcdef"));
    }
}
