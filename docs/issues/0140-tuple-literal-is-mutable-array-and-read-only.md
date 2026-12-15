---
title: "A tuple literal is a mutable `Array`, and the read-only and value collections are not built"
kind: spec-deviation
areas: [library, compiler]
priority: P2
status: open
opened: 2026-11-24
origin: "Decided with the user on 2026-11-24; `specification.md`, \"The second batch's deviations\", decision 3."
related: [429]
---

### What the specification says

§5.1.7 "Tuple Literals" (`newspeak-spec.pdf` p. 26): "Tuple literals are
shallowly immutable." and "*At the moment, tuples are implemented directly as
instances of* `Array` *and therefore mutable. This is a bug*." The book records
the gap as `r[semantics.gap.immutable-array]`.

### What ns-next does

**Read-only and value collections, and `ImmutableArray` as the tuple literal's
class** (decided with the user on 2026-11-24). A tuple literal becomes a
shallowly immutable `ImmutableArray`, and the collections get read-only and
value variants built from seven mixins applied to `Object` and to `Value` alike
(`Collection`, `OrderedCollection`, `IndexedCollection`,
`MutableIndexedCollection`, `GrowableCollection`, `KeyedCollection`,
`MutableKeyedCollection`), with `ImmutableArray`, `ValueArray`, `ImmutableMap`,
`ValueMap`, `ImmutableSet`, `ValueSet`, the views `ReadOnlyArray`, `ReadOnlyMap`
and `ReadOnlySet`, and the conversions `asImmutable`, `asValueArray`,
`asValueMap`, `asValueSet` and `asReadOnly`; `String` stays outside the
hierarchy. The whole hierarchy and where each class lives are
[specification.md](../design/specification.md), "The second batch's deviations",
decision 3; the specification's gap `semantics.gap.immutable-array`.

### Where

- [specification.md](../design/specification.md), "The second batch's
  deviations"
- `r[semantics.gap.immutable-array]`
