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
//! (`usage`), and remembers which ids it handed out (`issued`): `run_result`
//! accepts nothing else. A trailing provider (web search) is not ranked:
//! its rows follow all the others, in its own order.
//!
//! Adding a source of results means implementing
//! `Provider`, adding its actions to `Action`, and registering it where the
//! registry is built (`lib.rs`).

pub mod action;
pub mod apps;
pub mod builtin;
pub mod files;
pub mod hangul;
pub mod icons;
pub mod issued;
pub mod matcher;
pub mod quicklinks;
mod scan;
pub mod scripts;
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

/// `search` argument; see `CONTRACT.md`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchRequest {
    pub query: String,
    pub locale: Locale,
    /// Grows with every search the panel sends; see `CancelToken`.
    pub sequence: u64,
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
    Script,
    Quicklink,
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
    /// first: match score plus usage boost. Equal scores keep provider
    /// order, then each provider's own order. Starting a search cancels the
    /// previous one.
    ///
    /// A provider that misses its budget but has a `late_budget` keeps
    /// running; `SearchOutcome::late` resolves once its answer is stored, and
    /// the next search for the same text includes it at once.
    pub async fn search(&self, raw: &str, locale: Locale, sequence: u64) -> SearchOutcome {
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

    /// Adds the usage boost, keeps the best, and puts the trailing rows
    /// after them: `MAX_RESULTS` in all, the trailing rows always included
    /// (they are few).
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
        let mut boosted: Vec<(Score, SearchResult)> = scored
            .into_iter()
            .map(|(score, result)| (score + self.usage.boost(&result.id, now), result))
            .collect();
        boosted.sort_by(|(left, _), (right, _)| right.cmp(left));
        boosted
            .into_iter()
            .take(room)
            .map(|(_, result)| result)
            .chain(trailing)
            .collect()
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

    /// A search with the next sequence, as the panel would send it.
    #[cfg(test)]
    async fn search_next(&self, raw: &str, locale: Locale) -> SearchOutcome {
        let sequence = self.newest_sequence.load(Ordering::Acquire) + 1;
        self.search(raw, locale, sequence).await
    }

    #[cfg(test)]
    fn is_refreshing(&self) -> bool {
        self.refresh.running.load(Ordering::Acquire)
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
            tokio::spawn(async move { registry.search("abc", Locale::En, 2).await.results })
        };
        tokio::time::sleep(Duration::from_millis(30)).await;
        let older = registry.search("ab", Locale::En, 1).await.results;
        let newer = newer.await.unwrap();
        assert_eq!(newer.len(), 1, "2 is not cancelled by 1 arriving later");
        assert!(older.is_empty(), "1 is cancelled: 2 was already seen");
        assert_eq!(cancelled.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_reopened_panel_starts_counting_again() {
        let registry = registry(vec![Arc::new(Echo)]);
        registry.search("a", Locale::En, 50).await;
        registry.panel_opened();
        let outcome = registry.search("b", Locale::En, 1).await;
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
        let outcome = registry.search_next("package.json", Locale::En).await;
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
                    .search_next("package.json", Locale::En)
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
        };
        assert!(at_limit.validate().is_ok());
        let over = SearchRequest {
            query: "a".repeat(MAX_QUERY_CHARS + 1),
            locale: Locale::En,
            sequence: 1,
        };
        assert!(over.validate().is_err());
    }

    #[test]
    fn search_requests_reject_unknown_fields_and_locales() {
        let ok = serde_json::json!({ "query": "set", "locale": "ko", "sequence": 7 });
        assert!(serde_json::from_value::<SearchRequest>(ok).is_ok());
        let extra =
            serde_json::json!({ "query": "set", "locale": "en", "sequence": 1, "limit": 5 });
        assert!(serde_json::from_value::<SearchRequest>(extra).is_err());
        let locale = serde_json::json!({ "query": "set", "locale": "fr", "sequence": 1 });
        assert!(serde_json::from_value::<SearchRequest>(locale).is_err());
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
