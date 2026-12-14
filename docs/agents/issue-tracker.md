# Issue tracker: docs/issues/

Issues live as files under `docs/issues/`, one file an issue, never in
GitHub Issues. `docs/issues/TEMPLATE.md` gives a file's name, header and
body by kind; `docs/issues/README.md` is the index of the open ones,
written by `cargo xtask issues` and checked by `cargo xtask issues
--check` in the commit gate. The project skill on filing an issue says
when one is filed, worked on and closed.

## When a skill says "publish to the issue tracker"

Write `docs/issues/<NNNN>-<slug>.md`, the number the highest one plus
one, from `TEMPLATE.md`, then run `cargo xtask issues` to rewrite the
index. A spec a skill writes is not an issue: it goes into the design
document of its aspect under `docs/design/`, and the issue names it.

## When a skill says "fetch the relevant ticket"

Read `docs/issues/<NNNN>-*.md`; "issue 42" is `0042-…`.

## Comments and status

An issue has no comment thread: its body is rewritten to say the current
state. Closing it sets `status: closed`, `closed` and `resolution` in
the header and ends the body with `### Resolution` and `### Rationale`,
in the commit whose work closes it.

## Wayfinding operations

- **Map**: a plan under `docs/superpowers/plans/`
  (`YYYY-MM-DD-HHMM-<name>.md`).
- **Child ticket**: an issue file; the map lists its number.
- **Blocking**: named in the issue's body and its `related` list.
- **Claim**: not recorded; the branch working on it is the claim.
- **Resolve**: close the issue as above and note it in the map.
