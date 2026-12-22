# 0010. Two hand checks per release

- **Status:** accepted, 2026-12-22. Replaces [0005](0005-qa-issues.md).

## Decision

Each release gets one QA issue, "QA: X.Y.Z", with two checks the maintainer
does by hand:

1. On Windows, update from the previous release with the app's own update.
2. Restore a backup of a real install into a clean profile.

A release's own changes get automated tests, not a hand check. What no
automated test covers is listed in the issue under "Known gaps".

When a new QA issue opens, the previous one closes as superseded, with a
comment pointing at the new one. Nothing is rolled over into the new issue.

## Why

0005 asked for four standing checks and one more per change. From its
adoption to 2.40.0, eleven QA issues had one box ticked between them: a
list that long isn't run, and an open list looks like a check that was
made.

These two stay because no automated check does them, and because they guard
the reader's own notes. The upgrade jobs run the installers themselves, and
the GUI checks' updater never installs what it downloads, so neither clicks
**Update now** in a published build and sees it come back. The backup tests
use made-up data, never a real library.

Restarting with two passages open and an unsaved note is GUI checks 65 and
77, on Linux and Windows. The menus' and dialogs' keyboard use has GUI
checks too, but Tab's order through the whole page and a focus ring that
can always be seen don't: that's a known gap, and so is the Linux app's own
update.

## Consequences

- [`RELEASING.md`](../../RELEASING.md)'s last step has the two checks' exact
  words and opens the issue.
- A change that can't be tested automatically says so in its pull request,
  so the release can list it as a known gap.
