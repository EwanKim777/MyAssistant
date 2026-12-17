use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::models::{AgentRole, CommunicationEndpoint, DepartmentKind, SystemEndpoint};
use crate::validation::normalize_required_text;

/// Result of evaluating a communication attempt against the court whitelist matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionDecision {
    pub sender: CommunicationEndpoint,
    pub recipient: CommunicationEndpoint,
    pub allowed: bool,
    pub reason: String,
}

impl fmt::Display for PermissionDecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)
    }
}

/// Returns all endpoints that `sender` is permitted to communicate with.
pub fn allowed_recipients(sender: CommunicationEndpoint) -> BTreeSet<CommunicationEndpoint> {
    let mut recipients = BTreeSet::new();
    match sender {
        CommunicationEndpoint::Agent(AgentRole::Emperor) => {
            recipients.insert(AgentRole::CrownPrince.into());
            recipients.insert(AgentRole::Consort.into());
            recipients.insert(AgentRole::Cabinet.into());
        }
        CommunicationEndpoint::Agent(AgentRole::CrownPrince) => {
            recipients.insert(AgentRole::Emperor.into());
            recipients.insert(SystemEndpoint::TaskQueue.into());
        }
        CommunicationEndpoint::Agent(AgentRole::Consort) => {
            recipients.insert(AgentRole::Emperor.into());
        }
        CommunicationEndpoint::Agent(AgentRole::Cabinet) => {
            recipients.insert(AgentRole::Emperor.into());
            for dept in DepartmentKind::ALL {
                recipients.insert(AgentRole::Department(dept).into());
            }
            recipients.insert(AgentRole::Herald.into());
        }
        CommunicationEndpoint::Agent(AgentRole::Department(_)) => {
            // Departments report directly to the Cabinet or Herald; lateral
            // department-to-department messaging is intentionally disallowed.
            recipients.insert(AgentRole::Cabinet.into());
            recipients.insert(AgentRole::Herald.into());
        }
        CommunicationEndpoint::Agent(AgentRole::Herald) => {
            recipients.insert(AgentRole::Emperor.into());
        }
        CommunicationEndpoint::System(SystemEndpoint::TaskQueue) => {
            // TaskQueue is receive-only infrastructure and never initiates outbound messages.
        }
    }
    recipients
}

/// Evaluates whether `sender` may send a message to `recipient`.
pub fn evaluate_communication(
    sender: CommunicationEndpoint,
    recipient: CommunicationEndpoint,
) -> PermissionDecision {
    if sender == recipient {
        return PermissionDecision {
            sender,
            recipient,
            allowed: false,
            reason: format!("{sender} cannot communicate with itself in the domain matrix"),
        };
    }

    if allowed_recipients(sender).contains(&recipient) {
        return PermissionDecision {
            sender,
            recipient,
            allowed: true,
            reason: format!("{sender} can communicate with {recipient}"),
        };
    }

    PermissionDecision {
        sender,
        recipient,
        allowed: false,
        reason: format!("{sender} cannot communicate with {recipient}"),
    }
}

/// Boolean helper for lightweight communication permission checks.
pub fn can_send(sender: CommunicationEndpoint, recipient: CommunicationEndpoint) -> bool {
    evaluate_communication(sender, recipient).allowed
}

/// Enforces communication permission, returning `DomainError::PermissionDenied` on failure.
pub fn ensure_can_send(
    sender: CommunicationEndpoint,
    recipient: CommunicationEndpoint,
) -> Result<PermissionDecision, DomainError> {
    let decision = evaluate_communication(sender, recipient);
    if decision.allowed {
        Ok(decision)
    } else {
        Err(DomainError::PermissionDenied(decision))
    }
}

/// Validated non-empty identifier for a tool or skill resource.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct ResourceId(String);

impl ResourceId {
    /// Trims and validates a non-empty resource identifier.
    pub fn new(raw: impl AsRef<str>) -> Result<Self, DomainError> {
        let normalized = normalize_required_text(raw.as_ref(), "resource_id")?;
        Ok(Self(normalized))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ResourceId {
    type Error = DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl fmt::Display for ResourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Tool or skill resource protected by `CapabilityPolicy`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "id",
    rename_all = "snake_case",
    try_from = "ResourceKindRaw"
)]
pub enum ResourceKind {
    Tool(ResourceId),
    Skill(ResourceId),
}

#[derive(Debug, Deserialize)]
#[serde(
    tag = "kind",
    content = "id",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum ResourceKindRaw {
    Tool(String),
    Skill(String),
}

impl TryFrom<ResourceKindRaw> for ResourceKind {
    type Error = DomainError;

    fn try_from(raw: ResourceKindRaw) -> Result<Self, Self::Error> {
        match raw {
            ResourceKindRaw::Tool(id) => Self::tool(id),
            ResourceKindRaw::Skill(id) => Self::skill(id),
        }
    }
}

impl ResourceKind {
    /// Creates a validated tool resource identifier.
    pub fn tool(id: impl AsRef<str>) -> Result<Self, DomainError> {
        Ok(Self::Tool(ResourceId::new(normalize_required_text(
            id.as_ref(),
            "tool_id",
        )?)?))
    }

    /// Creates a validated skill resource identifier.
    pub fn skill(id: impl AsRef<str>) -> Result<Self, DomainError> {
        Ok(Self::Skill(ResourceId::new(normalize_required_text(
            id.as_ref(),
            "skill_id",
        )?)?))
    }

