use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::DomainError;
use crate::permissions::{PermissionDecision, evaluate_communication};
use crate::validation::{
    dedupe_paths, normalize_optional_text, normalize_required_text, normalize_string_mapping,
};

/// Returns the current UTC timestamp.
pub fn utc_now() -> DateTime<Utc> {
    Utc::now()
}

/// The six executive departments in the Ming-style cabinet architecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DepartmentKind {
    Works,
    Military,
    Rites,
    Revenue,
    Justice,
    Personnel,
}

impl DepartmentKind {
    /// Exhaustive list of all six departments.
    pub const ALL: [Self; 6] = [
        Self::Works,
        Self::Military,
        Self::Rites,
        Self::Revenue,
        Self::Justice,
        Self::Personnel,
    ];

    /// Canonical snake_case identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Works => "works",
            Self::Military => "military",
            Self::Rites => "rites",
            Self::Revenue => "revenue",
            Self::Justice => "justice",
            Self::Personnel => "personnel",
        }
    }
}

impl fmt::Display for DepartmentKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Agent roles capable of possessing an `AgentIdentity` and triggering state changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRole {
    Emperor,
    CrownPrince,
    Consort,
    Cabinet,
    Department(DepartmentKind),
    Herald,
}

impl AgentRole {
    /// Exhaustive list of all concrete agent roles across all six departments.
    pub const ALL: [Self; 11] = [
        Self::Emperor,
        Self::CrownPrince,
        Self::Consort,
        Self::Cabinet,
        Self::Department(DepartmentKind::Works),
        Self::Department(DepartmentKind::Military),
        Self::Department(DepartmentKind::Rites),
        Self::Department(DepartmentKind::Revenue),
        Self::Department(DepartmentKind::Justice),
        Self::Department(DepartmentKind::Personnel),
        Self::Herald,
    ];

    /// Returns `true` if this role belongs to one of the Six Departments.
    pub const fn is_department(self) -> bool {
        matches!(self, Self::Department(_))
    }

    /// Returns the department kind if this role is a department.
    pub const fn department_kind(self) -> Option<DepartmentKind> {
        match self {
            Self::Department(kind) => Some(kind),
            _ => None,
        }
    }

    /// Returns the coarse role category (`"department"` for any of the six departments).
    pub const fn category_str(self) -> &'static str {
        match self {
            Self::Emperor => "emperor",
            Self::CrownPrince => "crown_prince",
            Self::Consort => "consort",
            Self::Cabinet => "cabinet",
            Self::Department(_) => "department",
            Self::Herald => "herald",
        }
    }

    /// Canonical string representation distinguishing individual departments.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Emperor => "emperor",
            Self::CrownPrince => "crown_prince",
            Self::Consort => "consort",
            Self::Cabinet => "cabinet",
            Self::Department(DepartmentKind::Works) => "department:works",
            Self::Department(DepartmentKind::Military) => "department:military",
            Self::Department(DepartmentKind::Rites) => "department:rites",
            Self::Department(DepartmentKind::Revenue) => "department:revenue",
            Self::Department(DepartmentKind::Justice) => "department:justice",
            Self::Department(DepartmentKind::Personnel) => "department:personnel",
            Self::Herald => "herald",
        }
    }
}

impl fmt::Display for AgentRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Non-agent system infrastructure endpoints allowed in the communication matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SystemEndpoint {
    /// Persistent asynchronous task queue (deserializes `"task_queue"` and legacy `"arq"`).
    #[serde(rename = "task_queue", alias = "arq")]
    TaskQueue,
}

impl SystemEndpoint {
    /// Exhaustive list of system endpoints.
    pub const ALL: [Self; 1] = [Self::TaskQueue];

    /// Canonical string identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TaskQueue => "task_queue",
        }
    }
}

impl fmt::Display for SystemEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Unified communication endpoint covering both agents and infrastructure endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CommunicationEndpoint {
    Agent(AgentRole),
    System(SystemEndpoint),
}

