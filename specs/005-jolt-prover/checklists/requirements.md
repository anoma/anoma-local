# Specification Quality Checklist: Prove the Token Logic With the Jolt zkVM in Its Own Workspace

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

- Validation took two passes. The first pass found three defects, which the spec fixes: (1) an edge case said that the Jolt check names the install command when a tool is missing, but no requirement said so, so FR-004 now requires it; (2) the threat model applied the statement of the Whiteout paper on what a proof shows to both zero-knowledge proof modes, but the paper states it only for Akita with Whiteout, so the research must state what a proof of Dory with BlindFold shows; (3) an edge case promised an error that names the trace limit, which is the behaviour of Jolt and not of this feature, so it now says only that the prover gives no proof.
- The spec has no [NEEDS CLARIFICATION] marker. The user chose the layout (an own workspace `jolt/`) and a spec first. One choice took a default: the workspace pins a revision of the branch `whiteout/e2e`, because on 2026-12-18 only that branch builds Akita with Whiteout, and the user input asks for a measurement towards leaf proofs without BN254 pairings, which must be zero-knowledge. The Assumptions section gives the source, and the research must give the rejected options.
- The feature is a build setup, so the requirements name the parts that the user named: the folder `jolt/`, its lock file, the pinned Rust toolchain, the RISC-V targets, the Jolt command-line tool, the `justfile` and CI. They name no crate, type or file inside `jolt/`.
- The numbers have sources: the key hash comes from the Noir test of `token_logic`, and the mDOC numbers come from Table 8 of the Whiteout paper (Apple M4 Max). The spec states the mDOC numbers for scale only. The thread counts and the number of runs in FR-015 are test parameters, not claims.
- The spec has the threat model that constitution X requires.
- The planning changed the spec in five places, and the checklist still passes: FR-003 now pins the crates other than Jolt by the lock file, because Cargo needs the branch that Jolt names (research D4); FR-010 now names the cases of User Story 2; FR-011 now names what a proof shows, because the host fixes the trace length (research D8); scenario 6 now has the nullifier key case of the `arm` library; and the threat model now states the assumptions of Dory and of BlindFold (research D12).
- Number 005: 003 is the parked spec of the TEE indexer, which is not committed (spec 004, checklist).
- On 2026-12-18 the guest moved from Poseidon2 to the SHA-256 statement hash of spec 006, after spec 006 was parked (spec 006, research D13). This changed User Story 2 and its scenario 1, FR-008, SC-002 and two assumptions, and research D7. The checklist still passes: the checks of the guest stay those of the circuit, and the hash values come from a reference that the tests run.
- On 2026-12-18 the code of the feature moved to the branch `heueristik/jolt-workspace` until the prover switch, and only the spec goes on `next`. This changed scenario 4 of User Story 1, SC-001, the Changes to Existing Behaviour and one assumption, plus the cache of research D10. The checklist still passes: the requirements stay the same.
- On 2026-12-18 the plan took the crate layout of arm-risc0 (research D14), and the guest program now returns the public values as its output (research D6). This changed two key entities of the spec. The requirements stay the same.
