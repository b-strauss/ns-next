//! The install's prediction of every chain its commit re-applies, made
//! before the commit begins: the commit cannot be undone once it starts,
//! so whatever must refuse the install has to be decided on the chains the
//! commit will build, not on the ones it replaces. Each class object the
//! commit re-applies is predicted level by level -- the mixin, the key
//! `level_names` names the level by and the enclosing object -- with its
//! chain's value facts folded by the same `ValueFacts::over` that
//! `Mutator::apply_mixin` calls, and a debug build holds the prediction to
//! the chains the commit built (`verify_against_commit`;
//! `docs/design/liveness-and-reflection.md`, "The complete install").

use std::rc::Rc;

use super::LevelKey;
use super::superclasses::Reparenting;
use crate::hash::IdentityMap;
use crate::heap::{ClassReference, Heap, MixinId, ObjectReference};
use crate::interpreter::Mutator;
#[cfg(debug_assertions)]
use crate::interpreter::instantiate::CurrentView;
use crate::interpreter::instantiate::ValueView;
use crate::mixin::{Mixin, ValueFacts};
use crate::types::Value;

/// One level of a predicted chain.
#[derive(Clone)]
pub(super) struct PredictedLevel<'gc> {
    /// The mixin the level will apply.
    pub(super) mixin: Rc<Mixin>,
    /// The key `level_names` will name the level by.
    pub(super) key: LevelKey,
    /// The level's enclosing object (`Heap::class_enclosing`).
    pub(super) enclosing: Option<ObjectReference<'gc>>,
}

/// The chain the commit builds for one class object it re-applies.
pub(super) struct PredictedClass<'gc> {
    /// Every level of the chain, root first, the class object's own last.
    pub(super) levels: Vec<PredictedLevel<'gc>>,
    /// The value facts of the class object's new application.
    pub(super) facts: ValueFacts,
    /// The enclosing object of the class object's declaration scope, as
    /// `ValueView::declaration_enclosing` answers it.
    pub(super) declaration_enclosing: Option<Option<ObjectReference<'gc>>>,
}

/// A `PredictedClass` for each position of the commit's `classes`.
pub(super) struct Prediction<'gc> {
    classes: Vec<PredictedClass<'gc>>,
    positions: IdentityMap<usize, usize>,
}

/// What the prediction is made from: the commit's own inputs, and the
/// classes predicted so far, by position.
struct Predictor<'a, 'gc> {
    mutator: &'a Mutator<'gc>,
    classes: &'a [ClassReference<'gc>],
    class_positions: &'a IdentityMap<usize, usize>,
    reparentings: &'a [Reparenting<'gc>],
    reparented: &'a IdentityMap<usize, usize>,
    fresh_by_id: &'a IdentityMap<MixinId, Rc<Mixin>>,
    predicted: Vec<Option<PredictedClass<'gc>>>,
}

/// What a class contributes to a level whose clause names it: the mixin
/// its application applies, with the mixin's id, its enclosing object and
/// the declaration it is the class of.
struct NamedClass<'gc> {
    mixin: Rc<Mixin>,
    mixin_id: MixinId,
    enclosing: Option<ObjectReference<'gc>>,
    declaration: MixinId,
}

/// Predicts every chain the commit of an install re-applies, as
/// `Mutator::reapply` will build it from the same arguments, before
/// anything is replaced: in `reapply_order`, so that every class a chain is
/// built over -- its superclass and the classes its levels' clauses name
/// -- is predicted first. A level of a class outside `classes` is read from
/// the heap, which the commit leaves as it is, and the value facts of a
/// chain below its first such level are those its application recorded.
pub(super) fn predict<'gc>(
    mutator: &Mutator<'gc>,
    classes: &[ClassReference<'gc>],
    class_positions: &IdentityMap<usize, usize>,
    reparentings: &[Reparenting<'gc>],
    reparented: &IdentityMap<usize, usize>,
    fresh_by_id: &IdentityMap<MixinId, Rc<Mixin>>,
) -> Prediction<'gc> {
    let mut predictor = Predictor {
        mutator,
        classes,
        class_positions,
        reparentings,
        reparented,
        fresh_by_id,
        predicted: (0..classes.len()).map(|_| None).collect(),
    };
    for position in mutator.reapply_order(classes, class_positions, reparentings, reparented) {
        let class = predictor.class(position);
        predictor.predicted[position] = Some(class);
    }
    Prediction {
        classes: predictor
            .predicted
            .into_iter()
            .map(|class| class.expect("internal: the order takes every position"))
            .collect(),
        positions: class_positions.clone(),
    }
}