impl CommunicationEndpoint {
    /// Exhaustive list of all 12 communication endpoints.
    pub const ALL: [Self; 12] = [
        Self::Agent(AgentRole::Emperor),
        Self::Agent(AgentRole::CrownPrince),
        Self::Agent(AgentRole::Consort),
        Self::Agent(AgentRole::Cabinet),
        Self::Agent(AgentRole::Department(DepartmentKind::Works)),
        Self::Agent(AgentRole::Department(DepartmentKind::Military)),
        Self::Agent(AgentRole::Department(DepartmentKind::Rites)),
        Self::Agent(AgentRole::Department(DepartmentKind::Revenue)),
        Self::Agent(AgentRole::Department(DepartmentKind::Justice)),
        Self::Agent(AgentRole::Department(DepartmentKind::Personnel)),
        Self::Agent(AgentRole::Herald),
        Self::System(SystemEndpoint::TaskQueue),
    ];

    /// Canonical string identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Agent(role) => role.as_str(),
            Self::System(endpoint) => endpoint.as_str(),
        }
    }
}

impl From<AgentRole> for CommunicationEndpoint {
    fn from(role: AgentRole) -> Self {
        Self::Agent(role)
    }
}

impl From<SystemEndpoint> for CommunicationEndpoint {
    fn from(endpoint: SystemEndpoint) -> Self {
        Self::System(endpoint)
    }
}

impl fmt::Display for CommunicationEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Strongly-typed non-empty decree identifier (defaults to 32-char hex UUID v4).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct DecreeId(String);

impl DecreeId {
    /// Generates a new 32-char lowercase hex UUID v4 matching Python `uuid4().hex`.
    pub fn new_v4() -> Self {
        Self(Uuid::new_v4().simple().to_string())
    }

    /// Wraps an existing identifier string after trimming and blank rejection.
    pub fn new(raw: impl AsRef<str>) -> Result<Self, DomainError> {
        let normalized = normalize_required_text(raw.as_ref(), "decree_id")?;
        Ok(Self(normalized))
    }

    /// Returns the inner identifier slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for DecreeId {
    fn default() -> Self {
        Self::new_v4()
    }
}

impl TryFrom<String> for DecreeId {
    type Error = DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl fmt::Display for DecreeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Minimal identity object for an agent role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "AgentIdentityRaw")]
pub struct AgentIdentity {
    role: AgentRole,
    name: String,
    workspace: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AgentIdentityRaw {
    role: AgentRole,
    name: String,
    #[serde(default)]
    workspace: Option<PathBuf>,
}

impl TryFrom<AgentIdentityRaw> for AgentIdentity {
    type Error = DomainError;

    fn try_from(raw: AgentIdentityRaw) -> Result<Self, Self::Error> {
        Self::new(raw.role, raw.name, raw.workspace)
    }
}

impl AgentIdentity {
    /// Constructs a validated `AgentIdentity`, trimming and rejecting blank names.
    pub fn new(
        role: AgentRole,
        name: impl AsRef<str>,
        workspace: Option<PathBuf>,
    ) -> Result<Self, DomainError> {
        let name = normalize_required_text(name.as_ref(), "name")?;
        Ok(Self {
            role,
            name,
            workspace,
        })
    }

    pub const fn role(&self) -> AgentRole {
        self.role
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn workspace(&self) -> Option<&PathBuf> {
        self.workspace.as_ref()
    }

    /// Checks whether this agent may send a message to `recipient`.
    pub fn can_send_to(&self, recipient: impl Into<CommunicationEndpoint>) -> bool {
        evaluate_communication(self.role.into(), recipient.into()).allowed
    }

    /// Enforces communication permission, returning `DomainError::PermissionDenied` if disallowed.
    pub fn require_can_send_to(
        &self,
        recipient: impl Into<CommunicationEndpoint>,
    ) -> Result<PermissionDecision, DomainError> {
        let decision = evaluate_communication(self.role.into(), recipient.into());
        if decision.allowed {
            Ok(decision)
        } else {
            Err(DomainError::PermissionDenied(decision))
        }
    }
}

/// Core 9-status decree lifecycle enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecreeStatus {
    Received,
    Drafting,
    Drafted,
    Approved,
    Executing,
    Reporting,
    Completed,
    Failed,
    Cancelled,
}

impl DecreeStatus {
    /// Exhaustive list of all nine statuses.
    pub const ALL: [Self; 9] = [
        Self::Received,
        Self::Drafting,
        Self::Drafted,
        Self::Approved,
        Self::Executing,
        Self::Reporting,
        Self::Completed,
        Self::Failed,
        Self::Cancelled,
    ];