    /// Returns the normalized resource identifier slice.
    pub fn id(&self) -> &str {
        match self {
            Self::Tool(id) | Self::Skill(id) => id.as_str(),
        }
    }
}

impl fmt::Display for ResourceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tool(id) => write!(f, "tool:{id}"),
            Self::Skill(id) => write!(f, "skill:{id}"),
        }
    }
}

/// Access scope granted for a tool or skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityScope {
    ReadOnly,
    WorkspaceWrite,
    Execute,
    Admin,
}

impl CapabilityScope {
    /// `Admin` covers every scope; all other scopes match strictly (least privilege).
    pub const fn covers(self, required: Self) -> bool {
        matches!(self, Self::Admin)
            || matches!(
                (self, required),
                (Self::ReadOnly, Self::ReadOnly)
                    | (Self::WorkspaceWrite, Self::WorkspaceWrite)
                    | (Self::Execute, Self::Execute)
            )
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::WorkspaceWrite => "workspace_write",
            Self::Execute => "execute",
            Self::Admin => "admin",
        }
    }
}

impl fmt::Display for CapabilityScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Explicit capability grant managed under Personnel (`吏部`) governance.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityGrant {
    pub role: AgentRole,
    pub resource: ResourceKind,
    pub scope: CapabilityScope,
}

/// Audit decision produced by `CapabilityPolicy::evaluate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityDecision {
    pub role: AgentRole,
    pub resource: ResourceKind,
    pub scope: CapabilityScope,
    pub allowed: bool,
    pub reason: String,
}

impl fmt::Display for CapabilityDecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)
    }
}

/// Fail-closed capability registry binding roles to authorized tools and skills.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityPolicy {
    grants: BTreeSet<CapabilityGrant>,
}

impl CapabilityPolicy {
    /// Creates an empty fail-closed capability policy.
    pub fn new() -> Self {
        Self::default()
    }

    /// Builder-style grant insertion.
    pub fn with_grant(mut self, grant: CapabilityGrant) -> Self {
        self.grants.insert(grant);
        self
    }

    /// Inserts a capability grant into the policy.
    pub fn grant(&mut self, grant: CapabilityGrant) -> bool {
        self.grants.insert(grant)
    }

    /// Returns all registered grants.
    pub fn grants(&self) -> &BTreeSet<CapabilityGrant> {
        &self.grants
    }

    /// Evaluates whether `role` is granted `required_scope` on `resource`.
    pub fn evaluate(
        &self,
        role: AgentRole,
        resource: &ResourceKind,
        required_scope: CapabilityScope,
    ) -> CapabilityDecision {
        let allowed = self.grants.iter().any(|grant| {
            grant.role == role && &grant.resource == resource && grant.scope.covers(required_scope)
        });

        let reason = if allowed {
            format!("{role} is allowed {required_scope} access to {resource}")
        } else {
            format!("{role} is denied {required_scope} access to {resource}")
        };

        CapabilityDecision {
            role,
            resource: resource.clone(),
            scope: required_scope,
            allowed,
            reason,
        }
    }

    /// Enforces capability authorization, returning `DomainError::CapabilityDenied` if denied.
    pub fn ensure_allowed(
        &self,
        role: AgentRole,
        resource: &ResourceKind,
        required_scope: CapabilityScope,
    ) -> Result<CapabilityDecision, DomainError> {
        let decision = self.evaluate(role, resource, required_scope);
        if decision.allowed {
            Ok(decision)
        } else {
            Err(DomainError::CapabilityDenied(decision))
        }
    }
}

/// Governance stages for policy updates (`吏部提案 -> 刑部审计 -> 内阁批准 -> 工部落地`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GovernanceStage {
    ProposedByPersonnel,
    AuditedByJustice,
    ApprovedByCabinet,
    DeployedByWorks,
}

impl GovernanceStage {
    /// Returns the sole role authorized to execute this governance stage.
    pub const fn required_actor(self) -> AgentRole {
        match self {
            Self::ProposedByPersonnel => AgentRole::Department(DepartmentKind::Personnel),
            Self::AuditedByJustice => AgentRole::Department(DepartmentKind::Justice),
            Self::ApprovedByCabinet => AgentRole::Cabinet,
            Self::DeployedByWorks => AgentRole::Department(DepartmentKind::Works),
        }
    }

    /// Checks whether transitioning from `self` to `next` follows the strict sequence.
    pub const fn can_advance_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::ProposedByPersonnel, Self::AuditedByJustice)
                | (Self::AuditedByJustice, Self::ApprovedByCabinet)
                | (Self::ApprovedByCabinet, Self::DeployedByWorks)
        )
    }

    /// Advances a governance proposal if both stage order and responsible actor match.
    pub fn advance(self, next: Self, actor: AgentRole) -> Result<Self, DomainError> {
        if !self.can_advance_to(next) {
            return Err(DomainError::InvalidGovernanceTransition {
                from: self,
                to: next,
            });
        }
        let expected_actor = next.required_actor();
        if actor != expected_actor {
            return Err(DomainError::UnauthorizedGovernanceActor {
                actor,
                expected: expected_actor,
                stage: next,
            });
        }
        Ok(next)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ProposedByPersonnel => "proposed_by_personnel",
            Self::AuditedByJustice => "audited_by_justice",
            Self::ApprovedByCabinet => "approved_by_cabinet",
            Self::DeployedByWorks => "deployed_by_works",
        }
    }
}

impl fmt::Display for GovernanceStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