impl<'gc> Predictor<'_, 'gc> {
    fn heap(&self) -> &Heap<'gc> {
        self.mutator.heap()
    }

    /// The current version of the mixin `id` once the commit has replaced
    /// the versions: the fresh one, or the one the heap holds.
    fn current_version(&self, id: MixinId) -> Rc<Mixin> {
        self.fresh_by_id
            .get(&id)
            .cloned()
            .or_else(|| self.heap().mixin(id))
            .expect("internal: a registered mixin has a row")
    }

    /// `class`'s prediction when the commit re-applies it.
    fn predicted_of(&self, class: ClassReference<'gc>) -> Option<&PredictedClass<'gc>> {
        let position = self
            .class_positions
            .get(&self.heap().object_identity_key(class))?;
        Some(
            self.predicted[*position]
                .as_ref()
                .expect("internal: a class is predicted after what it is built over"),
        )
    }

    /// The declaration the class object whose own level has `key` is the
    /// class of once the commit is made, as `Heap::class_declaration`
    /// will answer it: the body-less declaration whose last clause added
    /// the level, or the level's own mixin.
    fn declaration_of(&self, key: &LevelKey) -> MixinId {
        match key.clause {
            Some((declaration, index)) => {
                let version = self.current_version(declaration);
                if !version.has_body && index + 1 == version.mixin_applications.len() {
                    declaration
                } else {
                    key.mixin
                }
            }
            None => key.mixin,
        }
    }

    /// What `class` gives a level whose clause names it, once the commit
    /// has re-applied it if it re-applies it at all.
    fn named(&self, class: ClassReference<'gc>) -> NamedClass<'gc> {
        if let Some(predicted) = self.predicted_of(class) {
            let top = predicted
                .levels
                .last()
                .expect("internal: a predicted chain has its own level");
            return NamedClass {
                mixin: Rc::clone(&top.mixin),
                mixin_id: top.key.mixin,
                enclosing: top.enclosing,
                declaration: self.declaration_of(&top.key),
            };
        }
        let (application, key) = self.mutator.level_key(class);
        NamedClass {
            mixin: Rc::clone(&application.mixin),
            mixin_id: key.mixin,
            enclosing: self.heap().class_enclosing(class),
            declaration: self.declaration_of(&key),
        }
    }

    /// `class`'s chain after the commit, root first, with its value facts:
    /// the levels the commit leaves read from the heap, down to the first
    /// class it re-applies, whose prediction holds the rest.
    fn chain_of(&self, class: ClassReference<'gc>) -> (Vec<PredictedLevel<'gc>>, ValueFacts) {
        if let Some(predicted) = self.predicted_of(class) {
            return (predicted.levels.clone(), predicted.facts);
        }
        let heap = self.heap();
        let facts = ValueFacts::of_application(
            &heap
                .class_application(class)
                .expect("internal: a chain's levels are class objects with an application"),
        );
        let mut left = Vec::new();
        let mut level = Some(class);
        let mut levels = Vec::new();
        while let Some(current) = level {
            if let Some(predicted) = self.predicted_of(current) {
                levels = predicted.levels.clone();
                break;
            }
            let (application, key) = self.mutator.level_key(current);
            left.push(PredictedLevel {
                mixin: Rc::clone(&application.mixin),
                key,
                enclosing: heap.class_enclosing(current),
            });
            level = heap.class_superclass(current);
        }
        levels.extend(left.into_iter().rev());
        (levels, facts)
    }

    /// Appends `level` to a chain whose facts are `facts`, folding them
    /// as `Mutator::apply_mixin` will.
    fn push_level(
        &self,
        levels: &mut Vec<PredictedLevel<'gc>>,
        facts: &mut Option<ValueFacts>,
        level: PredictedLevel<'gc>,
    ) {
        let is_value_mixin = self.mutator.is_value_mixin(&level.mixin);
        *facts = Some(ValueFacts::over(
            facts.as_ref(),
            &level.mixin,
            is_value_mixin,
        ));
        levels.push(level);
    }

    /// Appends the levels `nested::build_applied_levels` builds for the
    /// clauses `applied` of the declaration `declaration`: each the named
    /// class's own mixin, in the named class's enclosing object.
    fn push_applied(
        &self,
        levels: &mut Vec<PredictedLevel<'gc>>,
        facts: &mut Option<ValueFacts>,
        declaration: MixinId,
        applied: &[(usize, Value<'gc>)],
    ) {
        for (index, applied_class) in applied {
            let named = self.named(
                applied_class
                    .as_object()
                    .expect("internal: every applied class is a class object"),
            );
            self.push_level(
                levels,
                facts,
                PredictedLevel {
                    mixin: named.mixin,
                    key: LevelKey {
                        mixin: named.mixin_id,
                        clause: Some((declaration, *index)),
                        named: named.declaration,
                    },
                    enclosing: named.enclosing,
                },
            );
        }
    }

    /// The prediction of `classes[position]`, everything it is built over
    /// predicted already.
    fn class(&self, position: usize) -> PredictedClass<'gc> {
        let class = self.classes[position];
        let heap = self.heap();
        let reparenting = self
            .reparented
            .get(&heap.object_identity_key(class))
            .map(|index| &self.reparentings[*index]);
        let below = match reparenting {
            Some(reparenting) => Some(reparenting.superclass),
            None => heap.class_superclass(class),
        };
        let (mut levels, mut facts) = match below {
            Some(superclass) => {
                let (levels, facts) = self.chain_of(superclass);
                (levels, Some(facts))
            }
            None => (Vec::new(), None),
        };
        let (own, declaration_enclosing) = match reparenting {
            // The class object becomes the level of its declaration's last
            // clause (`Mutator::reparent_body_less`), the other clauses'
            // levels built anew below it.
            Some(reparenting) if reparenting.becomes_body_less => {
                let Some(((last_index, last_applied), others)) = reparenting.applied.split_last()
                else {
                    unreachable!("internal: a body-less declaration writes a `<:` clause");
                };
                self.push_applied(&mut levels, &mut facts, reparenting.declaration, others);
                let named = self.named(
                    last_applied
                        .as_object()
                        .expect("internal: every applied class is a class object"),
                );
                let scope_enclosing = reparenting
                    .previous_scope
                    .map_or_else(|| heap.class_enclosing(class), |scope| scope.enclosing);
                (
                    PredictedLevel {
                        mixin: named.mixin,
                        key: LevelKey {
                            mixin: named.mixin_id,
                            clause: Some((reparenting.declaration, *last_index)),
                            named: named.declaration,
                        },
                        enclosing: named.enclosing,
                    },
                    Some(scope_enclosing),
                )
            }
            // The declaration's fresh version over its `<:` levels, built
            // anew; a body-less declaration's class object that gains a
            // body takes its declaration's scope as its own
            // (`Mutator::gain_a_body`).
            Some(reparenting) => {
                self.push_applied(
                    &mut levels,
                    &mut facts,
                    reparenting.declaration,
                    &reparenting.applied,
                );
                let enclosing = match reparenting.previous_scope {
                    Some(scope) => scope.enclosing,
                    None => heap.class_enclosing(class),
                };
                (
                    PredictedLevel {
                        mixin: self.current_version(reparenting.declaration),
                        key: LevelKey {
                            mixin: reparenting.declaration,
                            clause: None,
                            named: reparenting.declaration,
                        },
                        enclosing,
                    },
                    None,
                )
            }
            None => {
                let (_, key) = self.mutator.level_key(class);
                let declaration_enclosing = heap
                    .class_declaration_scope(class)
                    .map(|scope| scope.enclosing);
                let level = match self.mutator.named_and_reapplied(
                    class,
                    self.class_positions,
                    self.reparented,
                ) {
                    // The level applies what its named class applies now,
                    // in that class's context.
                    Some(named) => {
                        let named = self.named(named);
                        PredictedLevel {
                            mixin: named.mixin,
                            key: LevelKey {
                                mixin: named.mixin_id,
                                clause: key.clause,
                                named: named.declaration,
                            },
                            enclosing: named.enclosing,
                        }
                    }
                    None => PredictedLevel {
                        mixin: self.current_version(key.mixin),
                        key,
                        enclosing: heap.class_enclosing(class),
                    },
                };
                (level, declaration_enclosing)
            }
        };
        self.push_level(&mut levels, &mut facts, own);
        PredictedClass {
            levels,
            facts: facts.expect("internal: a chain has its own level"),
            declaration_enclosing,
        }
    }
}

impl<'gc> Prediction<'gc> {
    /// The prediction of `class`, when the commit re-applies it.
    fn predicted_class(
        &self,
        heap: &Heap<'gc>,
        class: ClassReference<'gc>,
    ) -> Option<&PredictedClass<'gc>> {
        let position = self.positions.get(&heap.object_identity_key(class))?;
        self.classes.get(*position)
    }

    /// The classes as the commit will leave them, for the value predicate
    /// (`instantiate::is_a_value_in`): a class the commit re-applies
    /// answered from the prediction, every other one from `heap`, which
    /// the commit does not change for it.
    #[cfg_attr(
        not(debug_assertions),
        allow(dead_code, reason = "the refusals decided on it come next")
    )]
    pub(super) fn view<'a>(&'a self, heap: &'a Heap<'gc>) -> PredictedView<'a, 'gc> {
        PredictedView {
            prediction: self,
            heap,
        }
    }

    /// Holds the prediction to the chains the commit built: for each of
    /// `classes`, every level's key, mixin and enclosing object, its
    /// declaration scope's enclosing object and its application's value
    /// facts. A difference is a misreading of the commit in `predict`,
    /// which every refusal decided on the prediction would inherit.
    #[cfg(debug_assertions)]
    pub(super) fn verify_against_commit(
        &self,
        mutator: &Mutator<'gc>,
        classes: &[ClassReference<'gc>],
    ) {
        let heap = mutator.heap();
        let same_object = |first: Option<ObjectReference<'gc>>,
                           second: Option<ObjectReference<'gc>>| {
            match (first, second) {
                (Some(first), Some(second)) => first.same(second),
                (None, None) => true,
                _ => false,
            }
        };
        for (position, class) in classes.iter().enumerate() {
            let predicted = &self.classes[position];
            let name = heap.class_display_name(*class);
            let mut chain = Vec::new();
            let mut level = Some(*class);
            while let Some(current) = level {
                chain.push(current);
                level = heap.class_superclass(current);
            }
            chain.reverse();
            let keys = mutator.chain_level_keys(*class);
            assert!(
                keys.len() == predicted.levels.len(),
                "internal: the install predicted {} levels of {name}, and the commit built {}",
                predicted.levels.len(),
                keys.len()
            );
            for (index, ((level, (application, key)), expected)) in
                chain.iter().zip(&keys).zip(&predicted.levels).enumerate()
            {
                assert!(
                    *key == expected.key,
                    "internal: the install predicted level {index} of {name} as {:?}, and the \
                     commit built {key:?}",
                    expected.key
                );
                assert!(
                    Rc::ptr_eq(&application.mixin, &expected.mixin),
                    "internal: the install predicted level {index} of {name} to apply a version \
                     of {}, and the commit applied one of {}",
                    expected.mixin.name,
                    application.mixin.name
                );
                assert!(
                    same_object(heap.class_enclosing(*level), expected.enclosing),
                    "internal: the install predicted another enclosing object for level {index} \
                     of {name} than the commit gave it"
                );
            }
            let built = heap
                .class_declaration_scope(*class)
                .map(|scope| scope.enclosing);
            let scopes_agree = match (built, predicted.declaration_enclosing) {
                (Some(built), Some(expected)) => same_object(built, expected),
                (None, None) => true,
                _ => false,
            };
            assert!(
                scopes_agree,
                "internal: the install predicted another declaration scope for {name} than the \
                 commit gave it"
            );
            // The view answers of a re-applied class what the heap now
            // does, so the value predicate decides on it as it will after.
            let view = self.view(heap);
            let current = CurrentView(heap);
            assert!(
                view.inherits_value(*class) == current.inherits_value(*class)
                    && same_object(view.enclosing(*class), current.enclosing(*class)),
                "internal: the install's view of {name} answers otherwise than the commit built it"
            );
            let application = heap
                .class_application(*class)
                .expect("internal: the walk collects class objects");
            let facts = ValueFacts::of_application(&application);
            assert!(
                facts.inherits_value == predicted.facts.inherits_value
                    && facts.first_mutable_slot.map(|slot| (slot.class, slot.slot))
                        == predicted
                            .facts
                            .first_mutable_slot
                            .map(|slot| (slot.class, slot.slot))
                    && facts.identity_method == predicted.facts.identity_method,
                "internal: the install predicted other value facts for {name} ({:?}) than the \
                 commit built ({facts:?})",
                predicted.facts
            );
        }
    }
}