    /// Marks terminal statuses (`completed` and `cancelled`).
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled)
    }

    /// Canonical snake_case identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Received => "received",
            Self::Drafting => "drafting",
            Self::Drafted => "drafted",
            Self::Approved => "approved",
            Self::Executing => "executing",
            Self::Reporting => "reporting",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

impl fmt::Display for DecreeStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Structured sanitized decree emitted by the Crown Prince ingress stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SanitizedDecreeRaw")]
pub struct SanitizedDecree {
    raw_message: String,
    title: String,
    note: String,
    cleaned_text: String,
    extracted_paths: Vec<String>,
    extracted_metadata: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SanitizedDecreeRaw {
    raw_message: String,
    title: String,
    note: String,
    cleaned_text: String,
    #[serde(default)]
    extracted_paths: Vec<String>,
    #[serde(default)]
    extracted_metadata: BTreeMap<String, String>,
}

impl TryFrom<SanitizedDecreeRaw> for SanitizedDecree {
    type Error = DomainError;

    fn try_from(raw: SanitizedDecreeRaw) -> Result<Self, Self::Error> {
        Self::new(
            raw.raw_message,
            raw.title,
            raw.note,
            raw.cleaned_text,
            raw.extracted_paths,
            raw.extracted_metadata,
        )
    }
}

impl SanitizedDecree {
    /// Constructs a validated `SanitizedDecree`, normalizing text, paths, and metadata.
    pub fn new(
        raw_message: impl AsRef<str>,
        title: impl AsRef<str>,
        note: impl AsRef<str>,
        cleaned_text: impl AsRef<str>,
        extracted_paths: impl IntoIterator<Item = impl AsRef<str>>,
        extracted_metadata: BTreeMap<String, String>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            raw_message: normalize_required_text(raw_message.as_ref(), "raw_message")?,
            title: normalize_required_text(title.as_ref(), "title")?,
            note: normalize_required_text(note.as_ref(), "note")?,
            cleaned_text: normalize_required_text(cleaned_text.as_ref(), "cleaned_text")?,
            extracted_paths: dedupe_paths(extracted_paths),
            extracted_metadata: normalize_string_mapping(extracted_metadata),
        })
    }

    pub fn raw_message(&self) -> &str {
        &self.raw_message
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn note(&self) -> &str {
        &self.note
    }

    pub fn cleaned_text(&self) -> &str {
        &self.cleaned_text
    }

    pub fn extracted_paths(&self) -> &[String] {
        &self.extracted_paths
    }

    pub fn extracted_metadata(&self) -> &BTreeMap<String, String> {
        &self.extracted_metadata
    }
}

/// Input bundle for constructing a `Decree` from explicit parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecreeParts {
    pub decree_id: DecreeId,
    pub raw_message: String,
    pub title: String,
    pub note: String,
    pub status: DecreeStatus,
    pub extracted_paths: Vec<String>,
    pub extracted_metadata: BTreeMap<String, String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Core decree domain entity entering the court lifecycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "DecreeRaw")]
pub struct Decree {
    decree_id: DecreeId,
    raw_message: String,
    title: String,
    note: String,
    status: DecreeStatus,
    extracted_paths: Vec<String>,
    extracted_metadata: BTreeMap<String, String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DecreeRaw {
    #[serde(default)]
    decree_id: Option<DecreeId>,
    raw_message: String,
    title: String,
    note: String,
    #[serde(default)]
    status: Option<DecreeStatus>,
    #[serde(default)]
    extracted_paths: Vec<String>,
    #[serde(default)]
    extracted_metadata: BTreeMap<String, String>,
    #[serde(default)]
    created_at: Option<DateTime<Utc>>,
    #[serde(default)]
    updated_at: Option<DateTime<Utc>>,
}

impl TryFrom<DecreeRaw> for Decree {
    type Error = DomainError;

