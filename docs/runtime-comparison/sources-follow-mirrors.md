# An image built without source for a program that uses the mirrors

`ns-next build --strip-source` would notice a program that reaches
`platform mirrors` and say so, instead of silently producing an image
in which every `source` answers `nil` and every edit is refused. It
serves robustness of deployed images and tooling: a combination that
fails only at run time, in the deployed program, is caught when the
image is built.

## What it would bring

An image built with `--strip-source` runs, "but a program loaded from
it cannot be edited (`<name> has no source text to edit`) and every
`source` answers `nil`" (`docs/design/image-format.md`, "Source"). A
program that uses mirrors only to read names and slots is unaffected.
One that shows source, or edits itself through a MirrorBuilder -- the
programs under `goldens/library/mirror-builder/` are examples -- works
from source, works from a default image, and fails from a stripped one
at the first edit. The builder of the image learns it from a user. A
diagnostic at build time, or a rule that ties the two, moves that to
the moment the choice is made.

Nothing to measure.

## What it would cost the running system

Nothing at run time. At build time, one question about the assembled
application -- whether anything it reaches is the mirrors facet or one
of its classes -- answered during the walk the writer makes anyway. If
the rule were "mirrors imply source", an image of such a program is
larger by its texts, which is the default image's size today.

## Where ns-next stands

- "An image carries its program's source by default": `ns-next build`
  writes each declaration's text, and `--strip-source` leaves the texts
  out (`docs/design/image-format.md:1258-1272`; the header's
  `FLAG_HAS_SOURCE`). The option is independent of what the program
  uses.
- The writer names the shipped world by declaration, so it knows when
  the graph reaches the mirrors module's instance or a class it hands
  out (`docs/design/image-format.md`, "Shipped names").
- `platform mirrors` is a lazy slot of the platform; a started image is
  written before `main:args:`, when a program has usually not touched
  it yet. Whether a program will reach the mirrors is then a property
  of its code -- a send of `mirrors` to the platform -- not of the
  graph.

## What other systems do

Bracha's build design states the rule "Sources follow mirrors": a
platform says whether an image keeps its methods' sources, and the
rule is "with mirrors, sources" -- the runtime without mirrors keeps
none, the runtime with mirrors keeps them, and the packager passes the
platform's answer to the writer
(`prior-art/newspeak/EURASIA_BUILD_AND_DEPLOY_DESIGN_2026-11-21.md:221-226`,
`:479`). There the choice of platform makes both decisions at once;
there is no separate option.

## How ns-next could build it

1. Decide what "uses the mirrors" means for a started image: the
   compiled code of the program's modules contains a send of `mirrors`
   (a static, conservative test over the code table the writer already
   walks), or the graph reaches the facet.
2. `ns-next build --strip-source` on such a program prints a warning
   naming the first module that sends `mirrors`, or refuses with exit
   status 2 unless a second option confirms it, as the decision goes.
3. The image format is unchanged; the specification's rule for writing
   an image gains the diagnostic if it is a refusal
   (`r[image.write.refusals]` lists what the writer refuses).
4. Tests in `crates/ns-cli/tests/`: a mirror-builder golden built
   stripped produces the diagnostic; a program without mirrors builds
   stripped silently.

It touches no invariant; the loader's treatment of source -- never
parsed, resolved or run at load -- stays.

## Open questions

- A warning, a refusal, or no option at all: source kept exactly when
  the program can reach the mirrors?
- Is a static send of `mirrors` the test, given that a program can
  receive a mirror from another module?
- Should a stripped image's mirrors still answer names and structure,
  as today, or should stripping remove the facet altogether?
