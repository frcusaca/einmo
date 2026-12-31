//! `einmo-review-server` — the axum HTTP app for `EinmoReview` (EIMP-2 §3,
//! §3a, `docs/eimp/`). One process, one suite, one session (created once at
//! startup against itself — `POST /einmo/sessions`), session-scoped routes
//! shaped for `EIMP-1`'s eventual multi-session support (§2) even though
//! only one session exists in this EIMP.
//!
//! Typed extractors throughout: `Path<EinmoId>`/`Path<SessionId>` reject a
//! malformed segment before handler code runs (a `400`, via
//! `serde::Deserialize`); `Json<Decision>` rejects an invalid `"kind"` tag
//! the same way. A single [`ApiError`] maps every failure to its HTTP
//! status in one place (EIMP-2 §3a).

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::{Arc, RwLock};

use axum::Router;
use axum::extract::{Json, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use serde::{Deserialize, Serialize};
use tokio_stream::Stream;
use tokio_stream::StreamExt as _;
use tokio_stream::wrappers::BroadcastStream;

use crate::review::{Decision, EinmoReview};
use crate::stage::{EinmoId, Stage};

/// A session identifier — opaque from the client's perspective, minted by
/// [`AppState::create_session`]. `Display`s as a short hex string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct SessionId(u64);

impl std::fmt::Display for SessionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

impl<'de> Deserialize<'de> for SessionId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        u64::from_str_radix(&s, 16)
            .map(SessionId)
            .map_err(|_| serde::de::Error::custom(format!("invalid session id {s:?}")))
    }
}

/// Every failure this server's handlers can produce, mapped to one HTTP
/// status each (EIMP-2 §3a) — the single place that mapping happens.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    /// The path names a session id no [`AppState`] session matches.
    #[error("no such session: {0}")]
    UnknownSession(SessionId),
    /// The path names a case id `EinmoReview::items` doesn't know about.
    #[error("no such case: {0}")]
    UnknownCase(String),
    /// A request body or path segment failed to parse/validate.
    #[error("bad request: {0}")]
    BadRequest(String),
    /// An underlying einmo operation failed (verification, I/O, config).
    #[error(transparent)]
    Einmo(#[from] crate::error::EinmoError),
    /// A what-if run was asked of a server not started with a command to
    /// run (`EIMP-22` §S.13, prototype).
    #[error(
        "this server runs no what-if: it was not started with `--what-if-command`. A command \
         is never taken from a request"
    )]
    WhatIfOff,
    /// A what-if run was asked for while another is running.
    #[error("a what-if run is already under way on this server; one runs at a time")]
    WhatIfBusy,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self {
            ApiError::UnknownSession(_) | ApiError::UnknownCase(_) => StatusCode::NOT_FOUND,
            ApiError::BadRequest(_) => StatusCode::BAD_REQUEST,
            ApiError::WhatIfOff => StatusCode::FORBIDDEN,
            ApiError::WhatIfBusy => StatusCode::CONFLICT,
            ApiError::Einmo(crate::error::EinmoError::InvalidId(_)) => StatusCode::BAD_REQUEST,
            ApiError::Einmo(crate::error::EinmoError::NoKey(_)) => StatusCode::BAD_REQUEST,
            ApiError::Einmo(crate::error::EinmoError::Config(_)) => StatusCode::BAD_REQUEST,
            // Text the client sent (a flag's reason) cannot be written.
            ApiError::Einmo(crate::error::EinmoError::SeparatorCollision { .. }) => {
                StatusCode::BAD_REQUEST
            }
            ApiError::Einmo(crate::error::EinmoError::Verification(_)) => {
                StatusCode::UNPROCESSABLE_ENTITY
            }
            ApiError::Einmo(crate::error::EinmoError::Io { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound =>
            {
                StatusCode::NOT_FOUND
            }
            ApiError::Einmo(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let body = serde_json::json!({ "error": self.to_string() });
        (status, Json(body)).into_response()
    }
}

/// One SSE event this server can push (`EIMP-1` §S.7's `GET
/// /api/review/events` row: "decision-made / item-changed / executed").
/// Broadcast to every subscriber of a session's event stream after the
/// mutating handler that caused it has already returned successfully
/// (never before — a failed decide/execute must not announce an event that
/// didn't actually happen).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
enum ReviewEvent {
    /// `PUT`/`DELETE … /decision` recorded, replaced, or cleared a
    /// decision.
    DecisionMade {
        /// The case affected.
        id: String,
    },
    /// A case's stage layout changed outside the decide/execute flow —
    /// today: `flag`, `retract`, and `claim` (each mutates or advertises
    /// state a listing view would want to refresh for).
    ItemChanged {
        /// The case affected.
        id: String,
    },
    /// `POST … /execute` completed one batch.
    Executed {
        /// Cases whose action was applied.
        executed: Vec<String>,
        /// Cases whose action was skipped (drifted since planning).
        skipped: Vec<String>,
    },
}

impl ReviewEvent {
    /// The SSE `event:` field — a stable name a browser's
    /// `EventSource.addEventListener` can key on, distinct from the JSON
    /// tag only in that it never changes shape even if the payload does.
    fn name(&self) -> &'static str {
        match self {
            ReviewEvent::DecisionMade { .. } => "decision-made",
            ReviewEvent::ItemChanged { .. } => "item-changed",
            ReviewEvent::Executed { .. } => "executed",
        }
    }
}

/// Capacity of each session's SSE broadcast channel: generous enough that a
/// burst of decisions between one subscriber's polls is never lost, small
/// enough that a subscriber that never reads just lags (drops the oldest)
/// rather than growing the channel unboundedly.
const EVENT_CHANNEL_CAPACITY: usize = 256;

/// One registered session: the review itself, plus the broadcast sender
/// every `GET … /events` subscriber of this session listens on. Grouped
/// together (rather than two parallel maps keyed by the same [`SessionId`])
/// so a session and its event channel can never desync — created together
/// in [`AppState::create_session`], looked up together in
/// [`AppState::get`]/[`AppState::events_sender`].
struct SessionEntry {
    review: Arc<EinmoReview>,
    events: tokio::sync::broadcast::Sender<ReviewEvent>,
}

/// Shared server state: every open session, keyed by [`SessionId`].
#[derive(Default)]
pub struct AppState {
    sessions: RwLock<HashMap<SessionId, SessionEntry>>,
    next_id: std::sync::atomic::AtomicU64,
    /// The command a what-if run executes, if whoever started the server
    /// gave one (`EIMP-22` §S.13, prototype). Never set from a request.
    what_if_command: Option<String>,
    /// Held while a what-if run is under way: one at a time.
    what_if_running: Arc<tokio::sync::Mutex<()>>,
}

/// The longest a what-if run from the page may take. A suite's own
/// per-case limit applies where it is shorter, never where it is longer:
/// a client chooses the suite.
const WHAT_IF_LIMIT: std::time::Duration = std::time::Duration::from_secs(60);

impl AppState {
    /// A server that may run a what-if from the page, with `command` as
    /// the evaluator — the same string `einmo generate --command` takes.
    /// It is the only command the server will ever run.
    #[must_use]
    pub fn with_what_if_command(command: impl Into<String>) -> Self {
        crate::what_if::sweep_stale();
        AppState {
            what_if_command: Some(command.into()),
            ..AppState::default()
        }
    }

    /// Open a new session over `suite` and register it. Returns the id the
    /// client will address it by.
    pub fn create_session(&self, suite: impl Into<std::path::PathBuf>) -> SessionId {
        let id = SessionId(
            self.next_id
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        );
        self.register(id, EinmoReview::open(suite));
        id
    }

    /// As [`create_session`](Self::create_session), but continuing the
    /// journal named `journal`: the decisions it holds that were never
    /// carried out are pending again. This is how a served review is
    /// picked up after the server died.
    ///
    /// # Errors
    ///
    /// Returns an error if the journal names a case that is not one.
    pub fn create_session_resuming(
        &self,
        suite: impl Into<std::path::PathBuf>,
        journal: &str,
    ) -> crate::error::Result<SessionId> {
        let review = EinmoReview::resume(suite, journal, crate::review::ReviewOpts::default())?;
        let id = SessionId(
            self.next_id
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        );
        self.register(id, review);
        Ok(id)
    }

    fn register(&self, id: SessionId, review: EinmoReview) {
        let (events, _rx) = tokio::sync::broadcast::channel(EVENT_CHANNEL_CAPACITY);
        self.sessions
            .write()
            .expect("sessions lock poisoned")
            .insert(
                id,
                SessionEntry {
                    review: Arc::new(review),
                    events,
                },
            );
    }

    /// The name of the journal `id`'s decisions are written to — what
    /// [`create_session_resuming`](Self::create_session_resuming) takes.
    #[must_use]
    pub fn journal_of(&self, id: SessionId) -> Option<String> {
        self.sessions
            .read()
            .expect("sessions lock poisoned")
            .get(&id)
            .map(|entry| entry.review.session_id().to_string())
    }

    /// End every open event stream. A server that is shutting down waits
    /// for its connections to finish, and an event stream never does: with
    /// one browser tab open, the server never exited.
    pub fn close_event_streams(&self) {
        for entry in self
            .sessions
            .write()
            .expect("sessions lock poisoned")
            .values_mut()
        {
            // Dropping the sender ends every stream subscribed to it.
            entry.events = tokio::sync::broadcast::channel(EVENT_CHANNEL_CAPACITY).0;
        }
    }

    fn get(&self, id: SessionId) -> Result<Arc<EinmoReview>, ApiError> {
        self.sessions
            .read()
            .expect("sessions lock poisoned")
            .get(&id)
            .map(|entry| entry.review.clone())
            .ok_or(ApiError::UnknownSession(id))
    }

    /// Subscribe to `id`'s event stream (`EIMP-1` §S.7's `GET … /events`).
    fn subscribe(
        &self,
        id: SessionId,
    ) -> Result<tokio::sync::broadcast::Receiver<ReviewEvent>, ApiError> {
        self.sessions
            .read()
            .expect("sessions lock poisoned")
            .get(&id)
            .map(|entry| entry.events.subscribe())
            .ok_or(ApiError::UnknownSession(id))
    }

    /// Broadcast `event` to `id`'s subscribers, if any. A send error just
    /// means nobody is currently listening — not a failure of whatever
    /// mutation produced the event, which has already succeeded by the time
    /// this is called.
    fn publish(&self, id: SessionId, event: ReviewEvent) {
        if let Some(entry) = self
            .sessions
            .read()
            .expect("sessions lock poisoned")
            .get(&id)
        {
            let _ = entry.events.send(event);
        }
    }
}

/// `POST /einmo/sessions` request body.
#[derive(Debug, Deserialize)]
pub struct CreateSessionRequest {
    /// The suite's work directory.
    pub suite: std::path::PathBuf,
}

/// `POST /einmo/sessions` response body.
#[derive(Debug, Serialize, Deserialize)]
pub struct CreateSessionResponse {
    /// The new session's id.
    pub session: String,
}

async fn create_session(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateSessionRequest>,
) -> Result<Json<CreateSessionResponse>, ApiError> {
    // A session over a path that is not a suite would show the reviewer an
    // empty worklist, which reads as "nothing to review".
    crate::config::TestConfig::new(&req.suite, crate::einmo_suite::ValidationLevel::Output)
        .ensure_is_suite()?;
    let id = state.create_session(req.suite);
    Ok(Json(CreateSessionResponse {
        session: id.to_string(),
    }))
}

/// One worklist row, as returned by `GET /einmo/<session>/cases`.
#[derive(Debug, Serialize, Deserialize)]
pub struct CaseSummary {
    /// The case identifier.
    pub id: String,
    /// `differing` per [`crate::review::ReviewItem`].
    pub differing: bool,
    /// `(stage name, status if present)` pairs.
    pub stages: Vec<(String, Option<String>)>,
    /// The reviewer's current decision, if any, rendered as a short tag.
    pub decision: Option<String>,
    /// Flags standing on this case, with what each says. The notes are
    /// unsigned text: a message to act on, not evidence of its author.
    #[serde(default)]
    pub flags: Vec<FlagResponse>,
    /// [`EinmoReview::content_mark`]: changes when the bytes of any of the
    /// case's artifacts change. A client that has drawn the case redraws
    /// it when this moves.
    #[serde(default)]
    pub content: String,
}

/// One standing flag on a case ([`crate::RaisedFlag`] on the wire).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlagResponse {
    /// The stage the artifact was flagged from.
    pub stage: String,
    /// What was written, newest first (reason, then when).
    pub notes: Vec<String>,
}

impl From<crate::review::ReviewItem> for CaseSummary {
    fn from(item: crate::review::ReviewItem) -> Self {
        CaseSummary {
            id: item.id.as_str().to_string(),
            differing: item.differing,
            stages: item
                .stages
                .into_iter()
                .map(|(s, st)| (s.dir_name().to_string(), st))
                .collect(),
            decision: item.decision.as_ref().map(decision_tag),
            // Set by the handlers, which have the session to ask.
            content: String::new(),
            flags: item
                .flags
                .into_iter()
                .map(|flag| FlagResponse {
                    stage: flag.stage.dir_name().to_string(),
                    notes: flag.notes,
                })
                .collect(),
        }
    }
}

fn decision_tag(d: &Decision) -> String {
    match d {
        Decision::Promote { to } => format!("promote to {to}"),
        Decision::Retract { from } => format!("retract from {from}"),
        Decision::Flag { stage, reason } => format!("flag {stage}: {reason}"),
        Decision::Skip => "skip".to_string(),
    }
}

/// `GET /einmo/<session>/cases` query.
#[derive(Debug, Default, Deserialize)]
pub struct ListQuery {
    /// `true`: only the cases that differ.
    #[serde(default)]
    pub differing: bool,
}

async fn list_cases(
    State(state): State<Arc<AppState>>,
    Path(session): Path<SessionId>,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<CaseSummary>>, ApiError> {
    let review = state.get(session)?;
    let items = review.items().map_err(ApiError::from)?;
    Ok(Json(
        items
            .into_iter()
            .filter(|item| !query.differing || item.differing)
            .map(|item| marked(&review, item))
            .collect(),
    ))
}

/// The worklist row for `item`, with its content mark.
fn marked(review: &EinmoReview, item: crate::review::ReviewItem) -> CaseSummary {
    let content = review.content_mark(&item.id);
    CaseSummary {
        content,
        ..CaseSummary::from(item)
    }
}

async fn case_detail(
    State(state): State<Arc<AppState>>,
    Path((session, id)): Path<(SessionId, EinmoId)>,
) -> Result<Json<CaseSummary>, ApiError> {
    let review = state.get(session)?;
    let items = review.items().map_err(ApiError::from)?;
    items
        .into_iter()
        .find(|i| i.id == id)
        .map(|item| marked(&review, item))
        .map(Json)
        .ok_or_else(|| ApiError::UnknownCase(id.as_str().to_string()))
}

/// `GET /einmo/<session>/cases/<id>/body/<stage>` response body.
#[derive(Debug, Serialize, Deserialize)]
pub struct BodyResponse {
    /// `(section name, section body)` pairs, STAMPS excluded.
    pub sections: Vec<(String, String)>,
    /// (`EIMP-22` §S.5, prototype.) Sections that are plainly tables,
    /// rendered as tables ([`crate::render`]). An addition to `sections`,
    /// never instead of it: the text is what is signed.
    #[serde(default)]
    pub rendered: Vec<RenderedSection>,
    /// Where the artifact came from and who has signed it so far
    /// ([`crate::review::Provenance`]).
    #[serde(default)]
    pub provenance: ProvenanceResponse,
}

/// (`EIMP-22` §S.5, prototype.) One section rendered as a table: cells as
/// data, for the client to draw with its own elements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderedSection {
    /// The section it renders.
    pub section: String,
    /// `tsv` or `csv`.
    pub renderer: String,
    /// Column names, where the section has them.
    pub header: Option<Vec<String>>,
    /// The rows of cells.
    pub rows: Vec<Vec<String>>,
    /// [`crate::render::Rendering::digest`]: names what was shown.
    pub digest: String,
}

fn rendered_sections(sections: &[(String, String)]) -> Vec<RenderedSection> {
    sections
        .iter()
        .filter_map(|(name, text)| {
            let rendering = crate::render::render(text)?;
            Some(RenderedSection {
                section: name.clone(),
                renderer: rendering.renderer.to_string(),
                digest: rendering.digest(),
                header: rendering.header,
                rows: rendering.rows,
            })
        })
        .collect()
}

/// [`crate::review::Provenance`] on the wire.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvenanceResponse {
    /// `normal`, `input-error` or `output-error`.
    pub status: String,
    /// The evaluator's account of an error status; empty otherwise.
    pub status_detail: String,
    /// The checkout that produced the result.
    pub producer: String,
    /// The hash of that checkout's uncommitted changes.
    pub producer_diff: String,
    /// One entry per stamp, in chain order.
    pub stamps: Vec<StampResponse>,
}

