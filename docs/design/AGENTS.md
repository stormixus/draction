<!-- Parent: ../AGENTS.md -->
<!-- Generated: 2026-05-02 | Updated: 2026-12-18 -->

# design

## Purpose
In-depth design notes for components large enough to warrant their own document. Referenced from `SPEC.md` (e.g. §6 points to the workflow state machine design here).

## Key Files
| File | Description |
|------|-------------|
| `workflow-state-machine.md` | Per-node state transitions (queued/running/success/failed/skipped), retry semantics, fail-fast policy. Referenced from `SPEC.md` §6 |
| `iced-parity-checklist.md` | The React→iced UI parity checklist (step 1 of the port) |
| `iced-step3-progress.md` | Progress log of the settings-pane port (step 3) |
| `iced-step4-spec.md` | Spec for the overlay window, tray, window behavior and single instance (steps 4–5) |
| `iced-step45-progress.md` | Progress log of steps 4–9: overlay, tray, settings enforcement, Draky Lottie, bundle, robustness, docs |
| `draky-lottie.md` | Korean designer guide for the Draky Lottie asset (markers, canvas, unsupported features) |
| `i18n-glossary.md` | Korean/English wording glossary for the native app's i18n strings |

## For AI Agents

### Working In This Directory
- Unlike ADRs, these documents **are** living — update them when the design they describe changes. Note the change in a "Revisions" section at the bottom rather than rewriting silently.
- Cross-references from `SPEC.md` and code comments use relative paths (`docs/design/workflow-state-machine.md`); keep filenames stable.
- The progress logs (`iced-step3-progress.md`, `iced-step45-progress.md`) are append-only work journals: each sub-step adds an entry with what changed, the test result, the next action and facts learned. Read the tail before starting work; do not rewrite earlier entries.

### Common Patterns
- Mermaid or ASCII diagrams are fine. Avoid binary diagram formats — they don't review well in PRs.

<!-- MANUAL: -->
