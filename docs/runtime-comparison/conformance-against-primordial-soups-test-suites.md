# Conformance against Primordial Soup's own test suites

ns-next would gain an oracle its own authors did not write: the test
suites of the canonical implementation, run on ns-next, each test's
outcome held to the outcome the canonical implementation gives, and every
difference named with the rule or decision behind it. It serves
specification conformance first -- where the specification is silent the
canonical implementation decides -- and robustness.

## What it would bring

Every golden under `goldens/` is a program written for ns-next whose
outcome was judged right when it was recorded (`docs/design/README.md`,
"The goldens"). The suites Primordial Soup ships state what its kernel,
its access control, its weak structures, its collections and its mirrors
do, in several hundred small tests written with the language's reference
kernel: `KernelTests.ns`, `AccessModifierTesting.ns`,
`KernelWeakTests.ns`, `CollectionsTesting.ns`, and, as far as ns-next's
mirror API reaches them, `ActivationMirrorTesting.ns` and the mirror
suites, later `ActorsTesting.ns` (`prior-art/primordialsoup/newspeak/`).
`Kernel.ns` and `CollectionsFactory.ns` take that kernel's API, selectors
and behaviour (`docs/design/core-library.md`, "The kernel completed to
Primordial Soup's core API"), so each test either passes or fails for one
of three reasons: a rule of ns-next's specification that differs on
purpose, a decision recorded in a design document, or a defect. A file
of expected differences makes the first two visible in one place and the
third impossible to overlook.

Nothing was measured: how many of the tests pass on ns-next today is
unknown until they run.

## What it would cost the running system

Nothing: the suites are test programs, run by a gate. A program that
does not run them pays no instruction, no byte of the binary and no
start-up time. Only if running them needed members the shipped core
library lacks would the embedded shipped code grow, by those members'
compiled size; a runner with Minitest's protocol is a Newspeak module of
the test tree, not of the shipped library, and `CLAUDE.md` allows a
widening of the platform only on demand.

## Where ns-next stands

- The suites are in the tree as upstream's verbatim copies and are held
  to parsing only: `corpus/modules/KernelTests.ns`,
  `AccessModifierTesting.ns`, `CollectionsTesting.ns`, `ActorsTesting.ns`,
  `ActivationMirrorTesting.ns` and their configurations
  (`parse-corpus corpus/modules`, the commit gate).
- `corpus/runnable.toml` runs the modules that run end to end; none of
  the test suites is among them.
- The goldens under `goldens/library/` pin the kernel's behaviour as
  ns-next's own programs. The decided differences from Primordial Soup
  are spread over `docs/design/core-library.md` (the numeric tower's
  decisions, "No double-dispatch selectors", the strings) and the
  specification's appendix; no one list holds them against tests.
- A trial run on 2026-12-01 ran Primordial Soup's own `Minitest.ns` and
  suites, copied unchanged from `prior-art/primordialsoup/newspeak/` into
  a scratch project, under a runner of its own: the configurations'
  `manifest KernelTests` is a unary send to the manifest, which answers
  only `at:`, so the runner instantiates each suite itself; Minitest's
  slot `platform actors Promise` needs a stub, its synchronous `step`
  needing no actor. Minitest itself needed `Message selector:arguments:`
  and a `sendTo:` that takes a String selector, both since built (PR
  #16). KernelTests ran 268 of 317 green, KernelWeakTests 27 of 28,
  CollectionsTesting 65 of 65, AccessModifierTesting 87 of 87,
  MinitestTests 11 of 12 (the asynchronous run, which needs actors).
  Of the KernelTests failures, the four of `Message` are fixed (PR #16)
  and the rest are decided differences -- `1.5` a Float, a NaN equal to
  a NaN, `'foo' = #foo` false, a String's `printString` in single
  quotes, Strings of code points, `String withAll:` of code points, the
  UTF-8 conversions renamed, the typed accessors on `DataView`, no
  double-dispatch selectors, `Array new` and `ByteArray new` answering
  an empty one, an integer an element of a `ByteArray`'s searches, a
  radix number without a leading `-` (`r[lex.number.radix]`), a subclass
  of `Array`, `ByteArray` or `String` allowed and holding no elements,
  a Symbol refused as a weak key. `testExceptionTypeMatch4`, an `on:do:`
  naming no class, failed on the `handles:` the search sent it; such a
  handler is now passed by, as Primordial Soup passes it (decided with
  the user on 2026-12-01). Neither Primordial Soup nor the canonical
  implementation has an `ExceptionSet`, and no suite asks for one. The
  `-16r12` spelling both implementations accept stays
  refused, the language server warning at it with its fix (decided with
  the user on 2026-12-01; `docs/design/editor-support.md`, "A radix
  number's sign"). MirrorTesting (its model's `transient` slots written
  `lazy`) ran 20 of 65 green and MirrorBuilderTesting 9 of 79, short of
  Primordial Soup's mirror API (`header`, a method's `literals` and
  `selectors`, `applyToObject`, `evaluate:` and more); TimeTests need
  `DateTime`, RandomTests `platform random`, ActivationMirrorTesting
  `ActivationMirror` and `ClosureMirror`, ActorsTesting the actors.

## What other systems do

Eurasia runs Primordial Soup's suites on Primordial Soup and on itself
and compares each test's outcome
(`prior-art/eurasia/scripts/kernel-tests.sh`). A difference that
`prior-art/eurasia/docs/EXPECTED_DIFFERENCES.md` does not list fails the
run, and a listed difference that agrees again is reported, so the list
cannot go stale. Each row names the test, what each VM answers and why
-- `Number>>=` with a non-number, the comparison with a `Fraction`
argument, the identity hash (`EXPECTED_DIFFERENCES.md:64`). Its gates
keep negative controls beside the comparisons: a replay log with one
printed line altered must be reported as diverging
(`prior-art/eurasia/scripts/replay-tests.sh:9`), which shows the check
detects what it is there for. Eastasia holds itself to Eurasia the same
way and adds the byte comparison of images and replay
(`prior-art/eastasia/scripts/agree.sh`).

## How ns-next could build it

1. A runner in Newspeak with the protocol the suites expect of Minitest
   (a context per test method, `assert:`, `assert:equals:`,
   `should:signal:`), kept beside the suites, outside the shipped
   library.
2. The suites as a project in a directory of their own, taken from
   `prior-art/primordialsoup/newspeak/` -- a licensing decision, as
   `CLAUDE.md` says copying out of `prior-art/` is -- or run from
   `corpus/modules/` where the copy there is the same text.
3. Primordial Soup's outcomes recorded once per test into a file beside
   the suites (pass, fail, the error's class), so that no gate needs
   Primordial Soup built.
4. A test in `crates/ns-cli/tests/` that runs each suite under both
   lowerings and holds every test's outcome to the record, except the
   tests an expected-differences file names; each entry there names an
   `r[...]` rule or a design document's section, and the test fails for
   an entry that agrees again.
5. A negative control: a record with one outcome altered must fail the
   test, and with the collector's clearing disabled by a test-only
   switch the weak suite is required to fail.

It touches no invariant of `CLAUDE.md` and no image. A difference that
proves a defect is fixed under "Program outcomes are pinned, not
re-derived"; one that is a decision gains its line in the
specification's appendix if it has none.

## Open questions

- May the suites be copied out of `prior-art/primordialsoup/` into the
  tested tree, or do they run from the corpus copy?
- Does the runner live with the tests, or does the shipped library gain
  a testing facet a program can use too?
- Which gate runs them: the commit group, or a profile of its own as the
  benchmarks have?
- Is a difference in which ns-next follows Primordial Soup where
  Bracha's specification says otherwise recorded as an adopted rule, or
  fixed towards the specification?
