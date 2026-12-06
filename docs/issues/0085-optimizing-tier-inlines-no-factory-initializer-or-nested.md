---
title: "The optimizing tier inlines no factory, initializer or nested class's accessor"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-12-05
origin: "2026-12-05."
related: [49, 90]
---

### What is slow or unexplained

**The optimizing tier inlines no factory, initializer or nested class's
accessor** (2026-12-05). The snapshot tree records each as a callee no plan
takes (`tree.rs`, `CalleeFacts::Other`), so an instantiation in optimized code
is a send of the factory, and its initializers run through the initializer cell
([dispatch.md](../design/dispatch.md), "The initializer cell"): the object's
allocation and its slots' initialization stay out of the copy's graph, where
escape analysis ([issue
49](0049-the-optimizing-tier-has-no-escape-analysis-and.md)) and the allocation
folding of "Further JIT techniques" ([issue
90](0090-five-families-of-jit-techniques-beyond-the-stages.md)) would want them.
Splay's `Leaf withTag:`, `Som`'s `Vector new:` and CD's `Vector2D x:y:` are the
programs' hot instantiations.

### Where

- [dispatch.md](../design/dispatch.md), "The initializer cell"
- `tree.rs`
- `CalleeFacts::Other`
