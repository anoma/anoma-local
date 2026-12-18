# Specification Quality Checklist: SHA-256 and the Growing-Depth Commitment Tree

**Purpose**: Validate specification completeness and quality before proceeding to planning

**Created**: 2026-12-18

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

- The feature is a protocol change, so the hash function, the tree, the domains, the events and the views of the contract are its subject, not details of its implementation. The spec names no crate, type or file of the code except the files that the constitution and the README name (`CONTEXT.md`, `contracts/creation-code-hashes.json`) and the packages that already hold the tree. The encoding of a domain tag and of the inputs is left to the plan.
- Validation took two passes. The first pass found one defect, which the spec fixes: it took the depth of a tree of one leaf as 0 and the largest leaf count as 2^32, but the `merkle-accumulators` tree sets the depth to the bit length of the leaf count (`growing_depth_tree.rs`, `depth`). So depths start at 1, and depth 32 holds at most 2^32 − 1 leaves (FR-005, FR-006, Assumptions). The pass also replaced a rule on the length of a path, which a circuit cannot check from the root, with the reason why a path of another length does not verify: the domains of a commitment and of a node differ (Edge Cases).
- The spec has no [NEEDS CLARIFICATION] marker. Three choices took a default, each stated in the spec: the maximum depth 32 (Assumptions), the low 253 bits of SHA-256 as the value of a hash (FR-001, the rule of the action digest today), and a migration path as a procedure, because no AnomaVerifier holds resources outside tests (Assumptions).
- SC-002 is a target, not a measurement: 50,000 gas lies between the measured 29,221 gas of the growing-depth tree with keccak256 and the measured 246,937 gas of the belt with Poseidon2. The research must measure it.
- The numbers have sources: the gas from `contracts/snapshots/AppendGasBenchmark.json` of merkle-accumulators v0.1.0; the collision bounds from the output sizes (253 bits and the BN254 scalar field, about 2^253.6).
- The spec has the threat model that constitution X requires. It compares the collision resistance before and after, because a change must not weaken a cryptographic guarantee.
- The planning changed the spec in four places: FR-009 adds the payload tags, which only Rust computes (research D3); FR-014 moves the append row to the gas snapshot of the contracts (research D8); Changes to Existing Behaviour names the 36 compliance circuits (research D6) and `VERSION()` (research D9); the edge case of the empty leaf says why no commitment equals it (research D4).
