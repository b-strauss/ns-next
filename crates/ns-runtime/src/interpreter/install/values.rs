//! The install's value check (`r[runtime.install.values]`): value status
//! is a class's, and §3.1.1's conditions are decided only where an
//! instance is made, so an install that breaks them would leave the
//! instances already made passing as values without being values -- one
//! with a mutable slot, an identity of its own, a mutable enclosing object
//! or a slot that holds a mutable object. The check decides the conditions
//! on every instance of a class the commit re-applies, as the commit will
//! leave it (`prediction`), and, when the commit makes a class or a class
//! object stop being a value, on every other value of the heap, whose
//! enclosing objects and slots may name what stops being one; it refuses
//! the install before anything is replaced (`docs/design/object-model.md`,
//! "A value object's four conditions").

use super::prediction::{PredictedClass, PredictedView, Prediction};
use super::{FieldName, LevelKey, level_names};
use crate::Symbol;
use crate::hash::IdentityMap;
use crate::heap::{ClassReference, MixinId, ObjectReference};
use crate::interpreter::Mutator;
use crate::interpreter::instantiate::{is_a_value, is_a_value_in};
use crate::types::Value;

/// What the check decided for one class, once for all its instances.
enum ClassVerdict {
    /// Its instances will not pass as values: nothing to check.
    NoValue,
    /// Its instances would pass as values without being any, for the
    /// reason given, whatever their slots hold.
    Refused(String),
    /// Its instances will be values if each of these fields -- the index
    /// in the current layout and the slot's name -- holds one: the
    /// declared slots the migration keeps.
    Slots(Vec<(usize, Symbol)>),
}

/// Which ways the commit changes value status among the classes it
/// re-applies: whether one of them stops inheriting `Value` or, as a class
/// object, stops being a value (`lost`), and whether one starts to
/// (`gained`).
pub(super) struct ValueStatusChange {
    pub(super) lost: bool,
    pub(super) gained: bool,
}

