# 0004. Release cadence and rollback

- **Status:** accepted, 2026-11-19 (D21); amended 2026-11-28 (the release
  train, below)

## Decision

A version ships only when the installed app or the CLI changes. Test, CI
and docs-only pull requests merge unreleased and ride the next app release,
with no version bump and no CHANGELOG entry of their own. GitHub keeps two
releases: Latest and the one before it. When a release is published, the
oldest is deleted; every tag is kept.

## Why

Each release costs a reader an update and costs the maintainer a QA pass,
so one that changes nothing a reader installs is pure cost. The previous
release stays downloadable as the way back: About's Go back offers it, and
a reader can install it by hand. Tags stay so every published version can
still be rebuilt from its source.

## Consequences

- [`RELEASING.md`](../../RELEASING.md) carries the procedure, including the
  housekeeping step.
- `.github/workflows/pages.yml` deploys the site on a merge to `main` that
  touches `site/**` only while the site's version is the published one
  (`tools/release/site_version_gate.py`), so site corrections go out at once
  and an unreleased version never appears there.

## Amendment, 2026-11-28: the release train

Feature releases go out at most once every 14 days. Work keeps merging to
`main` unreleased in between, as before. A fortnight in which nothing a
reader installs changed is skipped.

A fix that can't wait ships at once, as a patch release, whatever the
train's date: a fix for lost or damaged reader data, for wrong scripture
text, for a crash or a failure to start, for a broken install or update, or
for a security advisory that reaches the shipped app.

### Why

Each release costs every reader an update prompt, and the app shipped 26
releases in November 2026. That pace suits a single tester and wears out a
stranger.

### What stands

Everything above: a version ships only when the app or the CLI changes,
GitHub keeps two releases, every tag is kept, and the site deploys only
while its version is the published one.
