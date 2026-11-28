# Identity hashes spread before they index a table

ns-next's identity-keyed tables would compute a bucket from a mixed hash
instead of from the low bits of a counter, so that keys whose hashes
were drawn in a regular rhythm no longer fall into the same few buckets.
It serves performance of `IdentityMap`, `WeakMap` and every table keyed
by an object that is no value.

## What it would bring

An object's identity hash is the next value of a counter, drawn when
the hash is first asked for (`r[runtime.memory.identity-hash]`;
`crates/ns-runtime/src/heap.rs:2843-2857`, `allocate_identity_hash`).
The tables index with its low bits: `WeakMap` probes linearly from
`1 + (key identityHash bitAnd: mask)`
(`crates/ns-runtime/core-library/Kernel.ns:6963`, `:7008`), and
`IdentityMap` from `key identityHash \\ tableSize + 1`
(`crates/ns-runtime/core-library/platform/CollectionsFactory.ns:1461`,
`:1489`).

Consecutive hashes spread perfectly when one table takes every key in
turn. They cluster when a program hashes its objects in a rhythm: a loop
that puts one object into each of four identity maps per turn gives each
map keys whose hashes are congruent modulo 4, so each map uses a quarter
of its buckets; a rhythm of 16 leaves a sixteenth. With linear probing
the occupied buckets then form runs, and a lookup walks a run. The
drawing on first request does not prevent this -- it replaces the rhythm
of allocation by the rhythm of first requests, which a loop makes just
as regular.

Eurasia measured the effect with hashes taken from its allocation
sequence: the raw number "clustered objects allocated in a regular
rhythm in tables that mask the low bits (WeakMap made the typechecker
tests five times slower)"
(`prior-art/eurasia/docs/EXPECTED_DIFFERENCES.md:64`). On ns-next
nothing was measured; an identity-keyed workload with such a rhythm is
the first step, and whether any benchmark program has one is unknown.

## What it would cost the running system

One multiplication and one shift per lookup and per insertion, at the
point where the bucket is computed, if the tables mix; about one
nanosecond on a path that already makes a send for `identityHash` and
reads a table. If instead the hash itself is mixed when drawn, the
lookups cost nothing and the draw costs the mixing once per hashed
object. Either way no memory per object, no change to the header word's
22 bits (`crates/ns-runtime/src/heap/header.rs:18`), and no change to an
image's bytes for the first variant. The second variant changes which
hashes a fresh object gets, so a table written to an image by an older
binary would still be valid -- hashes are stored per object -- while
goldens that print an identity hash would change.

## Where ns-next stands

- The counter: `Heap::allocate_identity_hash`, wrapping to 1 at
  `IDENTITY_HASH_LIMIT`, 2^22; after the wrap hashes repeat, "which a
  hash need not be" unique (`crates/ns-runtime/src/heap.rs:2859-2865`).
- The tables: `WeakMap` in `Kernel.ns`, a power-of-two table with a
  mask; `IdentityMap` in `CollectionsFactory.ns`, the probe written out
  with `identityHash` and `==`
  (`CollectionsFactory.ns:1337-1340`).
- A value answers its `hash` as its identity hash (`Value>>identityHash`,
  `Kernel.ns:2268`), so a `SmallInteger` key's bucket is the integer's
  low bits; a `Map` keyed by integers that share a stride clusters the
  same way through `key hash \\ tableSize` (`CollectionsFactory.ns:1356`).
- No microbenchmark under `benchmarks/micro/` exercises an identity
  table with keys hashed in a rhythm.

## What other systems do

Eurasia passes the sequence number through a fixed bijection on 62-bit
numbers that spreads the high bits into the low ones, the finalizer of
splitmix64, so that distinct objects keep distinct hashes and "hash
tables masking the low bits do not cluster objects allocated in a
regular rhythm"
(`prior-art/eurasia/crates/eurasia-core/src/natives.rs:1330-1345`).
Eastasia draws the hash on first request from a counter per actor and
keeps that function
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:94-97`). Both mix
when the hash is made, so every table, the library's and a program's
own, gets spread hashes.

## How ns-next could build it

1. A microbenchmark under `benchmarks/micro/`: several identity maps
   filled in rotation, then looked up; measured as the
   `measuring-performance` method prescribes, before anything changes.
2. One of two places for the mix, a decision:
   - in the hash: `objectHash:`'s leaf answers a bijection of the
     counter's value within 22 bits (a multiplication by an odd constant
     modulo 2^22 is one), the header still storing what the program
     sees;
   - in the tables: `IdentityMap`, `WeakMap`, and `Map` and `Set` for
     their `hash`, multiply by an odd constant and take the high bits
     before the mask.
3. `r[runtime.memory.identity-hash]` states what a program may rely on;
   if the hash's values change, the rule and every golden printing one
   change with it, each new output established as right first.

The invariants it touches: an image stores each hashed object's hash and
the decoder moves the counter past the largest, which holds for a
bijection as long as the counter, not the mixed value, is what the
loader advances; the JIT reads no hash. Tests: the microbenchmark's
outcome file, a unit test that the bijection is one over the whole
22-bit range, the collection goldens.

## Open questions

- Mix in the hash, so that a program's own tables gain too, or in the
  shipped tables only, so that no observable hash changes?
- Should `Map` and `Set` mix `hash` as well, given that integer keys
  with a stride cluster the same way?
- Is 22 bits of hash, after which tables of more than about four
  million identity keys degrade, still the right width for the header
  word?