/// The value predicate's view of the classes once the commit is made.
#[cfg_attr(
    not(debug_assertions),
    allow(dead_code, reason = "the refusals decided on it come next")
)]
pub(super) struct PredictedView<'a, 'gc> {
    prediction: &'a Prediction<'gc>,
    heap: &'a Heap<'gc>,
}

impl<'gc> ValueView<'gc> for PredictedView<'_, 'gc> {
    fn inherits_value(&self, class: ClassReference<'gc>) -> bool {
        match self.prediction.predicted_class(self.heap, class) {
            Some(predicted) => predicted.facts.inherits_value,
            None => self.heap.class_inherits_value(class),
        }
    }

    fn enclosing(&self, class: ClassReference<'gc>) -> Option<ObjectReference<'gc>> {
        match self.prediction.predicted_class(self.heap, class) {
            Some(predicted) => predicted.levels.last().and_then(|level| level.enclosing),
            None => self.heap.class_enclosing(class),
        }
    }

    fn declaration_enclosing(
        &self,
        class: ClassReference<'gc>,
    ) -> Option<Option<ObjectReference<'gc>>> {
        match self.prediction.predicted_class(self.heap, class) {
            Some(predicted) => predicted.declaration_enclosing,
            None => self
                .heap
                .class_declaration_scope(class)
                .map(|scope| scope.enclosing),
        }
    }
}
