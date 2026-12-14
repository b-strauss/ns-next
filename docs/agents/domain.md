# Domain docs

How the engineering skills consume ns-next's domain documentation when
exploring the codebase. The repository is single-context.

## Before exploring, read these

- **`docs/design/README.md`**, the map of the living design documents,
  and the document of the aspect you are about to work in.
- **`GLOSSARY.md`** at the repository root, if it exists.

If `GLOSSARY.md` does not exist, proceed silently. The `/domain-modeling`
skill creates it lazily when terms actually get resolved.

## No ADRs

ns-next keeps no `docs/adr/`. A decision goes into the living design
document of its aspect under `docs/design/`, never into a dated ADR.
Where the domain-modeling skill would write an ADR, it updates that
document instead.

## Use the glossary's vocabulary

When your output names a domain concept (in an issue title, a refactor
proposal, a hypothesis, a test name), use the term as defined in
`GLOSSARY.md` and the design documents. Don't drift to synonyms they
avoid.

If the concept you need isn't defined yet, that's a signal: either you're
inventing language the project doesn't use (reconsider) or there's a real
gap (note it for `/domain-modeling`).

## Flag design-document conflicts

If your output contradicts a decision in `docs/design/` or a rule of the
specification (`docs/spec/`), surface it explicitly rather than silently
overriding it:

> _Contradicts `execution.md`, "The code zone", but worth reopening
> because…_