/// One stamp of the chain ([`crate::review::StampSummary`] on the wire).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StampResponse {
    /// The stamp's role, e.g. `stage:checked`.
    pub key: String,
    /// The signer's public key, hex.
    pub pubkey: String,
    /// Whether that is the computer key, which anyone can sign with.
    pub computer_key: bool,
    /// When the stamp says it was made.
    pub timestamp: String,
    /// What the stamp says made it.
    pub produced_by: String,
    /// The signature suite the stamp was made under (`EIMP-91` prototype).
    pub suite: String,
    /// Whether that suite is post-quantum.
    pub post_quantum: bool,
}

impl From<crate::review::Provenance> for ProvenanceResponse {
    fn from(p: crate::review::Provenance) -> Self {
        ProvenanceResponse {
            status: p.status,
            status_detail: p.status_detail,
            producer: p.producer,
            producer_diff: p.producer_diff,
            stamps: p
                .stamps
                .into_iter()
                .map(|s| StampResponse {
                    key: s.key,
                    pubkey: s.pubkey,
                    computer_key: s.computer_key,
                    timestamp: s.timestamp,
                    produced_by: s.produced_by,
                    suite: s.suite,
                    post_quantum: s.post_quantum,
                })
                .collect(),
        }
    }
}

async fn case_body(
    State(state): State<Arc<AppState>>,
    Path((session, id, stage)): Path<(SessionId, EinmoId, Stage)>,
) -> Result<Json<BodyResponse>, ApiError> {
    let review = state.get(session)?;
    let body = review.body(&id, stage).map_err(ApiError::from)?;
    Ok(Json(BodyResponse {
        rendered: rendered_sections(&body.sections),
        sections: body.sections,
        provenance: body.provenance.into(),
    }))
}

/// One line of a [`SectionDiffResponse`], tagged by `"tag"` — the wire form
/// of [`crate::review::DiffLine`].
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "tag", rename_all = "lowercase")]
pub enum DiffLineResponse {
    /// Present, unchanged, on both sides.
    Equal {
        /// The line text.
        text: String,
    },
    /// Present on the `left` side, absent or different on `right`.
    Removed {
        /// The line text.
        text: String,
    },
    /// Present on the `right` side, absent or different on `left`.
    Added {
        /// The line text.
        text: String,
    },
}

impl From<crate::review::DiffLine> for DiffLineResponse {
    fn from(line: crate::review::DiffLine) -> Self {
        match line {
            crate::review::DiffLine::Equal(text) => DiffLineResponse::Equal { text },
            crate::review::DiffLine::Removed(text) => DiffLineResponse::Removed { text },
            crate::review::DiffLine::Added(text) => DiffLineResponse::Added { text },
        }
    }
}

/// One section's diff, as returned by `GET … /diff/<left>/<right>`.
#[derive(Debug, Serialize, Deserialize)]
pub struct SectionDiffResponse {
    /// The section name.
    pub name: String,
    /// The section's line-level diff, `left` vs `right`.
    pub lines: Vec<DiffLineResponse>,
}

impl From<crate::review::SectionDiff> for SectionDiffResponse {
    fn from(section: crate::review::SectionDiff) -> Self {
        SectionDiffResponse {
            name: section.name,
            lines: section.lines.into_iter().map(Into::into).collect(),
        }
    }
}

/// `GET /einmo/<session>/cases/<id>/diff/<left>/<right>` response body
/// (`EIMP-1` §S.7).
#[derive(Debug, Serialize, Deserialize)]
pub struct DiffResponse {
    /// One entry per section present on either side (STAMPS excluded).
    pub sections: Vec<SectionDiffResponse>,
}

async fn case_diff(
    State(state): State<Arc<AppState>>,
    Path((session, id, left, right)): Path<(SessionId, EinmoId, Stage, Stage)>,
) -> Result<Json<DiffResponse>, ApiError> {
    let review = state.get(session)?;
    let hunks = review.diff(&id, left, right).map_err(ApiError::from)?;
    Ok(Json(DiffResponse {
        sections: hunks.sections.into_iter().map(Into::into).collect(),
    }))
}

/// A promote/retract destination or source restricted to the two stages a
/// human decision can name (`checked`/`verified`) — deliberately narrower
/// than [`Stage`] (which also has `output`/`flagged`, neither a legal
/// promote/retract target), so an invalid value is a `400` at the `Json`
/// extractor, before any handler code runs (EIMP-2 §3a).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DecidableStage {
    /// The `checked` stage.
    Checked,
    /// The `verified` stage.
    Verified,
}

impl From<DecidableStage> for Stage {
    fn from(s: DecidableStage) -> Self {
        match s {
            DecidableStage::Checked => Stage::Checked,
            DecidableStage::Verified => Stage::Verified,
        }
    }
}

/// `PUT /einmo/<session>/cases/<id>/decision` request body — one of
/// [`Decision`]'s four variants, tagged by `"kind"` (EIMP-2 §3).
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum DecisionRequest {
    /// Record a pending promotion to `to`.
    Promote {
        /// The destination stage.
        to: DecidableStage,
    },
    /// Record a pending retraction from `from`.
    Retract {
        /// The stage to retract from.
        from: DecidableStage,
    },
    /// Record a pending flag at `stage` with `reason`. Normally the
    /// convenience `POST … /flag/<stage>` endpoint is used instead — this
    /// variant exists so `PUT … /decision` can express all four [`Decision`]
    /// kinds, matching EIMP-2 §3's table.
    Flag {
        /// The stage to flag from.
        stage: DecidableStage,
        /// The advisory reason.
        reason: String,
    },
    /// Record "looked, deliberately chose not to rule".
    Skip,
}

/// A [`DecisionRequest`], and optionally which bytes it is about.
#[derive(Debug, Deserialize)]
pub struct SeenDecisionRequest {
    /// The decision.
    #[serde(flatten)]
    pub decision: DecisionRequest,
    /// The `content` mark of the case as the client drew it (from the case
    /// list). Given, the decision is refused if the case's artifacts are no
    /// longer those ([`EinmoReview::decide_seen`]); left out, the decision
    /// is about whatever is on disk when it arrives.
    #[serde(default)]
    pub seen: Option<String>,
}

impl From<DecisionRequest> for Decision {
    fn from(req: DecisionRequest) -> Self {
        match req {
            DecisionRequest::Promote { to } => Decision::Promote { to: to.into() },
            DecisionRequest::Retract { from } => Decision::Retract { from: from.into() },
            DecisionRequest::Flag { stage, reason } => Decision::Flag {
                stage: stage.into(),
                reason,
            },
            DecisionRequest::Skip => Decision::Skip,
        }
    }
}

/// Record (or replace — replace-not-stack) `id`'s pending decision.
///
/// **No `If-Match`/409 (`EIMP-1` §S.7's table row, deliberately unimplemented
/// — recorded here, not silently dropped).** That row reads a request
/// `version` against an item's current `version` and 409s on mismatch. The
/// plan's own Phase 0 drift survey found the precondition this needs does
/// not exist: `EinmoReview` keeps **no cached worklist** (`items()` rescans
/// disk on every call) and **no `version` field** anywhere in
/// `review.rs` — there is nothing to compare a request's `If-Match` against.
/// Retrofitting a version counter solely to satisfy this one endpoint would
/// mean inventing a staleness signal `EinmoReview` was deliberately *not*
/// designed to carry (its actual staleness story is content-fingerprint
/// drift-checking at `decide`/`refresh`/`execute` time, §S.2's "Notable
/// drift" sub-tasks and the `refresh()` checkbox above). Building a real
/// `version` field is a design decision belonging to whichever future work
/// actually needs optimistic concurrency at the HTTP layer — out of scope
/// for this checkbox, which only asked to implement or explain, not force a
/// field into existence as a side effect.
async fn put_decision(
    State(state): State<Arc<AppState>>,
    Path((session, id)): Path<(SessionId, EinmoId)>,
    Json(req): Json<SeenDecisionRequest>,
) -> Result<StatusCode, ApiError> {
    let review = state.get(session)?;
    let seen = req.seen;
    let decision: Decision = req.decision.into();
    if let Decision::Promote { to } = &decision
        && !review.can_promote_to(&id, *to)
    {
        return Err(ApiError::BadRequest(format!(
            "{id} has no adjacent source for promotion to {to}"
        )));
    }
    match seen {
        Some(seen) => {
            review
                .decide_seen(id.clone(), decision, &seen)
                .map_err(|e| ApiError::BadRequest(e.to_string()))?;
        }
        None => {
            review.decide(id.clone(), decision);
        }
    }
    state.publish(
        session,
        ReviewEvent::DecisionMade {
            id: id.as_str().to_string(),
        },
    );
    Ok(StatusCode::OK)
}

/// Clear `id`'s pending decision back to "untouched" (a no-op, still `200`,
/// if it was already undecided).
async fn delete_decision(
    State(state): State<Arc<AppState>>,
    Path((session, id)): Path<(SessionId, EinmoId)>,
) -> Result<StatusCode, ApiError> {
    let review = state.get(session)?;
    review.undecide(&id);
    state.publish(
        session,
        ReviewEvent::DecisionMade {
            id: id.as_str().to_string(),
        },
    );
    Ok(StatusCode::OK)
}

/// `POST /einmo/<session>/cases/<id>/claim` request body — the claim TTL,
/// in seconds. Omit (or `0`) for [`EinmoReview::DEFAULT_CLAIM_TTL`].
#[derive(Debug, Default, Deserialize)]
pub struct ClaimRequest {
    /// Seconds the claim should last; `0`/absent means the library default
    /// (5 minutes, `EIMP-1` §S.5).
    #[serde(default)]
    pub ttl_secs: u64,
}

/// Advertise "I'm on this one" for `id` (`EIMP-1` §S.5): a soft, advisory
/// claim — never enforced, cannot wedge `decide`/`execute` for this or any
/// other case. Surfaced back to every reviewer via `GET … /plan`'s `claims`
/// field.
async fn claim_case(
    State(state): State<Arc<AppState>>,
    Path((session, id)): Path<(SessionId, EinmoId)>,
    Json(req): Json<ClaimRequest>,
) -> Result<StatusCode, ApiError> {
    let review = state.get(session)?;
    if req.ttl_secs == 0 {
        review.claim(&id);
    } else {
        review.claim_for(&id, std::time::Duration::from_secs(req.ttl_secs));
    }
    state.publish(
        session,
        ReviewEvent::ItemChanged {
            id: id.as_str().to_string(),
        },
    );
    Ok(StatusCode::OK)
}

/// `GET /einmo/<session>/events` — SSE stream of this session's
/// decision-made/item-changed/executed events (`EIMP-1` §S.7). Each pushed
/// event's `event:` field is one of those three names ([`ReviewEvent::name`]);
/// `data:` is the event's JSON payload. A keep-alive comment line is sent
/// periodically so a proxy or client library doesn't mistake an idle
/// session for a dead connection.
async fn session_events(
    State(state): State<Arc<AppState>>,
    Path(session): Path<SessionId>,
) -> Result<Sse<impl Stream<Item = std::result::Result<Event, Infallible>>>, ApiError> {
    let rx = state.subscribe(session)?;
    let stream = BroadcastStream::new(rx).filter_map(|msg| {
        msg.ok().map(|event| {
            let data = serde_json::to_string(&event).unwrap_or_default();
            Ok(Event::default().event(event.name()).data(data))
        })
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// One planned action, as returned by `GET /einmo/<session>/plan`.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum PlannedActionResponse {
    /// A pending promotion.
    Promote {
        /// The case.
        id: String,
        /// The destination stage.
        to: String,
    },
    /// A pending retraction.
    Retract {
        /// The case.
        id: String,
        /// The stage retracted from.
        from: String,
    },
    /// A pending flag.
    Flag {
        /// The case.
        id: String,
        /// The stage flagged from.
        stage: String,
        /// The advisory reason.
        reason: String,
    },
}

impl From<crate::review::PlannedAction> for PlannedActionResponse {
    fn from(action: crate::review::PlannedAction) -> Self {
        match action {
            crate::review::PlannedAction::Promote { id, to } => PlannedActionResponse::Promote {
                id: id.as_str().to_string(),
                to: to.dir_name().to_string(),
            },
            crate::review::PlannedAction::Retract { id, from } => PlannedActionResponse::Retract {
                id: id.as_str().to_string(),
                from: from.dir_name().to_string(),
            },
            crate::review::PlannedAction::Flag { id, stage, reason } => {
                PlannedActionResponse::Flag {
                    id: id.as_str().to_string(),
                    stage: stage.dir_name().to_string(),
                    reason,
                }
            }
        }
    }
}

/// One active soft claim (`EIMP-1` §S.5), as returned by
/// `GET /einmo/<session>/plan` — same shape the CLI's `cmd_plan`
/// (`src/bin/einmo_review_server.rs`) already prints.
#[derive(Debug, Serialize, Deserialize)]
pub struct ClaimResponse {
    /// The claimed case.
    pub id: String,
    /// Seconds remaining before the claim auto-expires.
    pub remaining_secs: u64,
}

impl From<crate::review::ActiveClaim> for ClaimResponse {
    fn from(claim: crate::review::ActiveClaim) -> Self {
        ClaimResponse {
            id: claim.id.as_str().to_string(),
            remaining_secs: claim.remaining.as_secs(),
        }
    }
}

/// `GET /einmo/<session>/plan` response body — a preview of what
/// (`EIMP-22` §S.3, prototype.) The coverage of the pending promotions to
/// one stage, as numbers and as the text a reviewer is shown.
#[derive(Debug, Serialize, Deserialize)]
pub struct CoverageResponse {
    /// The destination stage.
    pub to: String,
    /// Cases about to be promoted there.
    pub total: usize,
    /// Of those, new or changed against what the destination holds (or
    /// with a source that cannot be read).
    pub changed: usize,
    /// Of those, the same as the destination holds where no key the suite
    /// names signed it there.
    #[serde(default)]
    pub unvouched: usize,
    /// Never served to this session.
    pub never_opened: usize,
    /// Never served, and new, changed, or matching a destination no named
    /// key signed, by id: what needs a look before signing.
    pub changed_never_opened: Vec<String>,
    /// [`crate::Coverage::summary`]: the view in words.
    pub summary: String,
}

impl From<crate::Coverage> for CoverageResponse {
    fn from(coverage: crate::Coverage) -> Self {
        CoverageResponse {
            to: coverage.to.dir_name().to_string(),
            total: coverage.cases.len(),
            changed: coverage.cases.iter().filter(|case| case.changed).count(),
            unvouched: coverage
                .cases
                .iter()
                .filter(|case| !case.changed && !case.vouched)
                .count(),
            never_opened: coverage.never_opened(),
            changed_never_opened: coverage
                .changed_never_opened()
                .into_iter()
                .map(|id| id.as_str().to_string())
                .collect(),
            summary: coverage.summary(),
        }
    }
}

/// `POST … /execute` would do right now; also the end-of-pass summary the
/// client renders (EIMP-2 §5).
#[derive(Debug, Serialize, Deserialize)]
pub struct PlanResponse {
    /// The actions a call to execute would apply, in order.
    pub actions: Vec<PlannedActionResponse>,
    /// Every currently-active soft claim (`EIMP-1` §S.5) — advisory
    /// display data only, never consulted by `execute` itself.
    pub claims: Vec<ClaimResponse>,
    /// Ids of pending promotions whose source artifact this session never
    /// served ([`EinmoReview::unopened_promotions`]). Advisory: it shows
    /// what was served, not what a person read.
    #[serde(default)]
    pub unopened: Vec<String>,
    /// Pending promotions whose source records an evaluator error rather
    /// than a normal result ([`EinmoReview::error_promotions`]). Advisory.
    #[serde(default)]
    pub evaluator_errors: Vec<EvaluatorErrorResponse>,
    /// What each pending promotion would do to its destination
    /// ([`EinmoReview::promotion_effects`]). Advisory.
    #[serde(default)]
    pub effects: Vec<PromotionEffectResponse>,
    /// Ids of pending actions whose artifact has changed since the
    /// decision ([`EinmoReview::changed_since_decided`]): an execute skips
    /// them.
    #[serde(default)]
    pub changed_since_decided: Vec<String>,
    /// (`EIMP-22` §S.3, prototype.) What the pending promotions rest on,
    /// per destination stage ([`EinmoReview::coverage`]). Advisory.
    #[serde(default)]
    pub coverage: Vec<CoverageResponse>,
    /// Names this plan and the content each decision was made on
    /// ([`EinmoReview::plan_digest`]). Sent back as `plan` in the execute
    /// request, it makes the execution apply to this plan or to nothing.
    #[serde(default)]
    pub digest: String,
}

/// What one pending promotion would do to its destination.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PromotionEffectResponse {
    /// The case.
    pub id: String,
    /// The stage promoted into.
    pub to: String,
    /// `new` (nothing there yet), `replaces` (a different result stands
    /// there and is replaced) or `same` (the same content is there; the
    /// promotion adds a signature or changes nothing).
    pub effect: String,
}

/// One pending promotion of a result that records an evaluator error.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EvaluatorErrorResponse {
    /// The case.
    pub id: String,
    /// Its recorded status: `input-error` or `output-error`.
    pub status: String,
}

