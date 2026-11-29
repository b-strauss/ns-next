//! The install's value check (`r[runtime.install.values]`): value status
//! is a class's, and §3.1.1's conditions are decided only where an
//! instance is made, so an install that breaks them would leave the
//! instances already made passing as values without being values -- one
//! with a mutable slot, an identity of its own, a mutable enclosing object
//! or a slot that holds a mutable object. The check decides the conditions
//! on every instance of a class the commit re-applies, as the commit will
//! leave it (`prediction`), and refuses the install before anything is
//! replaced (`docs/design/object-model.md`, "A value object's four
//! conditions").

use super::prediction::{PredictedClass, PredictedView, Prediction};
use super::{FieldName, LevelKey, level_names};
use crate::Symbol;
use crate::hash::IdentityMap;
use crate::heap::{ClassReference, MixinId, ObjectReference};
use crate::interpreter::Mutator;
use crate::interpreter::instantiate::is_a_value_in;
use crate::types::Value;

/// What the check decided for one class the commit re-applies, once for
/// all its instances.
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

impl<'gc> Mutator<'gc> {
    /// Refuses the install when an instance of a class it re-applies would
    /// pass as a value afterwards without being one: §3.1.1's conditions
    /// checked, for each instance in `instances`' order, on its class as
    /// `prediction` says the commit builds it -- no mutable slot, no `==`
    /// below `Value`, every enclosing object a value -- and on the declared
    /// slots the migration keeps (`old_names`, the fields' names before
    /// the commit, against the predicted chain's), each of which must hold
    /// a value once the commit is made. An instance of a class that will
    /// not inherit `Value` is held to nothing, nor is a class without
    /// instances, which is refused where an instance would be made.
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
            let reason = match verdict {
                ClassVerdict::NoValue => continue,
                ClassVerdict::Refused(reason) => Some(reason.clone()),
                ClassVerdict::Slots(slots) => slots.iter().find_map(|(index, slot)| {
                    let held = heap
                        .instance_field(*instance, *index)
                        .expect("internal: an instance has its class's fields");
                    let object = held.as_object()?;
                    (!is_a_value_in(self, object, &view)).then(|| {
                        format!(
                            "a value object is deeply immutable, and its slot {slot} holds {}, \
                             which is no value",
                            heap.describe(Value::object(object))
                        )
                    })
                }),
            };
            if let Some(reason) = reason {
                return Err(format!(
                    "cannot install: an instance of {} would pass as a value, but {reason}; \
                     nothing was installed",
                    heap.class_display_name(class)
                ));
            }
        }
        Ok(())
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
        // A body-less declaration's scope is the class's own, named by
        // the class; every level by the mixin it applies.
        let declaration = predicted
            .declaration_enclosing
            .flatten()
            .map(|enclosing| (self.heap().class_display_name(class), enclosing));
        let levels = predicted.levels.iter().rev().filter_map(|level| {
            level
                .enclosing
                .map(|enclosing| (level.mixin.name.to_string(), enclosing))
        });
        for (name, enclosing) in declaration.into_iter().chain(levels) {
            if !is_a_value_in(self, enclosing, view) {
                return ClassVerdict::Refused(format!(
                    "a value class's enclosing objects must be values, and {name}'s enclosing \
                     object, {}, is not one",
                    self.heap().describe(Value::object(enclosing))
                ));
            }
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
}