    fn try_from(raw: DecreeRaw) -> Result<Self, Self::Error> {
        let now = utc_now();
        let created_at = raw.created_at.unwrap_or(now);
        let updated_at = raw.updated_at.unwrap_or(created_at);
        Self::from_parts(DecreeParts {
            decree_id: raw.decree_id.unwrap_or_default(),
            raw_message: raw.raw_message,
            title: raw.title,
            note: raw.note,
            status: raw.status.unwrap_or(DecreeStatus::Received),
            extracted_paths: raw.extracted_paths,
            extracted_metadata: raw.extracted_metadata,
            created_at,
            updated_at,
        })
    }
}

impl Decree {
    /// Builds a `Decree` directly from an already-validated `SanitizedDecree`.
    pub fn from_sanitized(sanitized: &SanitizedDecree, status: Option<DecreeStatus>) -> Self {
        let timestamp = utc_now();
        Self {
            decree_id: DecreeId::new_v4(),
            raw_message: sanitized.raw_message.clone(),
            title: sanitized.title.clone(),
            note: sanitized.note.clone(),
            status: status.unwrap_or(DecreeStatus::Received),
            extracted_paths: sanitized.extracted_paths.clone(),
            extracted_metadata: sanitized.extracted_metadata.clone(),
            created_at: timestamp,
            updated_at: timestamp,
        }
    }

    /// Builds a `Decree` from explicit parts while enforcing all invariants.
    pub fn from_parts(parts: DecreeParts) -> Result<Self, DomainError> {
        if parts.updated_at < parts.created_at {
            return Err(DomainError::InvalidTimestampOrder {
                created_at: parts.created_at,
                updated_at: parts.updated_at,
            });
        }

        Ok(Self {
            decree_id: parts.decree_id,
            raw_message: normalize_required_text(&parts.raw_message, "raw_message")?,
            title: normalize_required_text(&parts.title, "title")?,
            note: normalize_required_text(&parts.note, "note")?,
            status: parts.status,
            extracted_paths: dedupe_paths(parts.extracted_paths),
            extracted_metadata: normalize_string_mapping(parts.extracted_metadata),
            created_at: parts.created_at,
            updated_at: parts.updated_at,
        })
    }

    pub const fn decree_id(&self) -> &DecreeId {
        &self.decree_id
    }

    pub fn raw_message(&self) -> &str {
        &self.raw_message
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn note(&self) -> &str {
        &self.note
    }

    pub const fn status(&self) -> DecreeStatus {
        self.status
    }

    pub fn extracted_paths(&self) -> &[String] {
        &self.extracted_paths
    }

    pub fn extracted_metadata(&self) -> &BTreeMap<String, String> {
        &self.extracted_metadata
    }

    pub const fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub const fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    /// Internal-only helper invoked exclusively by `state_machine::transition_decree_at`.
    pub(crate) fn with_transitioned_status(
        &self,
        new_status: DecreeStatus,
        changed_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if changed_at < self.updated_at {
            return Err(DomainError::TimestampRegression {
                previous_updated_at: self.updated_at,
                attempted_at: changed_at,
            });
        }
        let mut next = self.clone();
        next.status = new_status;
        next.updated_at = changed_at;
        Ok(next)
    }
}

/// Self-review outcome produced by the Cabinet during drafting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewVerdict {
    Approved,
    NeedsRevision,
    Rejected,
}

/// Subtask routed from the Cabinet to a specific executive department.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SubTaskRaw")]
pub struct SubTask {
    subtask_id: String,
    title: String,
    description: String,
    department: DepartmentKind,
    depends_on: Vec<String>,
    estimated_files: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SubTaskRaw {
    subtask_id: String,
    title: String,
    description: String,
    department: DepartmentKind,
    #[serde(default)]
    depends_on: Vec<String>,
    #[serde(default)]
    estimated_files: Vec<String>,
}

impl TryFrom<SubTaskRaw> for SubTask {
    type Error = DomainError;