async fn get_plan(
    State(state): State<Arc<AppState>>,
    Path(session): Path<SessionId>,
) -> Result<Json<PlanResponse>, ApiError> {
    let review = state.get(session)?;
    let plan = review.plan();
    let unopened = review
        .unopened_promotions()
        .iter()
        .map(|id| id.as_str().to_string())
        .collect();
    let evaluator_errors = review
        .error_promotions()
        .into_iter()
        .map(|(id, status)| EvaluatorErrorResponse {
            id: id.as_str().to_string(),
            status: status.to_string(),
        })
        .collect();
    let effects = review
        .promotion_effects()
        .into_iter()
        .map(|(id, to, effect)| PromotionEffectResponse {
            id: id.as_str().to_string(),
            to: to.dir_name().to_string(),
            effect: match effect {
                crate::PromotionEffect::New => "new",
                crate::PromotionEffect::Replaces => "replaces",
                crate::PromotionEffect::SameContent => "same",
            }
            .to_string(),
        })
        .collect();
    Ok(Json(PlanResponse {
        digest: review.plan_digest(&plan),
        coverage: review.coverage().into_iter().map(Into::into).collect(),
        unopened,
        evaluator_errors,
        effects,
        changed_since_decided: review
            .changed_since_decided()
            .iter()
            .map(|id| id.as_str().to_string())
            .collect(),
        actions: plan.actions.into_iter().map(Into::into).collect(),
        claims: plan.claims.into_iter().map(Into::into).collect(),
    }))
}

/// `POST /einmo/<session>/execute` request body. The passphrase, if
/// present, is used only long enough to build the `SignerSet` passed into
/// [`EinmoReview::execute`] — never stored on `AppState` or logged
/// (EIMP-2 §4).
#[derive(Deserialize)]
pub struct ExecuteRequest {
    /// Must be the literal string `"PROMOTE"` for any pending promotion to
    /// apply — a typo-resistant confirmation gate, not a security boundary.
    pub confirm: String,
    /// The `checked → verified` signing passphrase, if any pending decision
    /// promotes to `verified`. `output`/`checked → checked` promotions
    /// always use the computer/empty-passphrase key.
    #[serde(default)]
    pub passphrase: Option<String>,
    /// The `digest` of the plan the person was shown. If the plan is no
    /// longer that one, nothing is done. Required when the plan promotes
    /// to `verified`: a reviewer's passphrase must not sign a plan that
    /// grew after it was displayed.
    #[serde(default)]
    pub plan: Option<String>,
}

impl std::fmt::Debug for ExecuteRequest {
    /// Never renders the raw passphrase — this doc comment's own "never
    /// logged" promise otherwise has nothing stopping the first
    /// `tracing::debug!("{:?}", req)` (or similar) from breaking it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExecuteRequest")
            .field("confirm", &self.confirm)
            .field("plan", &self.plan)
            .field(
                "passphrase",
                &self.passphrase.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

/// One completed action, as returned by `POST … /execute`.
#[derive(Debug, Serialize, Deserialize)]
pub struct ExecutedResponse {
    /// The case id.
    pub id: String,
    /// What happened (e.g. `"promoted to checked"`).
    pub detail: String,
    /// See [`crate::review::Executed::non_human`] — `true` if this was a
    /// promotion to `verified` signed with a well-known computer key (a
    /// non-human attestation), never silently dropped on this path.
    pub non_human: bool,
}

/// The result of `POST … /execute`.
#[derive(Debug, Serialize, Deserialize)]
pub struct ExecuteResponse {
    /// Actions that completed.
    pub executed: Vec<ExecutedResponse>,
    /// Case ids skipped because their source drifted since planning.
    pub skipped: Vec<String>,
    /// Things the reviewer should know that did not stop the run — today,
    /// that the verified passphrase is short enough to guess offline. The
    /// same text `einmo promote` prints. Never contains the passphrase.
    #[serde(default)]
    pub warnings: Vec<String>,
}

async fn post_execute(
    State(state): State<Arc<AppState>>,
    Path(session): Path<SessionId>,
    Json(req): Json<ExecuteRequest>,
) -> Result<Json<ExecuteResponse>, ApiError> {
    let review = state.get(session)?;
    let plan = review.plan();
    let has_promotion = plan
        .actions
        .iter()
        .any(|a| matches!(a, crate::review::PlannedAction::Promote { .. }));
    if has_promotion && req.confirm != "PROMOTE" {
        return Err(ApiError::BadRequest(
            "execute needs confirm: \"PROMOTE\" when any pending decision promotes".to_string(),
        ));
    }
    // `[signing] verified_source = "interactive"` (EIMP-02 §S.3): a
    // passphrase in a request body did not come from this process's prompt,
    // whoever typed it into whichever client. Refused before anything runs.
    if req.passphrase.is_some() && review.verified_passphrase_interactive_only() {
        return Err(ApiError::BadRequest(
            crate::config::refused_verified_source("an execute request to the review server"),
        ));
    }

    // The confirmation is for the plan that was shown. Anything that can
    // reach this server can add a decision after the plan is displayed and
    // before it is confirmed; without this, the reviewer's one passphrase
    // would sign that too.
    let to_verified = plan.actions.iter().any(|a| {
        matches!(
            a,
            crate::review::PlannedAction::Promote {
                to: crate::Stage::Verified,
                ..
            }
        )
    });
    match &req.plan {
        Some(shown) if *shown != review.plan_digest(&plan) => {
            return Err(ApiError::BadRequest(
                crate::review::PLAN_NOT_THE_ONE_SHOWN.to_string(),
            ));
        }
        None if to_verified => {
            return Err(ApiError::BadRequest(
                "an execute that promotes to verified must name the plan that was shown: \
                 send \"plan\" with the `digest` from GET …/plan. Nothing was done"
                    .to_string(),
            ));
        }
        _ => {}
    }

    // The passphrase lives in this request's Json<ExecuteRequest> only —
    // built into a SignerSet right here, handed to execute() for the
    // duration of this one call, and dropped when this function returns.
    // Never stored on AppState, never logged (EIMP-2 §4).
    let mut warnings: Vec<String> = req
        .passphrase
        .as_deref()
        .and_then(crate::config::passphrase_guessability)
        .into_iter()
        .collect();
    // The page takes the passphrase once, so a typo is a different key and
    // signs all the same.
    if to_verified && let Some(passphrase) = req.passphrase.as_deref() {
        warnings.extend(review.unnamed_reviewer_warning(passphrase));
    }
    let keys = crate::review::SignerSet {
        to_checked: crate::config::KeySource::from_passphrase(""),
        to_verified: req
            .passphrase
            .map(crate::config::KeySource::from_passphrase),
    };
    // Compared again inside, on the reading of the decisions the execution
    // uses: the comparison above is only the early answer.
    let report = review
        .execute_shown(&plan, &keys, req.plan.as_deref())
        .map_err(ApiError::from)?;
    state.publish(
        session,
        ReviewEvent::Executed {
            executed: report
                .executed
                .iter()
                .map(|e| e.id.as_str().to_string())
                .collect(),
            skipped: report.skipped.iter().map(|id| id.to_string()).collect(),
        },
    );
    Ok(Json(ExecuteResponse {
        executed: report
            .executed
            .into_iter()
            .map(|e| ExecutedResponse {
                id: e.id.as_str().to_string(),
                detail: e.detail,
                non_human: e.non_human,
            })
            .collect(),
        skipped: report
            .skipped
            .into_iter()
            .map(|id| id.to_string())
            .collect(),
        warnings,
    }))
}

/// `POST /einmo/<session>/cases/<id>/flag/<stage>` request body.
#[derive(Debug, Deserialize)]
pub struct FlagRequest {
    /// The advisory reason recorded in the flagged file.
    pub reason: String,
}

/// Flag `id` at `stage` immediately — a single atomic call, unlike promote
/// (EIMP-2 §3, `EinmoReview::flag_now`).
async fn flag_case(
    State(state): State<Arc<AppState>>,
    Path((session, id, stage)): Path<(SessionId, EinmoId, Stage)>,
    Json(req): Json<FlagRequest>,
) -> Result<StatusCode, ApiError> {
    let review = state.get(session)?;
    review.flag_now(&id, stage, &req.reason)?;
    state.publish(
        session,
        ReviewEvent::ItemChanged {
            id: id.as_str().to_string(),
        },
    );
    Ok(StatusCode::OK)
}

/// Retract (demote) `id` from `stage` immediately — a single atomic call,
/// unlike promote (EIMP-2 §3, `EinmoReview::retract_now`). Cascades forward
/// through every stage promoted from it (`output` → `checked` → `verified`);
/// `generated` is refused (EIMP-01 §S.6).
async fn retract_case(
    State(state): State<Arc<AppState>>,
    Path((session, id, stage)): Path<(SessionId, EinmoId, Stage)>,
) -> Result<StatusCode, ApiError> {
    let review = state.get(session)?;
    review.retract_now(&id, stage)?;
    state.publish(
        session,
        ReviewEvent::ItemChanged {
            id: id.as_str().to_string(),
        },
    );
    Ok(StatusCode::OK)
}

/// `GET /einmo/{session}/what-if` response: whether this server runs
/// what-if, and with what.
#[derive(Debug, Serialize, Deserialize)]
pub struct WhatIfAvailable {
    /// The command a run executes, exactly; none if the server runs none.
    pub command: Option<String>,
    /// The longest a run may take, in seconds. A suite's own per-case
    /// limit applies where it is shorter.
    pub limit_seconds: u64,
}

/// `POST /einmo/{session}/cases/{id}/what-if` response body: the run, and
/// its `OUTPUT` as a table where it is one.
#[derive(Debug, Serialize, Deserialize)]
pub struct WhatIfResponse {
    /// The run.
    #[serde(flatten)]
    pub run: crate::what_if::OneRun,
    /// The result's `OUTPUT` rendered, as a stage's sections are.
    #[serde(default)]
    pub rendered: Vec<RenderedSection>,
}

/// `POST /einmo/{session}/cases/{id}/what-if` request body.
#[derive(Debug, Deserialize)]
pub struct WhatIfRequest {
    /// The input to run the case on, in place of the suite's. Absent or
    /// null: the suite's own input, byte for byte as it is on disk — the
    /// way to run a case unedited, whatever a text box did to its line
    /// endings.
    #[serde(default)]
    pub input: Option<String>,
}

/// `GET /einmo/{session}/cases/{id}/what-if` response: the suite's own
/// input for the case, as it is on disk now.
#[derive(Debug, Serialize, Deserialize)]
pub struct WhatIfInput {
    /// The input as text; none if it is not UTF-8 (it can still be run,
    /// unedited).
    pub input: Option<String>,
    /// How many bytes it is.
    pub bytes: usize,
    /// SHA-256 of those bytes, in hex.
    pub sha256: String,
}

async fn what_if_input(
    State(state): State<Arc<AppState>>,
    Path((session, id)): Path<(SessionId, EinmoId)>,
) -> Result<Json<WhatIfInput>, ApiError> {
    use sha2::{Digest as _, Sha256};
    let review = state.get(session)?;
    if state.what_if_command.is_none() {
        return Err(ApiError::WhatIfOff);
    }
    let bytes = crate::what_if::suite_input(review.config(), &id)?;
    Ok(Json(WhatIfInput {
        sha256: Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        bytes: bytes.len(),
        input: String::from_utf8(bytes).ok(),
    }))
}

async fn what_if_available(
    State(state): State<Arc<AppState>>,
    Path(session): Path<SessionId>,
) -> Result<Json<WhatIfAvailable>, ApiError> {
    state.get(session)?;
    Ok(Json(WhatIfAvailable {
        command: state.what_if_command.clone(),
        limit_seconds: WHAT_IF_LIMIT.as_secs(),
    }))
}

/// Run one case on an edited input (`EIMP-22` §S.13, prototype). The
/// command is the server's, the run happens in a directory outside the
/// suite that is removed afterwards, and nothing in the suite or the
/// session changes: no decision, no event, nothing signed.
async fn what_if_case(
    State(state): State<Arc<AppState>>,
    Path((session, id)): Path<(SessionId, EinmoId)>,
    Json(req): Json<WhatIfRequest>,
) -> Result<Json<WhatIfResponse>, ApiError> {
    let review = state.get(session)?;
    let Some(command) = state.what_if_command.clone() else {
        return Err(ApiError::WhatIfOff);
    };
    // Held by the run itself, not by this request: a client that goes
    // away does not free the place while its evaluator still runs.
    let Ok(running) = state.what_if_running.clone().try_lock_owned() else {
        return Err(ApiError::WhatIfBusy);
    };
    let run = tokio::task::spawn_blocking(move || {
        let _running = running;
        crate::what_if::run_one(
            review.config(),
            &command,
            &id,
            req.input.as_deref().map(str::as_bytes),
            WHAT_IF_LIMIT,
        )
    })
    .await
    .map_err(|e| ApiError::BadRequest(format!("the what-if run did not finish: {e}")))??;
    let rendered = rendered_sections(&[("OUTPUT".to_string(), run.output.clone())]);
    Ok(Json(WhatIfResponse { run, rendered }))
}

/// Build the router. `state` is shared across every route via axum's
/// `State` extractor.
pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/einmo/sessions", post(create_session))
        .route("/einmo/{session}/cases", get(list_cases))
        .route("/einmo/{session}/cases/{id}", get(case_detail))
        .route("/einmo/{session}/cases/{id}/body/{stage}", get(case_body))
        .route(
            "/einmo/{session}/cases/{id}/diff/{left}/{right}",
            get(case_diff),
        )
        .route("/einmo/{session}/cases/{id}/flag/{stage}", post(flag_case))
        .route(
            "/einmo/{session}/cases/{id}/retract/{stage}",
            post(retract_case),
        )
        .route(
            "/einmo/{session}/cases/{id}/decision",
            put(put_decision).delete(delete_decision),
        )
        .route("/einmo/{session}/cases/{id}/claim", post(claim_case))
        .route("/einmo/{session}/what-if", get(what_if_available))
        .route(
            "/einmo/{session}/cases/{id}/what-if",
            get(what_if_input).post(what_if_case),
        )
        .route("/einmo/{session}/plan", get(get_plan))
        .route("/einmo/{session}/execute", post(post_execute))
        .route("/einmo/{session}/events", get(session_events))
        .route("/review/{session}", get(serve_review_dhtml))
        .route("/", get(serve_review_dhtml_root))
        .with_state(state)
}

/// Bearer-token + `execute`-passphrase guard applied only to the TCP router
/// (`EIMP-1` §S.7, §S.7's TCP row: "TCP on 127.0.0.1 with a bearer token
/// only when a browser needs it"). UDS is left completely untouched by this
/// — [`router`] carries no auth layer at all, matching the spec's own
/// framing that a local socket's directory permissions already are the
/// access control (`EIMP-2`'s established mode-700 discipline).
#[derive(Clone)]
struct TcpGuard {
    /// The bearer token every TCP request must present
    /// (`Authorization: Bearer <token>`).
    token: String,
    /// `EIMP-2`'s standing caveat, restated in `EIMP-1` §S.7: the
    /// `checked → verified` passphrase travels **plaintext** in the
    /// `execute` request body, which is materially riskier over TCP than
    /// over a UDS (a local-only socket). Resolving that risk for real (TLS,
    /// mTLS) is out of scope for this EIMP — see the plan's own recorded
    /// decision. So by default this guard hard-refuses any TCP `execute`
    /// request whose body carries a non-null `passphrase`; setting this
    /// `true` (an explicit, separate opt-in flag — never implied by merely
    /// asking for TCP) lifts the refusal, on the caller's own informed
    /// judgment that their network path is trusted.
    allow_insecure_verified_passphrase: bool,
}

/// `axum::middleware::from_fn_with_state` guard for the TCP router: rejects
/// any request missing/mismatching the bearer token, then — unless
/// [`TcpGuard::allow_insecure_verified_passphrase`] — inspects `POST
/// … /execute` bodies and refuses (403, not silently ignoring the field) any
/// that carry a non-null `passphrase`. Every other request (including a
/// passphrase-less `execute`, e.g. a `checked`-only promotion) passes
/// through unchanged.
async fn tcp_guard(
    State(guard): State<TcpGuard>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let authorized = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.strip_prefix("Bearer ")
                .is_some_and(|presented| same_token(presented, &guard.token))
        });
    if !authorized && !is_review_page(&req) {
        return unauthorized_response();
    }
    if guard.allow_insecure_verified_passphrase
        || !(req.method() == axum::http::Method::POST && req.uri().path().ends_with("/execute"))
    {
        return next.run(req).await;
    }
    guard_execute_passphrase(req, next).await
}

/// Whether `presented` is the token, compared by digest: comparing the
/// strings themselves stops at the first differing byte, which tells
/// whoever is timing the answers how much of a guess was right.
fn same_token(presented: &str, token: &str) -> bool {
    use sha2::{Digest, Sha256};
    Sha256::digest(presented.as_bytes()) == Sha256::digest(token.as_bytes())
}

