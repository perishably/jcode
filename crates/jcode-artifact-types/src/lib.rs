//! Provider-neutral artifacts for exchanging verified agent work.
//!
//! The Agent Artifact Exchange (AAX) envelope carries conclusions together
//! with their provenance, evidence, validation state, and graph relationships.
//! It deliberately excludes provider-specific reasoning traces and credentials.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::io::{BufRead, Write};

pub const AAX_SCHEMA_VERSION: &str = "aax/1";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactType {
    Finding,
    Evidence,
    CodePatch,
    TestResult,
    Decision,
    Memory,
    Task,
    Handoff,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactStatus {
    Draft,
    Observed,
    Validated,
    Rejected,
    Superseded,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EpistemicStatus {
    Observed,
    Inferred,
    Unproven,
    Closed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ValidationOutcome {
    Pass,
    Fail,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactRelationKind {
    Supports,
    Contradicts,
    Supersedes,
    DerivedFrom,
    Targets,
    ProducedBy,
    RelatedTo,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Sensitivity {
    Public,
    #[default]
    Internal,
    Restricted,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentSource {
    pub agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Claim {
    pub statement: String,
    pub status: EpistemicStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f32>,
    #[serde(default)]
    pub evidence_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EvidenceRef {
    pub id: String,
    pub uri: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtifactRelation {
    pub kind: ArtifactRelationKind,
    pub target_artifact_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ValidationRecord {
    pub method: String,
    pub outcome: ValidationOutcome,
    pub details: String,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RepositoryRef {
    pub url: String,
    pub commit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default)]
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AgentArtifact {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    pub artifact_id: String,
    pub artifact_type: ArtifactType,
    pub title: String,
    pub summary: String,
    pub source: AgentSource,
    pub created_at: DateTime<Utc>,
    pub status: ArtifactStatus,
    #[serde(default)]
    pub claims: Vec<Claim>,
    #[serde(default)]
    pub evidence: Vec<EvidenceRef>,
    #[serde(default)]
    pub relationships: Vec<ArtifactRelation>,
    #[serde(default)]
    pub validations: Vec<ValidationRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<RepositoryRef>,
    #[serde(default)]
    pub sensitivity: Sensitivity,
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
}

fn default_schema_version() -> String {
    AAX_SCHEMA_VERSION.to_string()
}

impl AgentArtifact {
    /// Validate structural and provenance invariants before an artifact crosses
    /// an agent or storage boundary.
    pub fn validate(&self) -> Result<(), ArtifactValidationError> {
        if self.schema_version != AAX_SCHEMA_VERSION {
            return Err(ArtifactValidationError::UnsupportedSchema(
                self.schema_version.clone(),
            ));
        }
        require_text("artifact_id", &self.artifact_id)?;
        require_text("title", &self.title)?;
        require_text("summary", &self.summary)?;
        require_text("source.agent", &self.source.agent)?;

        let mut evidence_ids = HashSet::new();
        for evidence in &self.evidence {
            require_text("evidence.id", &evidence.id)?;
            require_text("evidence.uri", &evidence.uri)?;
            if !evidence_ids.insert(evidence.id.as_str()) {
                return Err(ArtifactValidationError::DuplicateEvidenceId(
                    evidence.id.clone(),
                ));
            }
            if let Some(hash) = &evidence.sha256
                && (hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
            {
                return Err(ArtifactValidationError::InvalidSha256(evidence.id.clone()));
            }
        }

        for claim in &self.claims {
            require_text("claim.statement", &claim.statement)?;
            if let Some(confidence) = claim.confidence
                && (!confidence.is_finite() || !(0.0..=1.0).contains(&confidence))
            {
                return Err(ArtifactValidationError::InvalidConfidence(confidence));
            }
            for evidence_id in &claim.evidence_ids {
                if !evidence_ids.contains(evidence_id.as_str()) {
                    return Err(ArtifactValidationError::UnknownEvidenceId(
                        evidence_id.clone(),
                    ));
                }
            }
        }

        for relation in &self.relationships {
            require_text(
                "relationship.target_artifact_id",
                &relation.target_artifact_id,
            )?;
            if relation.target_artifact_id == self.artifact_id {
                return Err(ArtifactValidationError::SelfRelation(
                    self.artifact_id.clone(),
                ));
            }
        }
        for validation in &self.validations {
            require_text("validation.method", &validation.method)?;
            require_text("validation.details", &validation.details)?;
        }
        if let Some(repository) = &self.repository {
            require_text("repository.url", &repository.url)?;
            require_text("repository.commit", &repository.commit)?;
        }
        for (key, value) in &self.labels {
            require_text("labels.key", key)?;
            require_text("labels.value", value)?;
        }
        Ok(())
    }

    /// A deterministic digest of the envelope content. The caller-assigned ID
    /// is cleared so the digest can be used to derive that ID without a cycle.
    pub fn content_sha256(&self) -> Result<String, serde_json::Error> {
        let mut content = self.clone();
        content.artifact_id.clear();
        let bytes = serde_json::to_vec(&content)?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }

    pub fn derived_artifact_id(&self) -> Result<String, serde_json::Error> {
        Ok(format!("aax_{}", &self.content_sha256()?[..24]))
    }
}

fn require_text(field: &'static str, value: &str) -> Result<(), ArtifactValidationError> {
    if value.trim().is_empty() {
        Err(ArtifactValidationError::MissingField(field))
    } else {
        Ok(())
    }
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ArtifactValidationError {
    #[error("unsupported AAX schema version: {0}")]
    UnsupportedSchema(String),
    #[error("required field is empty: {0}")]
    MissingField(&'static str),
    #[error("duplicate evidence id: {0}")]
    DuplicateEvidenceId(String),
    #[error("invalid SHA-256 for evidence: {0}")]
    InvalidSha256(String),
    #[error("claim references unknown evidence id: {0}")]
    UnknownEvidenceId(String),
    #[error("claim confidence must be finite and between 0 and 1: {0}")]
    InvalidConfidence(f32),
    #[error("artifact cannot relate to itself: {0}")]
    SelfRelation(String),
}

#[derive(Debug, thiserror::Error)]
pub enum ArtifactJsonlError {
    #[error("failed to read AAX JSONL: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid AAX JSON on line {line}: {source}")]
    Json {
        line: usize,
        source: serde_json::Error,
    },
    #[error("invalid AAX artifact on line {line}: {source}")]
    Validation {
        line: usize,
        source: ArtifactValidationError,
    },
}

pub fn read_jsonl(reader: impl BufRead) -> Result<Vec<AgentArtifact>, ArtifactJsonlError> {
    let mut artifacts = Vec::new();
    for (index, line) in reader.lines().enumerate() {
        let line_number = index + 1;
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let artifact: AgentArtifact =
            serde_json::from_str(&line).map_err(|source| ArtifactJsonlError::Json {
                line: line_number,
                source,
            })?;
        artifact
            .validate()
            .map_err(|source| ArtifactJsonlError::Validation {
                line: line_number,
                source,
            })?;
        artifacts.push(artifact);
    }
    Ok(artifacts)
}

pub fn write_jsonl(
    mut writer: impl Write,
    artifacts: &[AgentArtifact],
) -> Result<(), ArtifactJsonlError> {
    for artifact in artifacts {
        artifact
            .validate()
            .map_err(|source| ArtifactJsonlError::Validation { line: 0, source })?;
        serde_json::to_writer(&mut writer, artifact)
            .map_err(|source| ArtifactJsonlError::Json { line: 0, source })?;
        writer.write_all(b"\n")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn sample() -> AgentArtifact {
        AgentArtifact {
            schema_version: AAX_SCHEMA_VERSION.to_string(),
            artifact_id: "aax_kvp_v5_closure".to_string(),
            artifact_type: ArtifactType::Decision,
            title: "KVP v5 impact conversion closed".to_string(),
            summary: "The pre-validation length reaches one safe string sink and no unsafe consumer.".to_string(),
            source: AgentSource {
                agent: "Skynet".to_string(),
                provider: Some("MiniMax".to_string()),
                model: None,
                harness: Some("JCODE".to_string()),
                session_id: None,
            },
            created_at: "2026-08-02T13:30:00Z".parse().unwrap(),
            status: ArtifactStatus::Validated,
            claims: vec![Claim {
                statement: "No pre-rejection allocation, copy, lookup, or persistent-state primitive is reachable.".to_string(),
                status: EpistemicStatus::Observed,
                confidence: Some(1.0),
                evidence_ids: vec!["decision".to_string()],
            }],
            evidence: vec![EvidenceRef {
                id: "decision".to_string(),
                uri: "KVP_V5_IMPACT_CONVERSION_DECISION.md".to_string(),
                sha256: Some("a".repeat(64)),
                media_type: Some("text/markdown".to_string()),
            }],
            relationships: Vec::new(),
            validations: vec![ValidationRecord {
                method: "manifest verification".to_string(),
                outcome: ValidationOutcome::Pass,
                details: "33/33 entries verified".to_string(),
                timestamp: "2026-08-02T13:35:00Z".parse().unwrap(),
            }],
            repository: None,
            sensitivity: Sensitivity::Internal,
            labels: BTreeMap::from([
                ("atlas_status".to_string(), "closed".to_string()),
                ("campaign".to_string(), "hyper-v-kvp-v5".to_string()),
            ]),
        }
    }

    #[test]
    fn validates_and_round_trips_jsonl() {
        let artifact = sample();
        artifact.validate().unwrap();
        let mut bytes = Vec::new();
        write_jsonl(&mut bytes, std::slice::from_ref(&artifact)).unwrap();
        let decoded = read_jsonl(Cursor::new(bytes)).unwrap();
        assert_eq!(decoded, vec![artifact]);
    }

    #[test]
    fn rejects_unknown_claim_evidence() {
        let mut artifact = sample();
        artifact.claims[0].evidence_ids = vec!["missing".to_string()];
        assert_eq!(
            artifact.validate(),
            Err(ArtifactValidationError::UnknownEvidenceId(
                "missing".to_string()
            ))
        );
    }

    #[test]
    fn rejects_malformed_sha256() {
        let mut artifact = sample();
        artifact.evidence[0].sha256 = Some("not-a-hash".to_string());
        assert_eq!(
            artifact.validate(),
            Err(ArtifactValidationError::InvalidSha256(
                "decision".to_string()
            ))
        );
    }

    #[test]
    fn content_identity_is_deterministic_and_id_independent() {
        let first = sample();
        let mut second = first.clone();
        second.artifact_id = "caller_selected_id".to_string();
        assert_eq!(
            first.content_sha256().unwrap(),
            second.content_sha256().unwrap()
        );
        assert_eq!(
            first.derived_artifact_id().unwrap(),
            second.derived_artifact_id().unwrap()
        );
    }
}
