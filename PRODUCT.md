_Last updated: 2026-12-15 12:34:43 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# Thinoda

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

Windows (x64/ARM64), macOS (Intel/Apple silicon), Ubuntu (x64/ARM64) and
web/PWA share the Rust editor. The iPhone and iPad hosts are in development,
not equivalent to the browser on iOS. Android is a web target, not a native
package. See [the platform matrix](docs/THINODA-STUDIO.md#platform-contract).

## Users and purpose

One application for working with XMind, MindManager, draw.io and PowerPoint
projects. The goal is two-way **editable** exchange. An exported picture of a
map is not an editable map. Opening a file is not evidence it can be rewritten.

Working assumption: the primary user is an author who receives a file from a
colleague, makes a change and sends something back. The same person may start
from scratch, work offline, move from outline to diagram, and present an
excerpt without publishing the rest of the project.

## Operating constraints

- The full-fidelity working copy is `.thinoda`. Protect source files that were
  converted. Explain what is editable, what is only retained, and what would
  be omitted **before** an irreversible choice.
- One workbook, one history and one recovery identity. Switching views must
  not fork content. Respect existing files, settings, shortcuts and host menus.
- Local editing needs neither an account nor AI. Remote storage and model
  connections are explicit choices. Do not use a user's files as telemetry.
- Read/write scope is per feature, direction and host, not a single marketing
  percentage. Version-specific host acceptance is open until demonstrated.

## Accessibility and inclusion

Preserve keyboard-first creation, editing and navigation; provide an outline
alternative, named actions, visible focus, touch cancellation, scaling, light
and dark presentation, and all ten existing UI languages. WCAG 2.2 AA is a
design target, not a conformance claim. See [Accessibility](ACCESSIBILITY.md).

## Evidence

The [review and delivery plan](docs/THINODA-STUDIO.md) distinguishes code
observations from design hypotheses and untested host behavior. The original
interchange fixtures, native models, app tests and `docs/screenshots` are
product evidence; none certifies another editor's behavior.