/// Whether `req` asks only for the review page itself. The page is the
/// same fixed text for everyone and holds nothing of any suite, and a
/// browser cannot attach a bearer token to the address a person opens — so
/// requiring the token for it made the page unreachable from any ordinary
/// browser. Everything the page then asks for still needs the token, which
/// the page takes from the address's `#token=` fragment (never sent to the
/// server, never logged by it).
fn is_review_page(req: &axum::extract::Request) -> bool {
    let path = req.uri().path();
    req.method() == axum::http::Method::GET
        && (path == "/"
            || path
                .strip_prefix("/review/")
                .is_some_and(|session| !session.is_empty() && !session.contains('/')))
}

fn unauthorized_response() -> Response {
    let body = serde_json::json!({ "error": "missing or invalid bearer token" });
    (StatusCode::UNAUTHORIZED, Json(body)).into_response()
}

/// The body-buffering half of [`tcp_guard`]'s `execute` check, split out so
/// the common-case (non-`execute`, or `allow_insecure_verified_passphrase`)
/// path above never pays for buffering a body it doesn't need to inspect.
async fn guard_execute_passphrase(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let (parts, body) = req.into_parts();
    let bytes = match axum::body::to_bytes(body, 1024 * 1024).await {
        Ok(bytes) => bytes,
        Err(_) => {
            let body = serde_json::json!({ "error": "could not read request body" });
            return (StatusCode::BAD_REQUEST, Json(body)).into_response();
        }
    };
    let has_passphrase = serde_json::from_slice::<serde_json::Value>(&bytes)
        .ok()
        .and_then(|v| v.get("passphrase").cloned())
        .is_some_and(|v| !v.is_null());
    if has_passphrase {
        let body = serde_json::json!({
            "error": "execute with a verified passphrase is refused over TCP by default \
                      (EIMP-1 §S.7: the passphrase travels plaintext in the request body, \
                      materially riskier over TCP than over a unix-domain socket) -- \
                      use the server's unix socket (the terminal client does), or re-run \
                      the server with --allow-insecure-tcp-verified-passphrase if you \
                      understand and accept that risk on this network path"
        });
        return (StatusCode::FORBIDDEN, Json(body)).into_response();
    }
    let req = axum::extract::Request::from_parts(parts, axum::body::Body::from(bytes));
    next.run(req).await
}

/// Build the TCP-served variant of [`router`]: the identical route table,
/// wrapped in `tcp_guard` (`EIMP-1` §S.7). UDS callers never pay for or
/// see this layer — only [`serve_tcp`]'s caller opts into it.
pub fn router_tcp(
    state: Arc<AppState>,
    token: String,
    allow_insecure_verified_passphrase: bool,
) -> Router {
    let guard = TcpGuard {
        token,
        allow_insecure_verified_passphrase,
    };
    router(state).layer(axum::middleware::from_fn_with_state(guard, tcp_guard))
}

/// Serve `app` over a unix-domain socket at `socket_path` until `shutdown`
/// resolves (EIMP-2 §7, `EIMP-1` §S.7/§S.7a).
///
/// **Socket lifecycle**: refuses to start if a stale socket file already
/// exists at `socket_path` and cannot be connected to (a genuinely dead
/// socket from a crashed prior run is removed and rebound; a socket a live
/// process is listening on is left alone — starting would just fail to
/// bind anyway). The socket file is removed on the way out, success or
/// error, so a clean shutdown leaves the directory as it found it.
///
/// **axum 0.8** (`EIMP-1` §S.7a): `axum::serve` accepts anything
/// implementing `axum::serve::Listener`, which includes
/// `tokio::net::UnixListener` directly (confirmed by reading
/// `axum-0.8.9/src/serve/listener.rs`'s `#[cfg(unix)] impl Listener for
/// tokio::net::UnixListener` before deleting the hand-rolled accept loop
/// this function used to run under axum 0.7.9, whose `serve()` was
/// TCP-only). That whole glue — a manual `UnixListener::accept` loop
/// feeding each connection through `hyper`'s HTTP/1.1 connection builder
/// via `hyper-util`'s `TokioIo`/`TowerToHyperService` — is gone; this is
/// now the same four-line shape `EIMP-1` §S.7a's snippet illustrates, with
/// the stale-vs-live probe kept exactly as it was (the snippet's
/// unconditional `remove_file` is explicitly wrong per that section's own
/// implementation notes).
///
/// # Errors
///
/// Returns an error if the socket cannot be bound (including the
/// stale-socket-still-live case above).
pub async fn serve_uds(
    app: Router,
    socket_path: &std::path::Path,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    use tokio::net::UnixListener;

    if socket_path.exists() {
        // A live socket refuses a fresh bind on its own (AddrInUse); only a
        // genuinely stale one (no listener left) needs manual removal.
        match tokio::net::UnixStream::connect(socket_path).await {
            Ok(_) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AddrInUse,
                    format!("a server is already listening at {}", socket_path.display()),
                ));
            }
            Err(_) => std::fs::remove_file(socket_path)?,
        }
    }
    let listener = UnixListener::bind(socket_path)?;
    // Owner only. The socket carries the reviewer's passphrase and takes
    // their decisions; nobody else on the machine has business with it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600))?;
    }

    let result = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await;
    let _ = std::fs::remove_file(socket_path); // best-effort cleanup either way
    result
}

/// Serve `app` over TCP at `addr` until `shutdown` resolves (`EIMP-1` §S.7:
/// "TCP on 127.0.0.1 with a bearer token only when a browser needs it" —
/// UDS stays the default; this is the opt-in). `app` is expected to already
/// carry [`router_tcp`]'s auth/passphrase-guard layer — this function is
/// deliberately a thin bind-and-serve, the TCP analogue of [`serve_uds`],
/// with the transport-specific safety policy factored into the router
/// builder instead of duplicated here.
///
/// **Loopback-only, enforced, not just documented.** A bind address whose
/// IP is not loopback (`127.0.0.1`/`::1`) is refused before any socket is
/// opened — "TCP on 127.0.0.1" in `EIMP-1` §S.7 is a hard invariant, not a
/// suggestion a caller could override by passing `0.0.0.0`.
///
/// # Errors
///
/// Returns an error if `addr` is not a loopback address, or if the socket
/// cannot be bound.
pub async fn serve_tcp(
    app: Router,
    addr: std::net::SocketAddr,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    if !addr.ip().is_loopback() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "refusing to bind TCP at {addr}: EIMP-1 §S.7 requires a loopback address \
                 (127.0.0.1/::1), never a wider-reachable one"
            ),
        ));
    }
    let listener = bind_tcp(addr).await?;
    serve_tcp_on(app, listener, shutdown).await
}

/// Bind the loopback listener [`serve_tcp_on`] serves over. Separate from
/// serving so a caller asked for port 0 can learn (and tell a person) the
/// port it was given before the first request.
///
/// # Errors
///
/// As [`serve_tcp`].
pub async fn bind_tcp(addr: std::net::SocketAddr) -> std::io::Result<tokio::net::TcpListener> {
    if !addr.ip().is_loopback() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "refusing to bind TCP at {addr}: EIMP-1 §S.7 requires a loopback address \
                 (127.0.0.1/::1), never a wider-reachable one"
            ),
        ));
    }
    tokio::net::TcpListener::bind(addr).await
}

/// Serve `app` over a listener from [`bind_tcp`].
///
/// # Errors
///
/// Returns an error if serving fails.
pub async fn serve_tcp_on(
    app: Router,
    listener: tokio::net::TcpListener,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
}

/// The environment variable overriding the private-socket scratch
/// directory's base (`EIMP-1` §S.7a) — same override-with-a-default shape
/// `journal.rs`'s `EINMO_JOURNAL_DIR` and `einmo_review_client.sh`'s
/// `EINMO_REVIEW_CLIENT_DIR` already establish.
const PRIVATE_SOCKET_BASE_ENV: &str = "EINMO_REVIEW_PRIVATE_DIR";

/// The base directory [`private_socket_path`] mints private per-session
/// socket directories under: `$EINMO_REVIEW_PRIVATE_DIR` if set, else a
/// fixed subdirectory of the system temp dir.
fn private_socket_base_dir() -> std::path::PathBuf {
    match std::env::var_os(PRIVATE_SOCKET_BASE_ENV) {
        Some(dir) => std::path::PathBuf::from(dir),
        None => std::env::temp_dir().join("einmo-review-private"),
    }
}

