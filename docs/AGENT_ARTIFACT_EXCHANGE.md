# Agent Artifact Exchange (AAX)

Status: initial typed-contract implementation

AAX is a provider-neutral envelope for transferring durable work between JCODE,
Codex, OpenCode, Hermes, Kimi, MiniMax, DeepSeek, and other agent runtimes.
It is not a transcript format and does not move hidden reasoning or credentials.

## Why this exists

Raw chat handoffs lose provenance. Raw code copying loses licensing, validation,
and source identity. AAX keeps the useful output—the claim, evidence, patch,
test result, or decision—attached to who produced it and how it was checked.

## Contract

Every envelope records:

- a schema version and stable artifact ID
- artifact type, lifecycle status, title, and summary
- agent/provider/model/harness/session provenance
- claims labeled observed, inferred, unproven, or closed
- evidence references with optional SHA-256 identities
- validations and their outcomes
- relationships such as supports, contradicts, supersedes, or derived-from
- optional repository/commit/path provenance
- sensitivity and deterministic labels

The `jcode-artifact-types` crate is deliberately leaf-like and serde-only apart
from timestamps, hashing, and validation errors. It supports JSON and JSONL.

## Boundary rules

1. Never include credentials, API keys, or authentication material.
2. Do not treat another agent's assertion as observed evidence.
3. A claim may only cite evidence IDs present in its envelope.
4. Reject malformed hashes, duplicate evidence IDs, self-relations, and unknown
   schema versions before storage or forwarding.
5. Preserve repository and license provenance for code patches.
6. Consumers may project an artifact into their own graph, but must retain the
   original envelope and content digest for audit.

## Planned adapters

- JCODE session and swarm completion export
- OpenCode and Codex session import through `jcode-import-core`
- Hermes handoff import
- Living Lattice intake, deduplication, and graph projection
- MCP resource/tool transport for cross-harness exchange

