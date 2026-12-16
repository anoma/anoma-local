# Specification Quality Checklist: Rewind to the Last Common Block After a Reorg

**Purpose**: Validate specification completeness and quality before proceeding to planning

**Created**: 2026-12-16

**Feature**: [spec.md](../spec.md)

## Content Quality

- [x] No implementation details (languages, frameworks, APIs)
- [x] Focused on user value and business needs
- [x] Written for non-technical stakeholders
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [x] No implementation details leak into specification

## Notes

- Validation took two passes. The first pass found four defects, which the spec fixes: (1) the check before the final block moves named the newest checkpoint at or before the new final block, which misses a reorg between that checkpoint and the new final block, so FR-009 now names the newest checkpoint; (2) a checkpoint for the last block of each read grows with the number of scans on a quiet chain, so FR-002 keeps only the block before the cursor; (3) an edge case claimed that a reorg of blocks with no event reads again only blocks with no event, which is false when the new branch has events; (4) FR-003 cannot hold for blocks that a store from before this feature read, so FR-013 limits it.
- The spec has no [NEEDS CLARIFICATION] marker. One choice took a default: with no finalized block from the RPC, the wallet deletes no checkpoint (FR-011). The Assumptions section gives the reason: the checkpoints then grow slower than the chain events that the store keeps.
- The requirements name no library, storage engine or type. The RPC, the chain reader and the command-line wallet appear because spec 001 defines them as parts of the stack. `CONTEXT.md` and the files of spec 001 appear only in Changes to Existing Behaviour, because the Governance section requires the spec to state which existing behaviour changes.
- The numbers have sources: the anvil finalized block is a measurement of 2026-12-16 (anvil 1.10.1, 100 mined blocks, finalized block 36), and the meaning of `finalized` comes from the Ethereum execution-apis specification. The chain sizes in SC-003 and SC-005 are test parameters, not claims.
- The spec has the threat model that constitution X requires.
- Number 004: 003 is the parked spec of the TEE indexer, which is not committed (worktree `indexer-tee-spec`).