/// Mint a fresh, unpredictable socket path for the TUI-owned private server
/// mode (`EIMP-1` §S.7a): a caller wants "a private, unpredictable socket
/// inside a mode-700 hardened scratch directory" rather than a fixed,
/// world-known path like `.einmo-review.sock`. This is the server-side
/// capability Phase D's client script drives — it does not itself start a
/// server, only reserves the path a subsequent [`serve_uds`] call binds to.
///
/// **The directory's random name plus its 0700 permissions are the whole
/// access control** — exactly `einmo_review_client.sh`'s own
/// `mktemp -d`-then-`harden_dir` pattern (an unguessable directory, files
/// inside it named predictably), and `journal.rs`'s `harden_dir` for the
/// Rust-side equivalent this function reuses directly rather than
/// hand-rolling a second copy. Nothing else on the machine can discover or
/// guess the resulting path without already being able to read this
/// process's own memory or the hardened directory's listing.
///
/// # Errors
///
/// Returns an error if a fresh directory name could not be minted after
/// several attempts (astronomically unlikely with 128 bits of randomness —
/// this only guards against a corrupted RNG or a full filesystem), or if
/// the directory could not be created/hardened.
pub fn private_socket_path() -> std::io::Result<std::path::PathBuf> {
    use rand_core::{OsRng, RngCore};

    let base = private_socket_base_dir();
    // Harden the BASE dir too, not just the per-session leaf below --
    // otherwise, under a typical umask, `base` ends up world-readable/
    // executable and leaks every "unpredictable" session directory's name
    // to any local user who lists it (the leaf's own 0700 still blocks
    // traversal INTO it, but the name itself is no longer a secret).
    crate::journal::harden_dir(&base)?;
    for _ in 0..8 {
        let mut bytes = [0u8; 16];
        OsRng.fill_bytes(&mut bytes);
        let dir = base.join(format!("einmo-review-{}", hex::encode(bytes)));
        match std::fs::create_dir(&dir) {
            Ok(()) => {
                crate::journal::harden_dir(&dir)?;
                return Ok(dir.join("review.sock"));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not mint a fresh private socket directory after 8 attempts",
    ))
}

const REVIEW_DHTML: &str = include_str!("dhtml/review.html");

/// What the browser is told about the review page. A person types a
/// signing passphrase into this page, so it is confined: it may talk only
/// to the server that sent it, may not be framed by another page (where a
/// click could be steered), is not cached, and sends no referrer.
///
/// The one script that may run is the page's own, named by its SHA-256:
/// no other inline script and no `on…=` attribute runs, so text that
/// reached the page as markup could not act with the reviewer's session.
/// Styles are still allowed inline (the page's own are); nothing is loaded
/// from anywhere else.
fn review_page_headers() -> [(header::HeaderName, &'static str); 5] {
    static POLICY: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        format!(
            "default-src 'none'; script-src 'sha256-{}'; style-src 'unsafe-inline'; \
             connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
            review_page_script_hash()
        )
    });
    [
        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        (header::CONTENT_SECURITY_POLICY, POLICY.as_str()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-store"),
    ]
}

/// The base64 SHA-256 of the page's one `<script>` element's text, as a
/// content security policy names it.
fn review_page_script_hash() -> String {
    use base64::Engine as _;
    use sha2::{Digest, Sha256};
    let (_, rest) = REVIEW_DHTML
        .split_once("<script>")
        .expect("the review page has a script");
    let (script, _) = rest
        .split_once("</script>")
        .expect("the review page's script is closed");
    base64::engine::general_purpose::STANDARD.encode(Sha256::digest(script.as_bytes()))
}

async fn serve_review_dhtml() -> impl IntoResponse {
    (review_page_headers(), REVIEW_DHTML)
}

async fn serve_review_dhtml_root() -> impl IntoResponse {
    (review_page_headers(), REVIEW_DHTML)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    static JOURNAL_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    struct TestContext {
        _journal_guard: std::sync::MutexGuard<'static, ()>,
        _journal_tmp: tempfile::TempDir,
        suite: tempfile::TempDir,
    }

    impl TestContext {
        fn path(&self) -> &std::path::Path {
            self.suite.path()
        }
    }

    fn test_context() -> TestContext {
        let guard = JOURNAL_ENV_LOCK.lock().unwrap();
        let journal_tmp = tempfile::tempdir().unwrap();
        // SAFETY: serialized by `JOURNAL_ENV_LOCK`.
        unsafe {
            std::env::set_var("EINMO_JOURNAL_DIR", journal_tmp.path());
        }
        TestContext {
            _journal_guard: guard,
            _journal_tmp: journal_tmp,
            suite: tempfile::tempdir().unwrap(),
        }
    }

    fn write_input(dir: &std::path::Path, rel: &str, content: &str) {
        let path = dir.join("input").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    struct Echo;
    impl crate::einmo_suite::Evaluator for Echo {
        fn evaluate(&self, source: &str) -> std::result::Result<Vec<String>, String> {
            Ok(vec![source.trim().to_string()])
        }
    }

    fn seeded_suite() -> TestContext {
        let ctx = test_context();
        write_input(ctx.path(), "a.foo", "{1+1;}");
        generate_and_accept(ctx.path());
        ctx
    }

    /// Run the evaluator over the suite and accept the results as the
    /// `output/` baseline — generate, then `promote generated to output`.
    ///
    /// EIMP-01 §S.2: evaluation writes only `generated/`, so a fixture that
    /// needs a committed baseline has to promote, exactly as a user would.
    /// These review-server tests are all *about* a suite that already has an
    /// `output/` stage, so this is where they get one.
    fn generate_and_accept(dir: &std::path::Path) {
        let config =
            crate::config::TestConfig::new(dir, crate::einmo_suite::ValidationLevel::Output);
        crate::einmo_suite::EinmoTestRunner::new(config.clone())
            .evaluate_all(&Echo)
            .unwrap();
        crate::suite::EinmoSuite::scan(crate::storage::EinmoDirectory::new(config), None)
            .unwrap()
            .promote(
                Stage::Generated,
                Stage::Output,
                &crate::config::KeySource::from_passphrase(""),
                None,
                None,
            )
            .unwrap();
    }

    fn promote_output_to_checked(dir: &std::path::Path) {
        let config =
            crate::config::TestConfig::new(dir, crate::einmo_suite::ValidationLevel::Output);
        crate::suite::EinmoSuite::scan(crate::storage::EinmoDirectory::new(config), None)
            .unwrap()
            .promote(
                Stage::Output,
                Stage::Checked,
                &crate::config::KeySource::from_passphrase(""),
                None,
                None,
            )
            .unwrap();
    }

    /// The digest of the plan as a client would be shown it.
    async fn shown_plan(app: &Router, session: SessionId, token: Option<&str>) -> String {
        let mut req = Request::get(format!("/einmo/{session}/plan"));
        if let Some(token) = token {
            req = req.header("authorization", format!("Bearer {token}"));
        }
        let resp = app
            .clone()
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let plan: PlanResponse = body_json(resp).await;
        assert_eq!(plan.digest.len(), 64);
        plan.digest
    }

    async fn body_json<T: serde::de::DeserializeOwned>(response: Response) -> T {
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn create_session_then_list_cases() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let app = router(state.clone());

        let req = Request::post("/einmo/sessions")
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({ "suite": tmp.path() })).unwrap(),
            ))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let created: CreateSessionResponse = body_json(resp).await;

        let req = Request::get(format!("/einmo/{}/cases", created.session))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let cases: Vec<CaseSummary> = body_json(resp).await;
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].id, "a.foo");
    }

    /// Every file under `root`, with its bytes.
    fn tree(root: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
        let mut found = Vec::new();
        let mut dirs = vec![root.to_path_buf()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else {
                    let bytes = std::fs::read(&path).unwrap();
                    found.push((path, bytes));
                }
            }
        }
        found.sort();
        found
    }

    async fn open_session(app: &Router, suite: &std::path::Path) -> String {
        let req = Request::post("/einmo/sessions")
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({ "suite": suite })).unwrap(),
            ))
            .unwrap();
        let created: CreateSessionResponse =
            body_json(app.clone().oneshot(req).await.unwrap()).await;
        created.session
    }

    async fn what_if(app: &Router, session: &str, case: &str, input: &str) -> Response {
        let req = Request::post(format!("/einmo/{session}/cases/{case}/what-if"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({ "input": input })).unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap()
    }

    /// (`EIMP-22` §S.13, prototype.) The server runs nothing unless it was
    /// started with a command, and a request cannot supply one.
    #[tokio::test]
    async fn a_what_if_run_is_refused_unless_the_server_was_started_with_a_command() {
        let tmp = seeded_suite();
        let app = router(Arc::new(AppState::default()));
        let session = open_session(&app, tmp.path()).await;
        let req = Request::get(format!("/einmo/{session}/what-if"))
            .body(Body::empty())
            .unwrap();
        let available: WhatIfAvailable = body_json(app.clone().oneshot(req).await.unwrap()).await;
        assert_eq!(available.command, None);

        let before = tree(tmp.path());
        let resp = what_if(&app, &session, "a.foo", "{2+2;}").await;
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
        // A command in the request is not a field the server reads.
        let req = Request::post(format!("/einmo/{session}/cases/a.foo/what-if"))
            .header("content-type", "application/json")
            .body(Body::from(
                r#"{"input":"x","command":"touch pwned"}"#.to_string(),
            ))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
        assert_eq!(tree(tmp.path()), before);
    }

    /// (`EIMP-22` §S.13, prototype.) A run from the page returns the
    /// result and how it differs from what the suite holds, and changes
    /// nothing in the suite.
    #[tokio::test]
    async fn a_what_if_run_from_the_page_returns_the_result_and_changes_nothing() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::with_what_if_command("cat"));
        let app = router(state.clone());
        let session = open_session(&app, tmp.path()).await;
        let req = Request::get(format!("/einmo/{session}/what-if"))
            .body(Body::empty())
            .unwrap();
        let available: WhatIfAvailable = body_json(app.clone().oneshot(req).await.unwrap()).await;
        assert_eq!(available.command.as_deref(), Some("cat"));
        let before = tree(tmp.path());

        let resp = what_if(&app, &session, "a.foo", "{2+2;}\n").await;
        assert_eq!(resp.status(), StatusCode::OK);
        let run: crate::what_if::OneRun = body_json(resp).await;
        assert_eq!(run.case, "a.foo");
        assert_eq!(run.command, "cat");
        assert_eq!(run.status, "normal");
        assert_eq!(run.output, "{2+2;}\n");
        assert_eq!(run.against.as_deref(), Some("output"));
        assert!(!run.same);
        let output = run
            .differing
            .iter()
            .find(|d| d.section == "OUTPUT")
            .expect("OUTPUT differs");
        assert!(output.diff.contains("-{1+1;}") && output.diff.contains("+{2+2;}"));
        assert_eq!(run.unreadable, None);
        assert!(run.edited);
        assert_eq!(run.left_behind, None);
        assert_eq!(tree(tmp.path()), before, "a what-if run changed the suite");

        // A case the suite does not have: refused, nothing run.
        let resp = what_if(&app, &session, "nope.foo", "x").await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

        // A held file that cannot be read is said to be so.
        let held = tmp.path().join("output/a.foo.einmo");
        let text = std::fs::read_to_string(&held).unwrap();
        std::fs::write(&held, text.replacen("1+1", "1+2", 1)).unwrap();
        let run: crate::what_if::OneRun =
            body_json(what_if(&app, &session, "a.foo", "{2+2;}\n").await).await;
        assert!(run.unreadable.is_some() && !run.same, "{run:?}");

        // One at a time.
        let _running = state.what_if_running.clone().try_lock_owned().unwrap();
        let resp = what_if(&app, &session, "a.foo", "{2+2;}\n").await;
        assert_eq!(resp.status(), StatusCode::CONFLICT);
    }

    /// (`EIMP-22` §S.13, prototype.) "Unedited" is the suite's own bytes,
    /// decided by the server: a text box turns `\r\n` into `\n`, and a
    /// page that sent what its box held reported an untouched case as
    /// edited and differing. A case that depends on another has that one
    /// run first, so its comparison is made as generation makes it.
    #[tokio::test]
    async fn an_unedited_what_if_runs_the_suites_own_bytes() {
        let ctx = test_context();
        write_input(ctx.path(), "crlf.foo", "one\r\ntwo\r\n");
        write_input(ctx.path(), "base.foo", "left\n");
        write_input(ctx.path(), "base++more.foo", "left\nright\n");
        let config =
            crate::config::TestConfig::new(ctx.path(), crate::einmo_suite::ValidationLevel::Output);
        let cat = crate::cli::CommandEvaluator {
            command: "cat".to_string(),
            limit: None,
        };
        crate::einmo_suite::EinmoTestRunner::new(config.clone())
            .evaluate_all(&cat)
            .unwrap();
        crate::suite::EinmoSuite::scan(crate::storage::EinmoDirectory::new(config), None)
            .unwrap()
            .promote(
                Stage::Generated,
                Stage::Output,
                &crate::config::KeySource::from_passphrase(""),
                None,
                None,
            )
            .unwrap();
        let app = router(Arc::new(AppState::with_what_if_command("cat")));
        let session = open_session(&app, ctx.path()).await;
        let post = |case: &'static str, body: &'static str| {
            let req = Request::post(format!("/einmo/{session}/cases/{case}/what-if"))
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap();
            app.clone().oneshot(req)
        };

        // What the page is given to show: the input as it is on disk.
        let req = Request::get(format!("/einmo/{session}/cases/crlf.foo/what-if"))
            .body(Body::empty())
            .unwrap();
        let shown: WhatIfInput = body_json(app.clone().oneshot(req).await.unwrap()).await;
        assert_eq!(shown.input.as_deref(), Some("one\r\ntwo\r\n"));
        assert_eq!(shown.bytes, 10);

        // No input: the suite's own bytes, carriage returns and all.
        let run: crate::what_if::OneRun = body_json(post("crlf.foo", "{}").await.unwrap()).await;
        assert!(run.same && !run.edited, "{run:?}");
        // What a text box would have sent is an edit, and is called one.
        let run: crate::what_if::OneRun =
            body_json(post("crlf.foo", r#"{"input":"one\ntwo\n"}"#).await.unwrap()).await;
        assert!(!run.same && run.edited, "{run:?}");
        // The same bytes sent as text are not an edit.
        let run: crate::what_if::OneRun = body_json(
            post("crlf.foo", r#"{"input":"one\r\ntwo\r\n"}"#)
                .await
                .unwrap(),
        )
        .await;
        assert!(run.same && !run.edited, "{run:?}");

        // A dependent case, unedited, is the same as held — its
        // comparison with the case it depends on included.
        let run: crate::what_if::OneRun =
            body_json(post("base++more.foo", "{}").await.unwrap()).await;
        assert!(run.same, "{run:?}");
    }

    /// (`EIMP-22` §S.13, prototype.) The server's limit is a cap: a suite
    /// may shorten it and cannot lengthen it, since a client chooses the
    /// suite. Here the suite allows an hour and the run is stopped in one
    /// second.
    #[test]
    fn a_suite_cannot_lengthen_the_what_if_time_limit() {
        let ctx = seeded_suite();
        std::fs::write(
            ctx.path().join("einmo.toml"),
            "[suite]\nduration_limit = 3600\n",
        )
        .unwrap();
        let review = EinmoReview::open(ctx.path());
        let config = review.config();
        assert_eq!(
            config.duration_limit(),
            Some(std::time::Duration::from_secs(3600))
        );
        let id = EinmoId::from_input_rel(std::path::Path::new("a.foo")).unwrap();
        let started = std::time::Instant::now();
        let run = crate::what_if::run_one(
            config,
            "sleep 20",
            &id,
            None,
            std::time::Duration::from_secs(1),
        )
        .unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
        assert_ne!(run.status, "normal", "{run:?}");
        assert_eq!(run.left_behind, None);
    }

    /// A row of the worklist carries a mark of the case's content, so a
    /// page that has drawn a case can tell that the file under it changed
    /// — the row's status and decision do not say so.
    #[tokio::test]
    async fn a_case_row_says_when_the_content_under_it_changed() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let app = router(state.clone());
        let req = Request::post("/einmo/sessions")
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({ "suite": tmp.path() })).unwrap(),
            ))
            .unwrap();
        let created: CreateSessionResponse =
            body_json(app.clone().oneshot(req).await.unwrap()).await;
        let list = || async {
            let req = Request::get(format!("/einmo/{}/cases", created.session))
                .body(Body::empty())
                .unwrap();
            let cases: Vec<CaseSummary> = body_json(app.clone().oneshot(req).await.unwrap()).await;
            cases
        };
        let before = list().await;
        assert_eq!(before[0].content.len(), 16);
        assert_eq!(
            list().await[0].content,
            before[0].content,
            "unchanged, same mark"
        );

        let artifact = tmp.path().join("output/a.foo.einmo");
        let mut bytes = std::fs::read(&artifact).unwrap();
        bytes.push(b'\n');
        std::fs::write(&artifact, bytes).unwrap();
        assert_ne!(list().await[0].content, before[0].content);
    }

    /// A session cannot be opened over a path that is not a suite.
    #[tokio::test]
    async fn create_session_400s_on_a_path_that_is_not_a_suite() {
        let tmp = seeded_suite();
        for not_a_suite in [tmp.path().join("nosuch"), tmp.path().join("output")] {
            let app = router(Arc::new(AppState::default()));
            let req = Request::post("/einmo/sessions")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&serde_json::json!({ "suite": not_a_suite })).unwrap(),
                ))
                .unwrap();
            let resp = app.oneshot(req).await.unwrap();
            assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "{not_a_suite:?}");
        }
    }

    #[tokio::test]
    async fn unknown_session_404s_on_every_route() {
        let state = Arc::new(AppState::default());
        let app = router(state);

        for uri in [
            "/einmo/deadbeefdeadbeef/cases",
            "/einmo/deadbeefdeadbeef/cases/a.foo",
            "/einmo/deadbeefdeadbeef/cases/a.foo/body/output",
            "/einmo/deadbeefdeadbeef/cases/a.foo/diff/output/checked",
        ] {
            let req = Request::get(uri).body(Body::empty()).unwrap();
            let resp = app.clone().oneshot(req).await.unwrap();
            assert_eq!(resp.status(), StatusCode::NOT_FOUND, "{uri}");
        }
    }

    #[tokio::test]
    async fn case_body_returns_verified_sections() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::get(format!("/einmo/{session}/cases/a.foo/body/output"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body: BodyResponse = body_json(resp).await;
        assert!(body.sections.iter().any(|(name, _)| name == "OUTPUT"));
    }

    /// (`EIMP-22` §S.5, prototype.) A section that is a table comes back
    /// rendered as well as in full; one that is not, only in full.
    #[test]
    fn a_table_section_is_rendered_beside_its_text() {
        let sections = vec![
            ("INPUT".to_string(), "name,n\na,1\n".to_string()),
            ("OUTPUT".to_string(), "it printed some prose".to_string()),
        ];
        let rendered = rendered_sections(&sections);
        let [only] = &rendered[..] else {
            panic!("{rendered:?}");
        };
        assert_eq!(
            (only.section.as_str(), only.renderer.as_str()),
            ("INPUT", "csv")
        );
        assert_eq!(only.rows, [["name", "n"], ["a", "1"]]);
        assert_eq!(
            only.digest,
            crate::render::render("name,n\na,1\n").unwrap().digest()
        );
        // A response from before this field existed still reads.
        let old: BodyResponse = serde_json::from_str(r#"{"sections":[["OUTPUT","x"]]}"#).unwrap();
        assert!(old.rendered.is_empty());
    }

    #[tokio::test]
    async fn case_diff_returns_all_equal_when_stages_match() {
        let tmp = seeded_suite();
        promote_output_to_checked(tmp.path());
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::get(format!("/einmo/{session}/cases/a.foo/diff/output/checked"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let diff: DiffResponse = body_json(resp).await;
        assert!(!diff.sections.is_empty());
        assert!(!diff.sections.iter().any(|s| s.name == "STAMPS"));
        for section in &diff.sections {
            assert!(
                section
                    .lines
                    .iter()
                    .all(|l| matches!(l, DiffLineResponse::Equal { .. })),
                "{:?}",
                section
            );
        }
    }

    #[tokio::test]
    async fn case_diff_404s_on_unknown_case() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::get(format!(
            "/einmo/{session}/cases/does-not-exist.foo/diff/output/checked"
        ))
        .body(Body::empty())
        .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn case_diff_400s_on_invalid_stage() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::get(format!("/einmo/{session}/cases/a.foo/diff/output/bogus"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn unknown_case_404s() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::get(format!("/einmo/{session}/cases/does-not-exist.foo"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    /// A path traversal attempt in the `<id>` segment must be rejected by
    /// the `Path<EinmoId>` extractor itself (`EinmoId`'s `Deserialize`
    /// routes through the same validation as `TryFrom<&str>`) — a `400`,
    /// before `case_detail`'s body runs at all (EIMP-2 §3a).
    #[tokio::test]
    async fn malformed_id_400s_at_the_extractor() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::get(format!("/einmo/{session}/cases/..%2f..%2fetc%2fpasswd"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn flag_endpoint_moves_the_case_and_returns_ok() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::post(format!("/einmo/{session}/cases/a.foo/flag/output"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({ "reason": "looks wrong" })).unwrap(),
            ))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        assert!(!tmp.path().join("output/a.foo.einmo").exists());
        let flagged =
            std::fs::read_to_string(tmp.path().join("output/flagged/a.foo.einmo")).unwrap();
        assert!(flagged.contains("# flagged: looks wrong"));

        // The case still appears in the worklist (now living under
        // flagged/), it just no longer has an `output` stage entry.
        let req = Request::get(format!("/einmo/{session}/cases/a.foo"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let detail: CaseSummary = body_json(resp).await;
        assert!(
            detail
                .stages
                .iter()
                .all(|(name, status)| name != "output" || status.is_none())
        );
    }

    /// A reason that cannot be written is the client's mistake, said so,
    /// and the case stays where it was.
    #[tokio::test]
    async fn flag_endpoint_400s_on_a_reason_containing_the_separator() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);
        let reason = format!("see {}here", crate::format::DEFAULT_SEPARATOR);
        let req = Request::post(format!("/einmo/{session}/cases/a.foo/flag/output"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({ "reason": reason })).unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        assert!(tmp.path().join("output/a.foo.einmo").exists());
        assert!(!tmp.path().join("output/flagged/a.foo.einmo").exists());
    }

    /// The page shows result text through `visible`, in both the body
    /// panes and the diff, so a direction override or control character in
    /// a result is seen rather than rendered.
    #[test]
    fn the_review_page_makes_invisible_characters_visible() {
        assert!(REVIEW_DHTML.contains("function visible(s)"));
        assert!(REVIEW_DHTML.contains("${visible(s[1])}"));
        assert!(REVIEW_DHTML.contains("escHtml(visible(line.text))"));
        assert!(REVIEW_DHTML.contains("plan.evaluator_errors"));
        // Every request names its case as one encoded path segment.
        assert!(!REVIEW_DHTML.contains("/cases/${c.id}"));
        assert!(REVIEW_DHTML.contains("encodeURIComponent(c.id)"));
        // And an answer with no body is not parsed as JSON.
        assert!(REVIEW_DHTML.contains("await r.text()"));
        // The token a TCP server asks for comes from the address's
        // fragment and goes out on every request, the event stream
        // included (which is why that is not an EventSource).
        assert!(REVIEW_DHTML.contains("#token="));
        assert!(REVIEW_DHTML.contains("withToken("));
        assert!(!REVIEW_DHTML.contains("new EventSource"));
        // The keys the buttons name exist; kick, which acts at once, has
        // none.
        assert!(REVIEW_DHTML.contains("addEventListener('keydown'"));
        assert!(!REVIEW_DHTML.contains("k: kick"));
    }

    /// A body comes with what the reviewer needs beside it: the result's
    /// status, the checkout that produced it, and who signed each stage --
    /// in particular whether that was the computer key anyone can use.
    #[tokio::test]
    async fn a_body_comes_with_its_status_producer_and_signers() {
        let ctx = test_context();
        write_input(ctx.path(), "a.foo", "{1+1;}");
        generate_and_accept(ctx.path());
        let state = Arc::new(AppState::default());
        let session = state.create_session(ctx.path());
        let app = router(state);
        let req = Request::get(format!("/einmo/{session}/cases/a.foo/body/output"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let body: BodyResponse = serde_json::from_slice(&bytes).unwrap();
        let p = body.provenance;
        assert_eq!(p.status, "normal");
        assert!(!p.producer.is_empty());
        let roles: Vec<&str> = p.stamps.iter().map(|s| s.key.as_str()).collect();
        // The whole chain, in order: the build's and the configuration's
        // stamps first, then one per stage reached.
        assert!(
            roles.ends_with(&["stage:generated", "stage:output"]),
            "{:?}",
            p.stamps
        );
        for stamp in &p.stamps {
            assert_eq!(stamp.pubkey.len(), 64);
            assert!(!stamp.timestamp.is_empty());
            assert_eq!(stamp.suite, "ed25519-argon2id-v1");
            assert!(!stamp.post_quantum);
        }
        // `generate_and_accept` signs with the test's own passphrase or the
        // computer key; either way the flag agrees with the key itself.
        for stamp in &p.stamps {
            assert_eq!(
                stamp.computer_key,
                crate::signature::is_computer_key(&stamp.pubkey)
            );
        }
    }

    /// A flag raised on a case is listed with the case, reason included --
    /// it is the reviewer's message, and the next reader must see it.
    #[tokio::test]
    async fn a_flagged_case_is_listed_with_what_the_flag_says() {
        let ctx = test_context();
        write_input(ctx.path(), "a.foo", "{1+1;}");
        write_input(ctx.path(), "b.foo", "{2+2;}");
        generate_and_accept(ctx.path());
        let state = Arc::new(AppState::default());
        let session = state.create_session(ctx.path());
        let app = router(state);
        let req = Request::post(format!("/einmo/{session}/cases/a.foo/flag/output"))
            .header("content-type", "application/json")
            .body(Body::from(r#"{"reason":"the sum is wrong"}"#))
            .unwrap();
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );

        let req = Request::get(format!("/einmo/{session}/cases"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let cases: Vec<CaseSummary> = serde_json::from_slice(&bytes).unwrap();
        let a = cases
            .iter()
            .find(|c| c.id == "a.foo")
            .expect("a.foo still listed");
        assert_eq!(a.flags.len(), 1);
        assert_eq!(a.flags[0].stage, "output");
        assert!(
            a.flags[0].notes[0].starts_with("the sum is wrong "),
            "{:?}",
            a.flags
        );
        let b = cases.iter().find(|c| c.id == "b.foo").unwrap();
        assert!(b.flags.is_empty());
    }

    /// A case in a sub-directory, or whose name holds `#`, `?`, `%` or a
    /// space, is reached by its id percent-encoded as ONE path segment —
    /// which is how the review page asks for it.
    #[tokio::test]
    async fn a_case_is_reached_by_its_encoded_id_whatever_its_name() {
        let ctx = test_context();
        let names = [
            "sub/deep.foo",
            "h#ash.foo",
            "q?mark.foo",
            "pct%41.foo",
            "sp ace.foo",
        ];
        std::fs::create_dir_all(ctx.path().join("input/sub")).unwrap();
        for name in names {
            write_input(ctx.path(), name, "{1+1;}");
        }
        generate_and_accept(ctx.path());
        let state = Arc::new(AppState::default());
        let session = state.create_session(ctx.path());
        let app = router(state);
        for (name, encoded) in names.iter().zip([
            "sub%2Fdeep.foo",
            "h%23ash.foo",
            "q%3Fmark.foo",
            "pct%2541.foo",
            "sp%20ace.foo",
        ]) {
            let req = Request::get(format!("/einmo/{session}/cases/{encoded}/body/output"))
                .body(Body::empty())
                .unwrap();
            let resp = app.clone().oneshot(req).await.unwrap();
            assert_eq!(resp.status(), StatusCode::OK, "{name}");
        }
        // Unencoded, `%41` is the letter A: a different case, which this
        // suite does not have.
        let req = Request::get(format!("/einmo/{session}/cases/pct%41.foo/body/output"))
            .body(Body::empty())
            .unwrap();
        assert_ne!(app.oneshot(req).await.unwrap().status(), StatusCode::OK);
    }

    /// The page a passphrase is typed into is confined by its headers, and
    /// loads nothing from anywhere but itself.
    #[tokio::test]
    async fn the_review_page_is_served_confined() {
        let app = router(Arc::new(AppState::default()));
        for path in ["/", "/review/0000000000000000"] {
            let req = Request::get(path).body(Body::empty()).unwrap();
            let resp = app.clone().oneshot(req).await.unwrap();
            assert_eq!(resp.status(), StatusCode::OK, "{path}");
            let header = |name: header::HeaderName| {
                resp.headers()
                    .get(name)
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or_default()
                    .to_string()
            };
            let policy = header(header::CONTENT_SECURITY_POLICY);
            for part in [
                "default-src 'none'",
                "connect-src 'self'",
                "frame-ancestors 'none'",
                "base-uri 'none'",
                "form-action 'none'",
            ] {
                assert!(policy.contains(part), "{path}: {policy}");
            }
            assert_eq!(header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
            assert_eq!(header(header::REFERRER_POLICY), "no-referrer");
            assert_eq!(header(header::CACHE_CONTROL), "no-store");
            assert!(header(header::CONTENT_TYPE).starts_with("text/html"));
        }
        // The policy forbids loading anything from elsewhere; the page
        // must not try to.
        for needs_elsewhere in ["src=\"http", "href=\"http", "@import", "url("] {
            assert!(!REVIEW_DHTML.contains(needs_elsewhere), "{needs_elsewhere}");
        }
    }

    #[tokio::test]
    async fn flag_endpoint_404s_on_unknown_case() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::post(format!(
            "/einmo/{session}/cases/does-not-exist.foo/flag/output"
        ))
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&serde_json::json!({ "reason": "n/a" })).unwrap(),
        ))
        .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn flag_endpoint_400s_on_invalid_stage() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::post(format!("/einmo/{session}/cases/a.foo/flag/not-a-stage"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({ "reason": "n/a" })).unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn retract_endpoint_removes_the_case_and_returns_ok() {
        let tmp = seeded_suite();
        promote_output_to_checked(tmp.path());
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::post(format!("/einmo/{session}/cases/a.foo/retract/checked"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        assert!(!tmp.path().join("checked/a.foo.einmo").exists());
    }

    #[tokio::test]
    async fn retract_endpoint_404s_on_unknown_case() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::post(format!(
            "/einmo/{session}/cases/does-not-exist.foo/retract/checked"
        ))
        .body(Body::empty())
        .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn retract_endpoint_400s_on_invalid_stage() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::post(format!("/einmo/{session}/cases/a.foo/retract/not-a-stage"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    /// EIMP-01 §S.6: the un-retractable stage is `generated`, not `output`.
    /// The endpoint carries no rule of its own — it inherits the library's,
    /// which is the point of a thin surface.
    async fn retract_endpoint_400s_on_generated_stage() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::post(format!("/einmo/{session}/cases/a.foo/retract/generated"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn put_decision_then_plan_reflects_it() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "checked"}))
                    .unwrap(),
            ))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let req = Request::get(format!("/einmo/{session}/plan"))
            .body(Body::empty())
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let plan: PlanResponse = body_json(resp).await;
        assert_eq!(plan.actions.len(), 1);
        assert!(matches!(
            &plan.actions[0],
            PlannedActionResponse::Promote { id, to } if id == "a.foo" && to == "checked"
        ));

        // the case's own decision is visible too
        let req = Request::get(format!("/einmo/{session}/cases/a.foo"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        let detail: CaseSummary = body_json(resp).await;
        assert_eq!(detail.decision.as_deref(), Some("promote to checked"));
    }

    #[tokio::test]
    async fn output_to_verified_is_refused_by_server() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "verified"}))
                    .unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    /// A decision that says which bytes it is about is refused when the
    /// case is no longer those.
    #[tokio::test]
    async fn put_decision_refuses_a_case_changed_since_it_was_shown() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);
        let put = |seen: &str| {
            Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(
                        &serde_json::json!({"kind": "promote", "to": "checked", "seen": seen}),
                    )
                    .unwrap(),
                ))
                .unwrap()
        };
        let resp = app.clone().oneshot(put("0000000000000000")).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        let req = Request::get(format!("/einmo/{session}/cases"))
            .body(Body::empty())
            .unwrap();
        let cases: serde_json::Value = body_json(app.clone().oneshot(req).await.unwrap()).await;
        assert!(cases[0]["decision"].is_null(), "{cases}");
        let seen = cases[0]["content"].as_str().unwrap().to_string();
        let resp = app.oneshot(put(&seen)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn put_decision_replaces_not_stacks() {
        let tmp = seeded_suite();
        // Both decisions need a real adjacent source; recording the first
        // decision does not execute an output-to-checked promotion.
        promote_output_to_checked(tmp.path());
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        for to in ["checked", "verified"] {
            let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": to})).unwrap(),
                ))
                .unwrap();
            let resp = app.clone().oneshot(req).await.unwrap();
            assert_eq!(resp.status(), StatusCode::OK);
        }

        let req = Request::get(format!("/einmo/{session}/plan"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        let plan: PlanResponse = body_json(resp).await;
        assert_eq!(plan.actions.len(), 1, "replace-not-stack: still one action");
        assert!(
            matches!(
                &plan.actions[0],
                PlannedActionResponse::Promote { id, to }
                    if id == "a.foo" && to == "verified"
            ),
            "the surviving action must be the replacement decision"
        );
    }

    #[tokio::test]
    async fn put_decision_400s_on_invalid_kind() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "not-a-kind"})).unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        // axum's Json<T> extractor rejects a deserialize failure with its
        // own default (422 Unprocessable Entity), before ApiError/handler
        // code ever runs — unlike Path<EinmoId>, whose custom Deserialize
        // error axum's Path rejection maps to 400 (malformed_id_400s test).
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn delete_decision_clears_it() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "skip"})).unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap();

        let req = Request::delete(format!("/einmo/{session}/cases/a.foo/decision"))
            .body(Body::empty())
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let req = Request::get(format!("/einmo/{session}/cases/a.foo"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        let detail: CaseSummary = body_json(resp).await;
        assert_eq!(detail.decision, None);
    }

    #[tokio::test]
    async fn delete_decision_is_a_no_op_when_already_undecided() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        // no PUT first — a.foo starts undecided
        let req = Request::delete(format!("/einmo/{session}/cases/a.foo/decision"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn put_decision_after_delete_starts_a_fresh_decision() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "checked"}))
                    .unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap();

        let req = Request::delete(format!("/einmo/{session}/cases/a.foo/decision"))
            .body(Body::empty())
            .unwrap();
        app.clone().oneshot(req).await.unwrap();

        // revisit: back in with a different decision
        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "skip"})).unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap();

        let req = Request::get(format!("/einmo/{session}/cases/a.foo"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        let detail: CaseSummary = body_json(resp).await;
        assert_eq!(detail.decision.as_deref(), Some("skip"));
    }

    #[tokio::test]
    async fn execute_without_confirm_refuses_a_pending_promotion() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "checked"}))
                    .unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap();

        // a syntactically valid body, but the wrong (or absent) confirm
        // token — this exercises put_execute's own gate, not axum's
        // required-field extractor rejection (a missing "confirm" key
        // entirely is itself a 422 at the Json<ExecuteRequest> extractor,
        // covered implicitly since confirm has no #[serde(default)]).
        let req = Request::post(format!("/einmo/{session}/execute"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"confirm": ""})).unwrap(),
            ))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

        assert!(!tmp.path().join("checked/a.foo.einmo").exists());
    }

    #[test]
    fn execute_request_debug_never_renders_the_raw_passphrase() {
        let req = ExecuteRequest {
            confirm: "PROMOTE".to_string(),
            passphrase: Some("very-secret-value".to_string()),
            plan: None,
        };
        let rendered = format!("{req:?}");
        assert!(
            !rendered.contains("very-secret-value"),
            "Debug output must never contain the raw passphrase: {rendered}"
        );
        assert!(rendered.contains("<redacted>"));
        assert!(
            rendered.contains("PROMOTE"),
            "non-secret fields still render"
        );
    }

    #[tokio::test]
    async fn execute_with_confirm_promotes_to_checked() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "checked"}))
                    .unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap();

        let req = Request::post(format!("/einmo/{session}/execute"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"confirm": "PROMOTE"})).unwrap(),
            ))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let report: ExecuteResponse = body_json(resp).await;
        assert_eq!(report.executed.len(), 1);

        assert!(tmp.path().join("checked/a.foo.einmo").exists());

        // the executed decision is no longer pending
        let req = Request::get(format!("/einmo/{session}/plan"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        let plan: PlanResponse = body_json(resp).await;
        assert!(plan.actions.is_empty());
    }

    #[tokio::test]
    async fn execute_promote_to_verified_needs_a_passphrase() {
        let tmp = seeded_suite();
        promote_output_to_checked(tmp.path());
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "verified"}))
                    .unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap();

        // no passphrase: refused, nothing written
        let plan = shown_plan(&app, session, None).await;
        let req = Request::post(format!("/einmo/{session}/execute"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"confirm": "PROMOTE", "plan": plan}))
                    .unwrap(),
            ))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        assert!(!tmp.path().join("verified/a.foo.einmo").exists());

        // with a passphrase: succeeds
        let plan = shown_plan(&app, session, None).await;
        let req = Request::post(format!("/einmo/{session}/execute"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(
                    &serde_json::json!({"confirm": "PROMOTE", "plan": plan, "passphrase": "s3cr3t"}),
                )
                .unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(tmp.path().join("verified/a.foo.einmo").exists());

        // The review server says what `einmo promote` says about a short
        // passphrase — and never echoes it.
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let body: ExecuteResponse = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body.warnings.len(), 1, "{:?}", body.warnings);
        assert!(!body.warnings[0].contains("s3cr3t"));
        assert_eq!(
            Some(&body.warnings[0]),
            crate::config::passphrase_guessability("s3cr3t").as_ref()
        );
    }

    /// The page takes the verified passphrase once. A typo derives another
    /// key and signs all the same; where the suite names its reviewers, the
    /// response says the key is not one of them.
    #[tokio::test]
    async fn execute_says_when_the_verified_key_is_not_a_named_reviewers() {
        let tmp = seeded_suite();
        promote_output_to_checked(tmp.path());
        let reviewer =
            crate::signature::StageKeypair::derive("a long reviewer passphrase 1").pubkey_hex();
        std::fs::write(
            tmp.path().join("einmo.toml"),
            format!("[signing]\nreviewer_key_prefix = \"{}\"\n", &reviewer[..16]),
        )
        .unwrap();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);
        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "verified"}))
                    .unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap();
        let plan = shown_plan(&app, session, None).await;
        let typo = "a long reviewer passphrase 2";
        let req = Request::post(format!("/einmo/{session}/execute"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(
                    &serde_json::json!({"confirm": "PROMOTE", "plan": plan, "passphrase": typo}),
                )
                .unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body: ExecuteResponse = body_json(resp).await;
        let said = body.warnings.join("\n");
        assert!(said.contains("not one the suite names"), "{said}");
        assert!(!said.contains(typo), "never echo the passphrase");
    }

    /// `[signing] verified_source = "interactive"` (`EIMP-02` §S.3): the
    /// server has no prompt of its own, so a verified passphrase arriving in
    /// a request body is refused and nothing is written. The reviewer makes
    /// the promotion from a terminal instead.
    #[tokio::test]
    async fn execute_refuses_a_request_passphrase_when_verified_is_interactive_only() {
        let tmp = seeded_suite();
        promote_output_to_checked(tmp.path());
        std::fs::write(
            tmp.path().join("einmo.toml"),
            "[signing]\nverified_source = \"interactive\"\n",
        )
        .unwrap();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "verified"}))
                    .unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap();

        let req = Request::post(format!("/einmo/{session}/execute"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(
                    &serde_json::json!({"confirm": "PROMOTE", "passphrase": "s3cr3t"}),
                )
                .unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("verified_source"), "{text}");
        assert!(
            !text.contains("s3cr3t"),
            "never echoes the passphrase: {text}"
        );
        assert!(!tmp.path().join("verified/a.foo.einmo").exists());
    }

    #[tokio::test]
    async fn execute_response_surfaces_non_human_for_a_computer_key_verified_promotion() {
        // An explicit EMPTY passphrase is the well-known computer key
        // (distinct from omitting `passphrase` entirely, which is refused
        // above) -- promoting to verified with it must be flagged
        // `non_human: true` in the HTTP response, the same signal
        // `einmo promote`'s own CLI warning already surfaces (`cli.rs`).
        let tmp = seeded_suite();
        promote_output_to_checked(tmp.path());
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "verified"}))
                    .unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap();

        let plan = shown_plan(&app, session, None).await;
        let req = Request::post(format!("/einmo/{session}/execute"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(
                    &serde_json::json!({"confirm": "PROMOTE", "plan": plan, "passphrase": ""}),
                )
                .unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let report: ExecuteResponse = body_json(resp).await;
        assert_eq!(report.executed.len(), 1);
        assert!(
            report.executed[0].non_human,
            "an empty-passphrase verified promotion must report non_human: true, \
             not silently look identical to a genuine human attestation"
        );
    }

    /// (`EIMP-91` prototype.) With `[signing] also_stamp_suite` set, a
    /// promotion made through a review session carries the post-quantum
    /// stamp too, and the response says so.
    #[tokio::test]
    async fn a_session_promotion_adds_the_post_quantum_stamp_when_configured() {
        let tmp = seeded_suite();
        std::fs::write(
            tmp.path().join("einmo.toml"),
            "[signing]\nalso_stamp_suite = \"mldsa65-ed25519-sha512-argon2id-v1\"\n",
        )
        .unwrap();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "checked"}))
                    .unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap();
        let req = Request::post(format!("/einmo/{session}/execute"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"confirm": "PROMOTE"})).unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let report: ExecuteResponse = body_json(resp).await;
        assert_eq!(report.executed.len(), 1);
        assert!(
            report.executed[0]
                .detail
                .contains("with a post-quantum stamp"),
            "{}",
            report.executed[0].detail
        );

        let file =
            crate::EinmoFile::from_file(&tmp.path().join("checked").join("a.foo.einmo")).unwrap();
        let checked: Vec<_> = file
            .stamps()
            .entries()
            .iter()
            .filter(|stamp| stamp.key() == "stage:checked")
            .map(|stamp| stamp.suite())
            .collect();
        assert_eq!(
            checked,
            [
                crate::SignatureSuite::Ed25519Argon2idV1,
                crate::SignatureSuite::MlDsa65Ed25519Argon2idV1
            ]
        );
    }

    /// The plan a reviewer confirms is the plan they were shown. A
    /// decision added after the plan was displayed (by anything that can
    /// reach the server) is not signed under their passphrase: the whole
    /// execution is refused, and so is one that names no plan at all.
    #[tokio::test]
    async fn execute_applies_the_plan_that_was_shown_or_nothing() {
        let tmp = test_context();
        write_input(tmp.path(), "a.foo", "{1+1;}");
        write_input(tmp.path(), "b.foo", "{2+2;}");
        generate_and_accept(tmp.path());
        promote_output_to_checked(tmp.path());
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);
        let decide = |id: &str| {
            Request::put(format!("/einmo/{session}/cases/{id}/decision"))
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "verified"}))
                        .unwrap(),
                ))
                .unwrap()
        };
        let execute = |body: serde_json::Value| {
            Request::post(format!("/einmo/{session}/execute"))
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&body).unwrap()))
                .unwrap()
        };
        app.clone().oneshot(decide("a.foo")).await.unwrap();
        let shown = shown_plan(&app, session, None).await;

        // Naming no plan: refused.
        let resp = app
            .clone()
            .oneshot(execute(
                serde_json::json!({"confirm": "PROMOTE", "passphrase": "s3cr3t"}),
            ))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        assert!(!tmp.path().join("verified/a.foo.einmo").exists());

        // A second decision arrives after the plan was shown.
        app.clone().oneshot(decide("b.foo")).await.unwrap();
        let resp = app
            .clone()
            .oneshot(execute(serde_json::json!(
                {"confirm": "PROMOTE", "passphrase": "s3cr3t", "plan": shown}
            )))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        let body: serde_json::Value = body_json(resp).await;
        assert!(
            body["error"]
                .as_str()
                .unwrap()
                .contains("not the one that was shown"),
            "{body}"
        );
        assert!(!tmp.path().join("verified/a.foo.einmo").exists());
        assert!(!tmp.path().join("verified/b.foo.einmo").exists());

        // The plan as it now stands, named: applied.
        let now = shown_plan(&app, session, None).await;
        assert_ne!(now, shown);
        let resp = app
            .oneshot(execute(serde_json::json!(
                {"confirm": "PROMOTE", "passphrase": "s3cr3t", "plan": now}
            )))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(tmp.path().join("verified/a.foo.einmo").exists());
    }

    #[tokio::test]
    async fn invalid_stage_400s() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::get(format!("/einmo/{session}/cases/a.foo/body/not-a-stage"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    /// End-to-end over a real unix-domain socket: bind, request via
    /// `hyperlocal`'s client extension, confirm the response, then trigger
    /// shutdown and confirm both the socket and (in the binary's own
    /// wiring, not exercised here) session file are gone.
    #[tokio::test]
    async fn serve_uds_end_to_end_and_cleans_up_on_shutdown() {
        use hyperlocal::{UnixClientExt, Uri};

        let tmp = seeded_suite();
        let socket_dir = tempfile::tempdir().unwrap();
        let socket_path = socket_dir.path().join("test.sock");

        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
        let shutdown = async move {
            let _ = shutdown_rx.await;
        };
        let socket_path_for_serve = socket_path.clone();
        let serve_handle =
            tokio::spawn(async move { serve_uds(app, &socket_path_for_serve, shutdown).await });

        // Give the accept loop a moment to bind.
        for _ in 0..50 {
            if socket_path.exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(socket_path.exists(), "socket was never bound");

        let client: hyper_util::client::legacy::Client<_, axum::body::Body> =
            hyper_util::client::legacy::Client::unix();
        let uri: hyper::Uri = Uri::new(&socket_path, &format!("/einmo/{session}/cases")).into();
        let resp = client.get(uri).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // Owner only: the socket takes the reviewer's decisions and
        // carries their passphrase.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&socket_path)
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "{mode:o}");
        }

        shutdown_tx.send(()).unwrap();
        serve_handle.await.unwrap().unwrap();
        assert!(!socket_path.exists(), "socket must be removed on shutdown");
    }

    /// A second bind attempt on a socket a live server still holds must be
    /// refused, not silently steal the path out from under it.
    #[tokio::test]
    async fn serve_uds_refuses_a_live_socket() {
        let tmp = seeded_suite();
        let socket_dir = tempfile::tempdir().unwrap();
        let socket_path = socket_dir.path().join("test.sock");

        let state = Arc::new(AppState::default());
        state.create_session(tmp.path());
        let app1 = router(state.clone());
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
        let shutdown = async move {
            let _ = shutdown_rx.await;
        };
        let socket_path_for_serve = socket_path.clone();
        let serve_handle =
            tokio::spawn(async move { serve_uds(app1, &socket_path_for_serve, shutdown).await });

        for _ in 0..50 {
            if socket_path.exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }

        let app2 = router(state);
        let never = std::future::pending();
        let second = serve_uds(app2, &socket_path, never).await;
        assert!(second.is_err(), "a live socket must refuse a second bind");

        shutdown_tx.send(()).unwrap();
        serve_handle.await.unwrap().unwrap();
    }

    /// A stale socket file (no listener behind it) must be cleaned up and
    /// rebound, not treated as permanently occupied.
    #[tokio::test]
    async fn serve_uds_rebinds_a_stale_socket_file() {
        let tmp = seeded_suite();
        let socket_dir = tempfile::tempdir().unwrap();
        let socket_path = socket_dir.path().join("test.sock");
        // A plain file at the socket path, with nothing listening on it.
        std::fs::write(&socket_path, b"").unwrap();
        assert!(socket_path.exists());

        let state = Arc::new(AppState::default());
        state.create_session(tmp.path());
        let app = router(state);
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
        let shutdown = async move {
            let _ = shutdown_rx.await;
        };
        let socket_path_for_serve = socket_path.clone();
        let serve_handle =
            tokio::spawn(async move { serve_uds(app, &socket_path_for_serve, shutdown).await });

        for _ in 0..50 {
            if socket_path.exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(
            socket_path.exists(),
            "the stale file must be rebound, not left alone"
        );

        shutdown_tx.send(()).unwrap();
        let result = serve_handle.await.unwrap();
        assert!(result.is_ok(), "rebinding a stale socket must succeed");
    }

    // --- claim endpoint (EIMP-1 §S.5/§S.7) ---------------------------------

    /// The plan names promotions decided without the case ever being served,
    /// and stops naming one once its body has been fetched.
    #[tokio::test]
    async fn plan_names_promotions_whose_case_was_never_opened() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "checked"}))
                    .unwrap(),
            ))
            .unwrap();
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );

        let plan_req = || {
            Request::get(format!("/einmo/{session}/plan"))
                .body(Body::empty())
                .unwrap()
        };
        let plan: PlanResponse = body_json(app.clone().oneshot(plan_req()).await.unwrap()).await;
        assert_eq!(plan.actions.len(), 1);
        assert_eq!(plan.unopened, ["a.foo"]);
        // (`EIMP-22` prototype.) The same, as the coverage view: one case,
        // new at checked, not opened.
        let [coverage] = &plan.coverage[..] else {
            panic!("{:?}", plan.coverage);
        };
        assert_eq!(
            (
                coverage.to.as_str(),
                coverage.total,
                coverage.changed,
                coverage.never_opened
            ),
            ("checked", 1, 1, 1)
        );
        assert_eq!(coverage.changed_never_opened, ["a.foo"]);
        assert!(
            coverage
                .summary
                .contains("(1 of them NEW, CHANGED, OR SIGNED THERE BY NO NAMED KEY)"),
            "{}",
            coverage.summary
        );

        let req = Request::get(format!("/einmo/{session}/cases/a.foo/body/output"))
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
        let plan: PlanResponse = body_json(app.oneshot(plan_req()).await.unwrap()).await;
        assert!(plan.unopened.is_empty(), "{:?}", plan.unopened);
        assert_eq!(plan.coverage[0].never_opened, 0);
        assert!(plan.coverage[0].changed_never_opened.is_empty());
    }

    /// The plan names a pending promotion whose result records an
    /// evaluator error, so the page can tell the signer.
    #[tokio::test]
    async fn plan_names_promotions_of_results_that_record_an_evaluator_error() {
        struct Refusing;
        impl crate::einmo_suite::Evaluator for Refusing {
            fn evaluate(&self, source: &str) -> std::result::Result<Vec<String>, String> {
                if source.contains("bad") {
                    Err("cannot parse".to_string())
                } else {
                    Ok(vec![source.to_string()])
                }
            }
        }
        let ctx = test_context();
        write_input(ctx.path(), "a.foo", "bad input");
        write_input(ctx.path(), "b.foo", "fine");
        let config =
            crate::config::TestConfig::new(ctx.path(), crate::einmo_suite::ValidationLevel::Output);
        crate::einmo_suite::EinmoTestRunner::new(config.clone())
            .evaluate_all(&Refusing)
            .unwrap();
        crate::suite::EinmoSuite::scan(crate::storage::EinmoDirectory::new(config), None)
            .unwrap()
            .promote(
                Stage::Generated,
                Stage::Output,
                &crate::config::KeySource::from_passphrase(""),
                None,
                None,
            )
            .unwrap();

        let state = Arc::new(AppState::default());
        let session = state.create_session(ctx.path());
        let app = router(state);
        for id in ["a.foo", "b.foo"] {
            let req = Request::put(format!("/einmo/{session}/cases/{id}/decision"))
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "checked"}))
                        .unwrap(),
                ))
                .unwrap();
            assert_eq!(
                app.clone().oneshot(req).await.unwrap().status(),
                StatusCode::OK
            );
        }
        let req = Request::get(format!("/einmo/{session}/plan"))
            .body(Body::empty())
            .unwrap();
        let plan: PlanResponse = body_json(app.oneshot(req).await.unwrap()).await;
        assert_eq!(plan.actions.len(), 2);
        assert_eq!(
            plan.evaluator_errors,
            [EvaluatorErrorResponse {
                id: "a.foo".to_string(),
                status: "input-error".to_string(),
            }]
        );
    }

    #[tokio::test]
    async fn claim_endpoint_surfaces_in_plan() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::post(format!("/einmo/{session}/cases/a.foo/claim"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({})).unwrap(),
            ))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let req = Request::get(format!("/einmo/{session}/plan"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        let plan: PlanResponse = body_json(resp).await;
        assert!(plan.actions.is_empty(), "claiming alone decides nothing");
        assert_eq!(
            plan.claims.len(),
            1,
            "the claim must surface in PlanResponse.claims"
        );
        assert_eq!(plan.claims[0].id, "a.foo");
        assert!(plan.claims[0].remaining_secs > 0);
    }

    #[tokio::test]
    async fn claim_endpoint_404s_on_unknown_case() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let req = Request::post(format!("/einmo/{session}/cases/does-not-exist.foo/claim"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({})).unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        // claim() is unconditional on the library side (no existence check --
        // a claim is advisory metadata keyed by EinmoId, not a lookup into
        // items()), so this is NOT expected to 404 today; documented here so
        // a future change to that behavior is a deliberate, tested decision
        // rather than a silent regression either way.
        assert_eq!(resp.status(), StatusCode::OK);
    }

    // --- SSE events (EIMP-1 §S.7) -------------------------------------------

    /// Subscribing then deciding must push exactly the `decision-made` event
    /// the decide caused, over the real streaming `Sse` body (not a
    /// buffered response) — proves the broadcast wiring end to end, not just
    /// that the endpoint returns 200.
    /// The page asks for `?differing=true` when opened that way; the
    /// server took no query and sent every case.
    #[tokio::test]
    async fn the_case_list_can_be_only_what_differs() {
        let ctx = test_context();
        write_input(ctx.path(), "a.foo", "{1+1;}");
        write_input(ctx.path(), "b.foo", "{2+2;}");
        generate_and_accept(ctx.path());
        promote_output_to_checked(ctx.path());
        // `b.foo` changes at output; `a.foo` is the same at both.
        write_input(ctx.path(), "b.foo", "{3+3;}");
        generate_and_accept(ctx.path());
        let state = Arc::new(AppState::default());
        let session = state.create_session(ctx.path());
        let app = router(state);
        let list = |query: &'static str| {
            let req = Request::get(format!("/einmo/{session}/cases{query}"))
                .body(Body::empty())
                .unwrap();
            app.clone().oneshot(req)
        };
        let all: Vec<CaseSummary> = body_json(list("").await.unwrap()).await;
        let differing: Vec<&str> = all
            .iter()
            .filter(|case| case.differing)
            .map(|case| case.id.as_str())
            .collect();
        assert_eq!(all.len(), 2);
        assert!(!differing.is_empty() && differing.len() < 2, "{all:?}");
        let only: Vec<CaseSummary> = body_json(list("?differing=true").await.unwrap()).await;
        assert_eq!(
            only.iter().map(|case| case.id.as_str()).collect::<Vec<_>>(),
            differing
        );
        let explicit: Vec<CaseSummary> = body_json(list("?differing=false").await.unwrap()).await;
        assert_eq!(explicit.len(), 2);
    }

    /// A server shutting down waits for its connections; an event stream
    /// must be ended for it, or one open browser tab keeps the server
    /// alive for ever.
    #[tokio::test]
    async fn closing_event_streams_ends_them() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state.clone());
        let req = Request::get(format!("/einmo/{session}/events"))
            .body(Body::empty())
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        let mut stream = resp.into_body().into_data_stream();
        state.close_event_streams();
        let ended = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while let Some(chunk) = stream.next().await {
                let _ = chunk;
            }
        })
        .await;
        assert!(ended.is_ok(), "the event stream was still open");
        // A stream opened afterwards works: the session is not gone.
        let req = Request::get(format!("/einmo/{session}/events"))
            .body(Body::empty())
            .unwrap();
        assert_eq!(app.oneshot(req).await.unwrap().status(), StatusCode::OK);
    }

    /// A served review can be picked up after the server died: its
    /// journal has a name, and a new session continues it.
    #[tokio::test]
    async fn a_session_can_continue_another_servers_journal() {
        let tmp = seeded_suite();
        let journal = {
            let state = Arc::new(AppState::default());
            let session = state.create_session(tmp.path());
            let app = router(state.clone());
            let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"kind":"promote","to":"checked"}"#))
                .unwrap();
            assert_eq!(app.oneshot(req).await.unwrap().status(), StatusCode::OK);
            state.journal_of(session).unwrap()
            // Dropped with the decision pending: the server died.
        };
        let state = Arc::new(AppState::default());
        let session = state.create_session_resuming(tmp.path(), &journal).unwrap();
        assert_eq!(state.journal_of(session).as_deref(), Some(journal.as_str()));
        let req = Request::get(format!("/einmo/{session}/plan"))
            .body(Body::empty())
            .unwrap();
        let plan: PlanResponse = body_json(router(state).oneshot(req).await.unwrap()).await;
        assert_eq!(plan.actions.len(), 1, "{plan:?}");
    }

    #[tokio::test]
    async fn events_stream_reports_a_decision_made_event() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let events_req = Request::get(format!("/einmo/{session}/events"))
            .body(Body::empty())
            .unwrap();
        let events_resp = app.clone().oneshot(events_req).await.unwrap();
        assert_eq!(events_resp.status(), StatusCode::OK);
        let mut stream = events_resp.into_body().into_data_stream();

        let decide_req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "skip"})).unwrap(),
            ))
            .unwrap();
        let decide_resp = app.oneshot(decide_req).await.unwrap();
        assert_eq!(decide_resp.status(), StatusCode::OK);

        let chunk = tokio::time::timeout(std::time::Duration::from_secs(5), stream.next())
            .await
            .expect("timed out waiting for the SSE event")
            .expect("stream ended before any event arrived")
            .unwrap();
        let text = String::from_utf8(chunk.to_vec()).unwrap();
        assert!(text.contains("event: decision-made"), "{text}");
        assert!(text.contains("a.foo"), "{text}");
    }

    #[tokio::test]
    async fn events_endpoint_404s_on_unknown_session() {
        let state = Arc::new(AppState::default());
        let app = router(state);
        let req = Request::get("/einmo/deadbeefdeadbeef/events")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    // --- TCP + bearer token (EIMP-1 §S.7) -----------------------------------

    #[tokio::test]
    async fn router_tcp_rejects_missing_bearer_token() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router_tcp(state, "s3cr3t-token".to_string(), false);

        let req = Request::get(format!("/einmo/{session}/cases"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    /// A browser cannot send a bearer token with the address a person
    /// opens, so the page itself -- fixed text, nothing of the suite -- is
    /// served without one. Nothing else is.
    #[tokio::test]
    async fn router_tcp_serves_only_the_page_itself_without_a_token() {
        let ctx = test_context();
        write_input(ctx.path(), "a.foo", "{1+1;}");
        generate_and_accept(ctx.path());
        let state = Arc::new(AppState::default());
        let session = state.create_session(ctx.path());
        let app = router_tcp(state, "s3cr3t-token".to_string(), false);
        for path in ["/".to_string(), format!("/review/{session}")] {
            let req = Request::get(&path).body(Body::empty()).unwrap();
            let resp = app.clone().oneshot(req).await.unwrap();
            assert_eq!(resp.status(), StatusCode::OK, "{path}");
        }
        for path in [
            format!("/einmo/{session}/cases"),
            format!("/einmo/{session}/cases/a.foo/body/output"),
            format!("/einmo/{session}/plan"),
            format!("/einmo/{session}/events"),
            format!("/review/{session}/cases"),
        ] {
            let req = Request::get(&path).body(Body::empty()).unwrap();
            let resp = app.clone().oneshot(req).await.unwrap();
            assert_ne!(resp.status(), StatusCode::OK, "{path}");
        }
        // And the page is only ever read: nothing can be sent to it.
        let req = Request::post("/").body(Body::empty()).unwrap();
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        let req = Request::post("/einmo/sessions")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.oneshot(req).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn router_tcp_rejects_wrong_bearer_token() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router_tcp(state, "s3cr3t-token".to_string(), false);

        let req = Request::get(format!("/einmo/{session}/cases"))
            .header("authorization", "Bearer wrong-token")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn router_tcp_accepts_the_correct_bearer_token() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router_tcp(state, "s3cr3t-token".to_string(), false);

        let req = Request::get(format!("/einmo/{session}/cases"))
            .header("authorization", "Bearer s3cr3t-token")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    /// The passphrase-in-body risk `EIMP-2` flagged and `EIMP-1` §S.7
    /// restates: over TCP, by default, `execute` refuses any request
    /// carrying a non-null `passphrase`, even with a valid bearer token —
    /// authorization and transport-confidentiality are orthogonal, and a
    /// valid token does not make plaintext-over-TCP any less plaintext.
    #[tokio::test]
    async fn router_tcp_refuses_execute_with_a_passphrase_by_default() {
        let tmp = seeded_suite();
        promote_output_to_checked(tmp.path());
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router_tcp(state, "s3cr3t-token".to_string(), false);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("authorization", "Bearer s3cr3t-token")
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "verified"}))
                    .unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap();

        let req = Request::post(format!("/einmo/{session}/execute"))
            .header("authorization", "Bearer s3cr3t-token")
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(
                    &serde_json::json!({"confirm": "PROMOTE", "passphrase": "s3cr3t"}),
                )
                .unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
        assert!(!tmp.path().join("verified/a.foo.einmo").exists());
    }

    /// A passphrase-less `execute` (e.g. a `checked`-only promotion, which
    /// always uses the computer key) is never blocked by the TCP guard —
    /// the refusal above is specifically about the plaintext passphrase
    /// field, not about `execute` over TCP in general.
    #[tokio::test]
    async fn router_tcp_allows_execute_without_a_passphrase() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router_tcp(state, "s3cr3t-token".to_string(), false);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("authorization", "Bearer s3cr3t-token")
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "checked"}))
                    .unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap();

        let req = Request::post(format!("/einmo/{session}/execute"))
            .header("authorization", "Bearer s3cr3t-token")
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"confirm": "PROMOTE"})).unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(tmp.path().join("checked/a.foo.einmo").exists());
    }

    // ---- tests added for mutants that survived (2026-12-28) ----

    /// The passphrase refusal is about `execute` and nothing else: another
    /// POST whose body happens to carry a field of that name goes through.
    #[tokio::test]
    async fn router_tcp_inspects_only_execute_for_a_passphrase() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router_tcp(state, "s3cr3t-token".to_string(), false);
        let req = Request::post(format!("/einmo/{session}/cases/a.foo/claim"))
            .header("authorization", "Bearer s3cr3t-token")
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"passphrase": "not for execute"})).unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_ne!(resp.status(), StatusCode::FORBIDDEN);
        assert!(resp.status().is_success(), "{}", resp.status());
    }

    /// An `execute` body of ordinary size — here 8 KiB — is read and
    /// passed on; only one past the 1 MiB limit is refused as unreadable.
    #[tokio::test]
    async fn router_tcp_reads_an_execute_body_up_to_its_limit() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router_tcp(state, "s3cr3t-token".to_string(), false);
        let execute = |padding: usize| {
            Request::post(format!("/einmo/{session}/execute"))
                .header("authorization", "Bearer s3cr3t-token")
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    "{{\"confirm\": \"PROMOTE\"{}}}",
                    " ".repeat(padding)
                )))
                .unwrap()
        };
        let resp = app.clone().oneshot(execute(8 * 1024)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let resp = app.oneshot(execute(1024 * 1024 + 1)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    /// The explicit, separate opt-in lifts the refusal — on the caller's own
    /// informed judgment, never implied merely by requesting TCP.
    #[tokio::test]
    async fn router_tcp_allows_execute_with_a_passphrase_when_explicitly_opted_in() {
        let tmp = seeded_suite();
        promote_output_to_checked(tmp.path());
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router_tcp(state, "s3cr3t-token".to_string(), true);

        let req = Request::put(format!("/einmo/{session}/cases/a.foo/decision"))
            .header("authorization", "Bearer s3cr3t-token")
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({"kind": "promote", "to": "verified"}))
                    .unwrap(),
            ))
            .unwrap();
        app.clone().oneshot(req).await.unwrap();

        let plan = shown_plan(&app, session, Some("s3cr3t-token")).await;
        let req = Request::post(format!("/einmo/{session}/execute"))
            .header("authorization", "Bearer s3cr3t-token")
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(
                    &serde_json::json!({"confirm": "PROMOTE", "plan": plan, "passphrase": "s3cr3t"}),
                )
                .unwrap(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(tmp.path().join("verified/a.foo.einmo").exists());
    }

    #[tokio::test]
    async fn serve_tcp_refuses_a_non_loopback_address() {
        let state = Arc::new(AppState::default());
        let app = router(state);
        let addr: std::net::SocketAddr = "0.0.0.0:0".parse().unwrap();
        let never = std::future::pending();
        let result = serve_tcp(app, addr, never).await;
        assert!(result.is_err(), "a non-loopback bind must be refused");
    }

    /// The page runs its own script and nothing else: the policy names
    /// that script by hash, and the page has no second script and no
    /// inline handler for the policy to silently disable.
    #[test]
    fn the_review_page_policy_runs_only_the_pages_own_script() {
        let policy = review_page_headers()
            .iter()
            .find(|(name, _)| *name == header::CONTENT_SECURITY_POLICY)
            .map(|(_, value)| *value)
            .unwrap();
        let script = policy
            .split(';')
            .map(str::trim)
            .find(|part| part.starts_with("script-src"))
            .unwrap();
        assert_eq!(
            script,
            format!("script-src 'sha256-{}'", review_page_script_hash())
        );
        assert!(!script.contains("unsafe"), "{script}");
        assert_eq!(REVIEW_DHTML.matches("<script").count(), 1);
        // No ` onclick="…"`-style attribute anywhere in the markup.
        let handler = REVIEW_DHTML
            .split_whitespace()
            .find(|word| word.starts_with("on") && word.contains("=\""));
        assert_eq!(handler, None);
        assert!(!REVIEW_DHTML.contains("javascript:"));
    }

    /// Asked for port 0, the listener can say which port it was given: the
    /// address printed for a person to open must be one that answers.
    #[tokio::test]
    async fn bind_tcp_reports_the_port_it_was_given() {
        let listener = bind_tcp("127.0.0.1:0".parse().unwrap()).await.unwrap();
        assert_ne!(listener.local_addr().unwrap().port(), 0);
        assert!(bind_tcp("0.0.0.0:0".parse().unwrap()).await.is_err());
    }

    /// End-to-end over a real TCP loopback socket, mirroring
    /// `serve_uds_end_to_end_and_cleans_up_on_shutdown`'s harness shape:
    /// bind on an OS-assigned port (`:0`), request with a plain HTTP client,
    /// confirm both the bearer-token gate and a normal response.
    #[tokio::test]
    async fn serve_tcp_end_to_end_enforces_the_bearer_token() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router_tcp(state, "s3cr3t-token".to_string(), false);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
        let shutdown = async move {
            let _ = shutdown_rx.await;
        };
        let serve_handle = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(shutdown)
                .await
        });

        let client: hyper_util::client::legacy::Client<_, axum::body::Body> =
            hyper_util::client::legacy::Client::builder(hyper_util::rt::TokioExecutor::new())
                .build_http();

        let uri: hyper::Uri = format!("http://{addr}/einmo/{session}/cases")
            .parse()
            .unwrap();
        let unauthorized = client.get(uri.clone()).await.unwrap();
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);

        let req = hyper::Request::builder()
            .uri(uri)
            .header("authorization", "Bearer s3cr3t-token")
            .body(axum::body::Body::empty())
            .unwrap();
        let authorized = client.request(req).await.unwrap();
        assert_eq!(authorized.status(), StatusCode::OK);

        shutdown_tx.send(()).unwrap();
        serve_handle.await.unwrap().unwrap();
    }

    // --- private socket path (EIMP-1 §S.7a) --------------------------------

    /// Serializes every test that touches the process-global
    /// `EINMO_REVIEW_PRIVATE_DIR`, mirroring `journal.rs`'s own `ENV_LOCK`
    /// discipline — without this, two tests setting/restoring the same env
    /// var while `cargo test`'s default parallel runner interleaves them
    /// would race (one test's `private_socket_path()` call could resolve
    /// under the OTHER test's base dir mid-flight).
    static PRIVATE_SOCKET_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[tokio::test]
    async fn private_socket_path_is_hardened_and_unique() {
        use std::os::unix::fs::PermissionsExt;

        let _guard = PRIVATE_SOCKET_ENV_LOCK.lock().unwrap();
        let base_dir = tempfile::tempdir().unwrap();
        // SAFETY: serialized by PRIVATE_SOCKET_ENV_LOCK above.
        unsafe {
            std::env::set_var(PRIVATE_SOCKET_BASE_ENV, base_dir.path());
        }

        let first = private_socket_path().unwrap();
        let second = private_socket_path().unwrap();
        assert_ne!(first, second, "each call mints a fresh, unpredictable path");
        assert!(first.starts_with(base_dir.path()));

        let dir = first.parent().unwrap();
        let mode = std::fs::metadata(dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "the containing directory must be mode 0700");

        // The BASE dir must be hardened too, not just the per-session leaf
        // -- under a real umask (e.g. 022) a bare `create_dir_all` would
        // leave it world-readable/executable, letting any local user list
        // it and see every "unpredictable" session directory's name.
        let base_mode = std::fs::metadata(base_dir.path())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(base_mode, 0o700, "the base directory must be mode 0700 too");

        // SAFETY: cleanup for this test's own override, same scope as above.
        unsafe {
            std::env::remove_var(PRIVATE_SOCKET_BASE_ENV);
        }
    }

    /// A private socket path is only ever a *reservation* — [`serve_uds`]
    /// binds it exactly like any other socket path, proving the two halves
    /// of `EIMP-1` §S.7a's design (mint the path; bind it) actually compose.
    #[tokio::test]
    async fn private_socket_path_can_be_served_over() {
        let _guard = PRIVATE_SOCKET_ENV_LOCK.lock().unwrap();
        let base_dir = tempfile::tempdir().unwrap();
        // SAFETY: serialized by PRIVATE_SOCKET_ENV_LOCK above.
        unsafe {
            std::env::set_var(PRIVATE_SOCKET_BASE_ENV, base_dir.path());
        }
        let socket_path = private_socket_path().unwrap();
        // SAFETY: serialized by PRIVATE_SOCKET_ENV_LOCK above.
        unsafe {
            std::env::remove_var(PRIVATE_SOCKET_BASE_ENV);
        }
        // Env-var access is done — release the lock before any `.await`
        // point below (holding a std `MutexGuard` across `.await` is a
        // clippy deny in this workspace, and there's nothing left here that
        // needs the lock's protection).
        drop(_guard);

        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        state.create_session(tmp.path());
        let app = router(state);
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
        let shutdown = async move {
            let _ = shutdown_rx.await;
        };
        let socket_path_for_serve = socket_path.clone();
        let serve_handle =
            tokio::spawn(async move { serve_uds(app, &socket_path_for_serve, shutdown).await });

        for _ in 0..50 {
            if socket_path.exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(socket_path.exists(), "the minted private socket must bind");

        shutdown_tx.send(()).unwrap();
        serve_handle.await.unwrap().unwrap();
    }

    // --- concurrency (EIMP-1 §S.7, plan: "N verifiers, single-flight verify
    //     counts, no lost updates, claims expire") ---------------------------

    /// N concurrent `GET .../body/<stage>` requests for the SAME artifact,
    /// through the HTTP server, must still trigger exactly one underlying
    /// verification — `VerifiedCache`'s single-flight guarantee (proved at
    /// the library level in `review.rs`) exercised through the actual HTTP
    /// handlers concurrently, per this plan item's own framing.
    #[tokio::test]
    async fn concurrent_body_requests_single_flight_verify_exactly_once() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let review = {
            // Peek the review out of state before spawning -- state.get is
            // private within this module, fine to call directly here.
            state.get(session).unwrap()
        };
        let app = router(state);

        let mut handles = Vec::new();
        for _ in 0..16 {
            let app = app.clone();
            handles.push(tokio::spawn(async move {
                let req = Request::get(format!("/einmo/{session}/cases/a.foo/body/output"))
                    .body(Body::empty())
                    .unwrap();
                app.oneshot(req).await.unwrap().status()
            }));
        }
        for handle in handles {
            assert_eq!(handle.await.unwrap(), StatusCode::OK);
        }

        assert_eq!(
            review.cache_verify_count(),
            1,
            "16 concurrent HTTP reads of the same artifact must verify exactly once"
        );
    }

    /// Many verifiers deciding many DIFFERENT cases concurrently must lose
    /// none of them — `plan()` afterward must reflect every decision, not a
    /// subset a race clobbered. Uses a suite seeded with several cases so
    /// each concurrent PUT targets a distinct `EinmoId` (simulating N
    /// verifiers working the worklist in parallel, `EIMP-1` §S.5's
    /// concurrency semantics, exercised at the HTTP layer).
    #[tokio::test]
    async fn concurrent_decisions_on_distinct_cases_lose_none() {
        let tmp = tempfile::tempdir().unwrap();
        const N: usize = 20;
        for i in 0..N {
            write_input(tmp.path(), &format!("case-{i}.foo"), "{1+1;}");
        }
        generate_and_accept(tmp.path());

        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let app = router(state);

        let mut handles = Vec::new();
        for i in 0..N {
            let app = app.clone();
            handles.push(tokio::spawn(async move {
                let req = Request::put(format!("/einmo/{session}/cases/case-{i}.foo/decision"))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(
                            &serde_json::json!({"kind": "promote", "to": "checked"}),
                        )
                        .unwrap(),
                    ))
                    .unwrap();
                app.oneshot(req).await.unwrap().status()
            }));
        }
        for handle in handles {
            assert_eq!(handle.await.unwrap(), StatusCode::OK);
        }

        let req = Request::get(format!("/einmo/{session}/plan"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        let plan: PlanResponse = body_json(resp).await;
        assert_eq!(
            plan.actions.len(),
            N,
            "every one of {N} concurrent decisions must survive, none lost to a race"
        );
    }

    /// A claim's TTL is honored through the HTTP endpoint too: a short-TTL
    /// claim disappears from `plan().claims` once it expires, exactly as
    /// `review.rs`'s own library-level claim-expiry tests already prove for
    /// `claim_for` directly -- this is the same behavior reached through
    /// `POST .../claim`.
    #[tokio::test]
    async fn claim_via_http_expires_and_is_auto_reclaimed() {
        let tmp = seeded_suite();
        let state = Arc::new(AppState::default());
        let session = state.create_session(tmp.path());
        let review = state.get(session).unwrap();
        let app = router(state);

        let id = EinmoId::try_from("a.foo").unwrap();
        review.claim_for(&id, std::time::Duration::from_millis(20));
        assert_eq!(
            review.plan().claims.len(),
            1,
            "the claim must be active immediately"
        );

        tokio::time::sleep(std::time::Duration::from_millis(60)).await;

        let req = Request::get(format!("/einmo/{session}/plan"))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        let plan: PlanResponse = body_json(resp).await;
        assert!(
            plan.claims.is_empty(),
            "an expired claim must be auto-reclaimed in the HTTP response, not linger"
        );
        assert!(
            review.plan().claims.is_empty(),
            "an expired claim must be auto-reclaimed, not linger"
        );
    }
}
