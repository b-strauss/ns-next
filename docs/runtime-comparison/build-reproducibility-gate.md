# A gate that `ns-next build` writes the same bytes twice

Every golden would be built into an image twice, by two processes, from
two different directories, and the two files compared byte for byte. It
serves robustness: an image that depends on a hash map's iteration
order, on an absolute path or on anything else of the building process
is caught at a commit.

## What it would bring

Reproducible images are what make an image a build artifact: a cache
key, a thing two machines can agree on, a file whose change means the
program changed. The specification states it
(`r[image.write.deterministic]`), and the image's module section
records paths relative to the project so that no directory of the
building machine enters the file. A rule of that kind breaks silently:
an iteration over a `HashMap` in a new table of the writer, a path
that slips into a text, a counter that depends on what the process did
before. The existing test would catch the first inside one process for
one world; a gate over every golden across processes and directories
catches all three for every shape of program the suite has.

No failure of this kind is known today.

## What it would cost the running system

Nothing: a test. It adds a second `build` per golden to the gate that
runs it, about the time the `images` group's builds take now.

## Where ns-next stands

- `r[image.write.deterministic]`: "One world writes one byte sequence
  ... whatever order the writer's own tables are kept in, and before
  and after a collection that moved every object. Two worlds a program
  built alike from the same sources write the same bytes too."
- Its test, `writing_one_world_twice_gives_one_byte_sequence`
  (`crates/ns-runtime/tests/image.rs:15654`), writes one hand-built
  world twice, before and after a collection and a move, and a second
  world built alike, in one process.
- The embedded shipped code has its own check
  (`generated_shipped_code_is_reproducible`,
  `crates/ns-runtime/src/shipped_code/mod.rs`), and a committed fixture
  image pins the bytes of one world (`tests/fixtures/golden-image.bin`).
- The `images` group runs every golden through `build` then `load` and
  compares the loaded program's streams
  (`crates/ns-cli/tests/golden_round_trips.rs`); it does not compare
  two builds' bytes.
- An image names each module by its path relative to the project, its
  id and its version (`docs/design/modules.md`); a module on another
  drive than its project is an open issue,
  `docs/issues/0334-a-module-on-another-drive-is-refused.md`.

## What other systems do

Bracha's plan makes it a principle: "Builds are reproducible.
Allocation order, identity hashes and the snapshot format are
deterministic, so building twice gives byte-identical" images
(`prior-art/newspeak/NEW_VM_IMPLEMENTATION_PLAN_2026-11-17.md:353-354`).
Eurasia's build script ends every run by building its genesis and base
images a second time into another directory and comparing them with
`cmp`, failing with "the genesis image is not reproducible"
(`prior-art/eurasia/scripts/genesis.sh:66-76`). Eastasia compares the
images the two VMs write from one heap
(`prior-art/eastasia/scripts/agree.sh`).

## How ns-next could build it

1. In `crates/ns-cli/tests/golden_round_trips.rs`, or a test beside it
   in the same nextest profile: each golden copied into two temporary
   directories of different depth and name, `ns-next build` run in
   each as a process of its own, the two images compared; with and
   without `--strip-source`, under both lowerings.
2. Where the hash seed of the standard library's maps can vary between
   two processes it already does, so two processes are the test of
   iteration order; nothing needs forcing.
3. The test names its rule, `// spec: image.write.deterministic`.
4. A golden whose program edits itself or is a project of several
   modules is included: those are the writers' largest tables.

No code of the runtime changes unless the gate finds a difference.

## Open questions

- Part of the `images` group, or of the commit group for a sample of
  goldens?
- Does the guarantee extend across platforms -- the same bytes from
  Windows, Linux and macOS -- which the header's fingerprint of the
  shipped world would have to allow?
