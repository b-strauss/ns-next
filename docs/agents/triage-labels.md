# Triage labels

ns-next's issues carry no labels, and `cargo xtask issues --check`
refuses any header field `docs/issues/TEMPLATE.md` does not name. The
five roles map onto the header as follows.

| Role              | In `docs/issues/`                                      |
| ----------------- | ------------------------------------------------------ |
| `needs-triage`    | not used: an issue is filed with `kind` and `priority` |
| `needs-info`      | not used: an open question is `kind: design-question`  |
| `ready-for-agent` | not used: every open issue is specified when filed     |
| `ready-for-human` | not used                                               |
| `wontfix`         | `status: closed`, `resolution: "won't fix: …"`, with   |
|                   | `### Resolution` and `### Rationale` saying why        |

A skill that asks to apply a role that is not used does nothing for it.
