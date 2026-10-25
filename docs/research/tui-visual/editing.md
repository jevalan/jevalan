# Editing and multiline input

Status: T07 pending, gated by T05. No product changes or dependency downloads were made.

## Static baseline

The existing inspector stores a typed `Campo` value and its edit string. While editing, Enter confirms into the draft and Esc cancels; Backspace removes the final Rust `char`, and character events append. Arrow keys do not move a cursor, and Enter cannot insert a newline. The displayed value is truncated by `recorta()` at 80 characters. Static source review found no cursor or paste behavior on this path.

`jevalan-edit` already owns validation, draft semantics and patch-based save. A text widget must only return a `String`; it must not save or replace the existing validation path. Ctrl+Enter must confirm, Esc must cancel, Enter must insert a newline, and arrows must move the cursor. Cancel must leave the original unchanged; confirmation must return exact multiline Unicode text.

## Candidate

`ratatui-textarea 0.9.3` is compatible-declared with checked-out Ratatui core 0.1.2/widgets 0.3.2. It was not fetched or compiled. See `candidates.md` for published requirements and sources. T07 depends on T05 and crate-download authorization. No implementation, test, or validation claim is made.