impl<'gc> Mutator<'gc> {
    /// How the commit `prediction` predicts changes value status among
    /// `classes`, each class asked as it is now and as the commit will
    /// leave it: what decides both whether the value check must walk every
    /// other value and whether the commit must decide every nested class
    /// object's verdict again (`Mutator::redecide_every_value_class`).
    pub(super) fn value_status_change(
        &self,
        prediction: &Prediction<'gc>,
        classes: &[ClassReference<'gc>],
    ) -> ValueStatusChange {
        let heap = self.heap();
        let view = prediction.view(heap);
        let mut change = ValueStatusChange {
            lost: false,
            gained: false,
        };
        for (position, class) in classes.iter().enumerate() {
            let inherits_now = heap.class_inherits_value(*class);
            let inherits_after = prediction.class(position).facts.inherits_value;
            let value_now = is_a_value(self, *class);
            let value_after = is_a_value_in(self, *class, &view);
            change.lost |= (inherits_now && !inherits_after) || (value_now && !value_after);
            change.gained |= (!inherits_now && inherits_after) || (!value_now && value_after);
        }
        change
    }

    /// Refuses the install when an instance of a class it re-applies would
    /// pass as a value afterwards without being one: §3.1.1's conditions
    /// checked, for each instance in `instances`' order, on its class as
    /// `prediction` says the commit builds it -- no mutable slot, no `==`
    /// below `Value`, every enclosing object a value -- and on the declared
    /// slots the migration keeps (`old_names`, the fields' names before
    /// the commit, against the predicted chain's), each of which must hold
    /// a value once the commit is made. An instance of a class that will
    /// not inherit `Value` is held to nothing, nor is a class without
    /// instances, which is refused where an instance would be made. Then
    /// every other value, by `refuse_a_value_left_holding_a_non_value`.
    pub(super) fn refuse_a_false_value(
        &self,
        prediction: &Prediction<'gc>,
        classes: &[ClassReference<'gc>],
        class_positions: &IdentityMap<usize, usize>,
        instances: &[ObjectReference<'gc>],
        old_names: &[Vec<FieldName>],
        clauses_changed: &[MixinId],
    ) -> Result<(), String> {
        let heap = self.heap();
        let view = prediction.view(heap);
        let mut verdicts: Vec<Option<ClassVerdict>> = (0..classes.len()).map(|_| None).collect();
        for instance in instances {
            if heap.is_class(*instance) {
                continue;
            }
            let class = heap.object_class(*instance);
            let Some(position) = class_positions
                .get(&heap.object_identity_key(class))
                .copied()
            else {
                continue;
            };
            let verdict = verdicts[position].get_or_insert_with(|| {
                self.class_verdict(
                    classes[position],
                    prediction.class(position),
                    &old_names[position],
                    clauses_changed,
                    &view,
                )
            });
            self.judge(*instance, class, verdict, &view)?;
        }
        self.refuse_a_value_left_holding_a_non_value(prediction, classes)
    }

    /// Refuses the install when a value whose class the commit does not
    /// re-apply would be left passing as one without being one: its class
    /// is unchanged, but an enclosing object of its chain, or what one of
    /// its declared slots holds, may stop being a value -- an instance of
    /// a class re-parented off `Value`, or a class object whose enclosing
    /// object does. Asked only when the commit makes some class of
    /// `classes` stop inheriting `Value`, or some class object of them
    /// stop being a value, since nothing else changes what a value
    /// elsewhere reaches; the walk then meets every object of the space,
    /// in its order, each class's enclosing objects judged once for all
    /// its instances. A class object is judged only as what a slot holds,
    /// its own verdict being its enclosing objects'.
    ///
    /// The walk meets objects nothing reaches as well, as the instances
    /// `refuse_a_false_value` is given do, so every refusal of the check is
    /// marked as its own (`CommitRefusal::by_the_value_check`): the
    /// Installer, when no full collection of its preceded the commit, has
    /// one served and commits again, and only that answer is final, so
    /// that what refuses is what the program reaches
    /// (`docs/design/liveness-and-reflection.md`, "The three rows").
    fn refuse_a_value_left_holding_a_non_value(
        &self,
        prediction: &Prediction<'gc>,
        classes: &[ClassReference<'gc>],
    ) -> Result<(), String> {
        let heap = self.heap();
        let view = prediction.view(heap);
        if !self.value_status_change(prediction, classes).lost {
            return Ok(());
        }
        let mut verdicts: IdentityMap<usize, ClassVerdict> = IdentityMap::default();
        let mut refusal = Ok(());
        heap.each_object(|object| {
            if refusal.is_err() || heap.is_class(object) {
                return;
            }
            let class = heap.object_class(object);
            if prediction.reapplies(heap, class) || !heap.class_inherits_value(class) {
                return;
            }
            let verdict = verdicts
                .entry(heap.object_identity_key(class))
                .or_insert_with(|| self.unchanged_class_verdict(class, &view));
            refusal = self.judge(object, class, verdict, &view);
        });
        refusal
    }

    /// Holds `instance`, of `class`, to `verdict`: refused with the
    /// verdict's reason, or with the first of its slots, in field order,
    /// that will hold no value.
    fn judge(
        &self,
        instance: ObjectReference<'gc>,
        class: ClassReference<'gc>,
        verdict: &ClassVerdict,
        view: &PredictedView<'_, 'gc>,
    ) -> Result<(), String> {
        let heap = self.heap();
        let reason = match verdict {
            ClassVerdict::NoValue => None,
            ClassVerdict::Refused(reason) => Some(reason.clone()),
            ClassVerdict::Slots(slots) => slots.iter().find_map(|(index, slot)| {
                let held = heap
                    .instance_field(instance, *index)
                    .expect("internal: an instance has its class's fields");
                let object = held.as_object()?;
                (!is_a_value_in(self, object, view)).then(|| {
                    format!(
                        "a value object is deeply immutable, and its slot {slot} holds {}, \
                         which is no value",
                        heap.describe(Value::object(object))
                    )
                })
            }),
        };
        match reason {
            Some(reason) => Err(format!(
                "cannot install: an instance of {} would pass as a value, but {reason}; \
                 nothing was installed",
                heap.class_display_name(class)
            )),
            None => Ok(()),
        }
    }

    /// The verdict on `class`, whose chain the commit builds as `predicted`:
    /// its mutable slot, its identity method and its enclosing objects --
    /// its declaration's, then every level's from its own to the root --
    /// in that order, and otherwise the declared slots of `old_names` the
    /// predicted chain still names, which the migration keeps.
    fn class_verdict(
        &self,
        class: ClassReference<'gc>,
        predicted: &PredictedClass<'gc>,
        old_names: &[FieldName],
        clauses_changed: &[MixinId],
        view: &PredictedView<'_, 'gc>,
    ) -> ClassVerdict {
        let facts = &predicted.facts;
        if !facts.inherits_value {
            return ClassVerdict::NoValue;
        }
        if let Some(mutable) = facts.first_mutable_slot {
            return ClassVerdict::Refused(format!(
                "a value object is deeply immutable, and {} declares the mutable slot {}",
                mutable.class, mutable.slot
            ));
        }
        if let Some(level) = facts.identity_method {
            return ClassVerdict::Refused(format!(
                "a value class may not define ==, and {level} defines it"
            ));
        }
        let levels = predicted
            .levels
            .iter()
            .rev()
            .map(|level| (level.mixin.name.to_string(), level.enclosing));
        if let Some(reason) = self.enclosing_refusal(
            class,
            predicted.declaration_enclosing.flatten(),
            levels,
            view,
        ) {
            return ClassVerdict::Refused(reason);
        }
        let keys: Vec<LevelKey> = predicted.levels.iter().map(|level| level.key).collect();
        let kept: Vec<FieldName> = predicted
            .levels
            .iter()
            .zip(level_names(&keys, clauses_changed))
            .flat_map(|(level, name)| {
                level.mixin.slots.iter().map(move |slot| FieldName::Slot {
                    level: name,
                    name: slot.name,
                })
            })
            .collect();
        ClassVerdict::Slots(
            old_names
                .iter()
                .enumerate()
                .filter_map(|(index, old_name)| match old_name {
                    FieldName::Slot { name, .. } if kept.contains(old_name) => Some((index, *name)),
                    _ => None,
                })
                .collect(),
        )
    }

    /// The verdict on `class`, which inherits `Value` and which the commit
    /// does not re-apply: its slots and methods are as they were when its
    /// instances were made, so only its enclosing objects -- read from the
    /// heap, in `class_verdict`'s order -- and what its declared slots
    /// hold can stop being values.
    fn unchanged_class_verdict(
        &self,
        class: ClassReference<'gc>,
        view: &PredictedView<'_, 'gc>,
    ) -> ClassVerdict {
        let heap = self.heap();
        let levels = self
            .chain_levels(class)
            .into_iter()
            .rev()
            .map(|(level, application, _)| {
                (
                    application.mixin.name.to_string(),
                    heap.class_enclosing(level),
                )
            });
        let declaration = heap
            .class_declaration_scope(class)
            .and_then(|scope| scope.enclosing);
        if let Some(reason) = self.enclosing_refusal(class, declaration, levels, view) {
            return ClassVerdict::Refused(reason);
        }
        let declared = heap
            .with_class_declared_slots(class, <[usize]>::to_vec)
            .unwrap_or_default();
        if declared.is_empty() {
            return ClassVerdict::Slots(Vec::new());
        }
        let names = self.field_names_of_class(class, &[]);
        ClassVerdict::Slots(
            declared
                .into_iter()
                .filter_map(|index| match names.get(index) {
                    Some(FieldName::Slot { name, .. }) => Some((index, *name)),
                    _ => None,
                })
                .collect(),
        )
    }

    /// The reason `class`'s instances would pass as values under an
    /// enclosing object that is none: `declaration`, the enclosing object
    /// of a body-less declaration's scope, which is the class's own and so
    /// named by the class, then `levels`, each level's mixin's name and
    /// enclosing object, from the class's own level to the root.
    fn enclosing_refusal(
        &self,
        class: ClassReference<'gc>,
        declaration: Option<ObjectReference<'gc>>,
        levels: impl Iterator<Item = (String, Option<ObjectReference<'gc>>)>,
        view: &PredictedView<'_, 'gc>,
    ) -> Option<String> {
        let heap = self.heap();
        let declaration = declaration.map(|enclosing| (heap.class_display_name(class), enclosing));
        let levels = levels.filter_map(|(name, enclosing)| Some((name, enclosing?)));
        declaration
            .into_iter()
            .chain(levels)
            .find(|(_, enclosing)| !is_a_value_in(self, *enclosing, view))
            .map(|(name, enclosing)| {
                format!(
                    "a value class's enclosing objects must be values, and {name}'s enclosing \
                     object, {}, is not one",
                    heap.describe(Value::object(enclosing))
                )
            })
    }
}