    fn try_from(raw: SubTaskRaw) -> Result<Self, Self::Error> {
        Self::new(
            raw.subtask_id,
            raw.title,
            raw.description,
            raw.department,
            raw.depends_on,
            raw.estimated_files,
        )
    }
}

impl SubTask {
    /// Constructs a validated `SubTask`.
    pub fn new(
        subtask_id: impl AsRef<str>,
        title: impl AsRef<str>,
        description: impl AsRef<str>,
        department: DepartmentKind,
        depends_on: impl IntoIterator<Item = impl AsRef<str>>,
        estimated_files: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            subtask_id: normalize_required_text(subtask_id.as_ref(), "subtask_id")?,
            title: normalize_required_text(title.as_ref(), "title")?,
            description: normalize_required_text(description.as_ref(), "description")?,
            department,
            depends_on: dedupe_paths(depends_on),
            estimated_files: dedupe_paths(estimated_files),
        })
    }

    pub fn subtask_id(&self) -> &str {
        &self.subtask_id
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub const fn department(&self) -> DepartmentKind {
        self.department
    }

    pub fn depends_on(&self) -> &[String] {
        &self.depends_on
    }

    pub fn estimated_files(&self) -> &[String] {
        &self.estimated_files
    }
}

/// Input parameters for constructing a `CabinetDraft`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CabinetDraftInput {
    pub decree_id: DecreeId,
    pub title: String,
    pub analysis: String,
    pub subtasks: Vec<SubTask>,
    pub risk_assessment: String,
    pub self_review_notes: String,
    pub verdict: ReviewVerdict,
    pub estimated_files: Vec<String>,
    pub revision_count: u32,
}

/// Structured cabinet proposal submitted to the Emperor for approval (`批红`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "CabinetDraftRaw")]
pub struct CabinetDraft {
    decree_id: DecreeId,
    title: String,
    analysis: String,
    subtasks: Vec<SubTask>,
    risk_assessment: String,
    self_review_notes: String,
    verdict: ReviewVerdict,
    estimated_files: Vec<String>,
    revision_count: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CabinetDraftRaw {
    decree_id: DecreeId,
    title: String,
    analysis: String,
    #[serde(default)]
    subtasks: Vec<SubTask>,
    risk_assessment: String,
    self_review_notes: String,
    verdict: ReviewVerdict,
    #[serde(default)]
    estimated_files: Vec<String>,
    #[serde(default)]
    revision_count: u32,
}

impl TryFrom<CabinetDraftRaw> for CabinetDraft {
    type Error = DomainError;

    fn try_from(raw: CabinetDraftRaw) -> Result<Self, Self::Error> {
        Self::new(CabinetDraftInput {
            decree_id: raw.decree_id,
            title: raw.title,
            analysis: raw.analysis,
            subtasks: raw.subtasks,
            risk_assessment: raw.risk_assessment,
            self_review_notes: raw.self_review_notes,
            verdict: raw.verdict,
            estimated_files: raw.estimated_files,
            revision_count: raw.revision_count,
        })
    }
}

impl CabinetDraft {
    /// Constructs a validated `CabinetDraft`, requiring subtasks when `verdict == Approved`
    /// and ensuring the subtask dependency graph is a valid DAG.
    pub fn new(input: CabinetDraftInput) -> Result<Self, DomainError> {
        if input.verdict == ReviewVerdict::Approved && input.subtasks.is_empty() {
            return Err(DomainError::EmptyDraftSubtasks);
        }

        validate_subtask_dag(&input.subtasks)?;

        Ok(Self {
            decree_id: input.decree_id,
            title: normalize_required_text(&input.title, "title")?,
            analysis: normalize_required_text(&input.analysis, "analysis")?,
            subtasks: input.subtasks,
            risk_assessment: normalize_required_text(&input.risk_assessment, "risk_assessment")?,
            self_review_notes: normalize_required_text(
                &input.self_review_notes,
                "self_review_notes",
            )?,
            verdict: input.verdict,
            estimated_files: dedupe_paths(input.estimated_files),
            revision_count: input.revision_count,
        })
    }

    pub const fn decree_id(&self) -> &DecreeId {
        &self.decree_id
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn analysis(&self) -> &str {
        &self.analysis
    }

    pub fn subtasks(&self) -> &[SubTask] {
        &self.subtasks
    }

    pub fn risk_assessment(&self) -> &str {
        &self.risk_assessment
    }

    pub fn self_review_notes(&self) -> &str {
        &self.self_review_notes
    }

    pub const fn verdict(&self) -> ReviewVerdict {
        self.verdict
    }

    pub fn estimated_files(&self) -> &[String] {
        &self.estimated_files
    }

    pub const fn revision_count(&self) -> u32 {
        self.revision_count
    }
}

/// Immutable record of a single valid decree status transition.
///
/// `actor` is typed as `AgentRole` so infrastructure endpoints can never be
/// attributed as the responsible actor of a state change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "StateChangeRaw")]
pub struct StateChange {
    decree_id: DecreeId,
    from_status: DecreeStatus,
    to_status: DecreeStatus,
    actor: AgentRole,
    reason: Option<String>,
    changed_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StateChangeRaw {
    decree_id: DecreeId,
    from_status: DecreeStatus,
    to_status: DecreeStatus,
    actor: AgentRole,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    changed_at: Option<DateTime<Utc>>,
}

impl TryFrom<StateChangeRaw> for StateChange {
    type Error = DomainError;

    fn try_from(raw: StateChangeRaw) -> Result<Self, Self::Error> {
        Self::new(
            raw.decree_id,
            raw.from_status,
            raw.to_status,
            raw.actor,
            raw.reason.as_deref(),
            raw.changed_at.unwrap_or_else(utc_now),
        )
    }
}

impl StateChange {
    /// Constructs a validated `StateChange`, rejecting no-op self-transitions.
    pub fn new(
        decree_id: DecreeId,
        from_status: DecreeStatus,
        to_status: DecreeStatus,
        actor: AgentRole,
        reason: Option<&str>,
        changed_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if from_status == to_status {
            return Err(DomainError::NoopStateChange {
                status: from_status,
            });
        }

        let reason = normalize_optional_text(reason, "reason")?;
        Ok(Self {
            decree_id,
            from_status,
            to_status,
            actor,
            reason,
            changed_at,
        })
    }

    pub const fn decree_id(&self) -> &DecreeId {
        &self.decree_id
    }

    pub const fn from_status(&self) -> DecreeStatus {
        self.from_status
    }

    pub const fn to_status(&self) -> DecreeStatus {
        self.to_status
    }

    pub const fn actor(&self) -> AgentRole {
        self.actor
    }

    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    pub const fn changed_at(&self) -> DateTime<Utc> {
        self.changed_at
    }
}

fn validate_subtask_dag(subtasks: &[SubTask]) -> Result<(), DomainError> {
    let mut index_by_id: HashMap<&str, usize> = HashMap::with_capacity(subtasks.len());
    for (idx, task) in subtasks.iter().enumerate() {
        if index_by_id.insert(task.subtask_id(), idx).is_some() {
            return Err(DomainError::DuplicateSubtaskId {
                subtask_id: task.subtask_id().to_string(),
            });
        }
    }

    let mut in_degree = vec![0usize; subtasks.len()];
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); subtasks.len()];

    for (idx, task) in subtasks.iter().enumerate() {
        for dep_id in task.depends_on() {
            if dep_id == task.subtask_id() {
                return Err(DomainError::SelfDependentSubtask {
                    subtask_id: task.subtask_id().to_string(),
                });
            }
            let Some(&dep_idx) = index_by_id.get(dep_id.as_str()) else {
                return Err(DomainError::UnknownSubtaskDependency {
                    subtask_id: task.subtask_id().to_string(),
                    missing_dependency: dep_id.clone(),
                });
            };
            dependents[dep_idx].push(idx);
            in_degree[idx] += 1;
        }
    }

    let mut queue: VecDeque<usize> = in_degree
        .iter()
        .enumerate()
        .filter_map(|(idx, &deg)| (deg == 0).then_some(idx))
        .collect();

    let mut visited = 0usize;
    while let Some(node) = queue.pop_front() {
        visited += 1;
        for &next in &dependents[node] {
            in_degree[next] -= 1;
            if in_degree[next] == 0 {
                queue.push_back(next);
            }
        }
    }

    if visited != subtasks.len() {
        return Err(DomainError::CyclicSubtaskDependencies);
    }

    Ok(())
}
