//! Pins the effect class of every row of the VM mirror, and holds the
//! classes to the code where that can be checked without running a leaf.
//!
//! The table is meant to fail. A row's class says what an optimizer may
//! fold or move and what an evaluation that must change nothing may run,
//! so a reclassification -- or a row added -- is a change someone reviews
//! here, as `opcode_tags.rs` makes a renumbered wire tag one.

use ns_runtime::builtins::effect::Effect::{
    self, Control, HeapRead, HeapWrite, Input, Output, Pure, Reflective, Resource,
};
use ns_runtime::builtins::primitive::{
    ActivationPrimitive, BlockPrimitive, BytePrimitive, MessagePrimitive, Primitive,
    ReflectionPrimitive, mirror_primitive_named, mirror_rows,
};

/// Every row of the mirror, in the table's order, with its class.
const CLASSES: &[(&str, Effect)] = &[
    ("objectClass:ifFail:", HeapRead),
    ("object:identicalTo:ifFail:", Pure),
    ("object:equals:ifFail:", Pure),
    ("objectHash:ifFail:", HeapWrite),
    ("objectPrintString:ifFail:", Pure),
    ("value:sameAs:ifFail:", HeapRead),
    ("valueHash:ifFail:", HeapRead),
    ("valueSlotCount:asking:of:ifFail:", HeapRead),
    ("value:slotAt:asking:of:ifFail:", HeapRead),
    ("valueHashUnfolds:ifFail:", HeapRead),
    ("integer:add:ifFail:", Pure),
    ("integer:subtract:ifFail:", Pure),
    ("integer:multiply:ifFail:", Pure),
    ("integer:floorDivide:ifFail:", Pure),
    ("integer:lessThan:ifFail:", Pure),
    ("integer:greaterThan:ifFail:", Pure),
    ("integer:lessOrEqual:ifFail:", Pure),
    ("integer:greaterOrEqual:ifFail:", Pure),
    ("integer:equals:ifFail:", Pure),
    ("integerNegated:ifFail:", Pure),
    ("integerAbsolute:ifFail:", Pure),
    ("integerPrintString:ifFail:", Pure),
    ("integerAsString:ifFail:", Pure),
    ("largeInteger:add:ifFail:", Pure),
    ("largeInteger:subtract:ifFail:", Pure),
    ("largeInteger:multiply:ifFail:", Pure),
    ("largeInteger:floorDivide:ifFail:", Pure),
    ("largeInteger:lessThan:ifFail:", Pure),
    ("largeInteger:greaterThan:ifFail:", Pure),
    ("largeInteger:lessOrEqual:ifFail:", Pure),
    ("largeInteger:greaterOrEqual:ifFail:", Pure),
    ("largeInteger:equals:ifFail:", Pure),
    ("largeIntegerHash:ifFail:", Pure),
    ("largeIntegerNegated:ifFail:", Pure),
    ("largeIntegerAbsolute:ifFail:", Pure),
    ("largeIntegerPrintString:ifFail:", Pure),
    ("largeIntegerAsString:ifFail:", Pure),
    ("float:add:ifFail:", Pure),
    ("float:subtract:ifFail:", Pure),
    ("float:multiply:ifFail:", Pure),
    ("float:divide:ifFail:", Pure),
    ("float:lessThan:ifFail:", Pure),
    ("float:greaterThan:ifFail:", Pure),
    ("float:equals:ifFail:", Pure),
    ("floatHash:ifFail:", Pure),
    ("floatPrintString:ifFail:", Pure),
    ("floatAsString:ifFail:", Pure),
    ("stringSize:ifFail:", Pure),
    ("string:concatenate:ifFail:", Pure),
    ("string:equals:ifFail:", Pure),
    ("stringHash:ifFail:", Pure),
    ("stringAsSymbol:ifFail:", HeapWrite),
    ("stringPrintString:ifFail:", Pure),
    ("symbolAsString:ifFail:", Pure),
    ("symbol:equals:ifFail:", Pure),
    ("symbolHash:ifFail:", Pure),
    ("symbolPrintString:ifFail:", Pure),
    ("collectionSize:ifFail:", HeapRead),
    ("collection:at:ifFail:", HeapRead),
    ("collection:at:put:ifFail:", HeapWrite),
    ("collection:copyFrom:to:ifFail:", HeapWrite),
    (
        "collection:replaceFrom:to:with:startingAt:ifFail:",
        HeapWrite,
    ),
    ("blockValue:ifFail:", Control),
    ("block:value:ifFail:", Control),
    ("block:value:value:ifFail:", Control),
    ("block:value:value:value:ifFail:", Control),
    ("blockNumArgs:ifFail:", HeapRead),
    ("transcript:show:ifFail:", Output),
    ("transcriptNewLine:ifFail:", Output),
    ("className:ifFail:", HeapRead),
    ("metaclassThisClass:ifFail:", HeapRead),
    ("behavior:sharesApplicationWith:ifFail:", HeapRead),
    ("behaviorEnclosing:ifFail:", HeapRead),
    ("behaviorSuperclass:ifFail:", HeapRead),
    ("currentActivation:ifFail:", Control),
    ("activationSender:ifFail:", Control),
    ("activationMethodName:ifFail:", Control),
    ("activationNextHandler:ifFail:", Control),
    ("activationHandlerClass:ifFail:", Control),
    ("activation:handlerActive:ifFail:", Control),
    ("activation:returnValue:ifFail:", Control),
    ("activationRestart:ifFail:", Control),
    ("object:inheritsMixinOf:ifFail:", HeapRead),
    ("terminate:selector:receiver:description:ifFail:", Control),
    ("message:sendTo:ifFail:", Control),
    ("arrayClass:new:ifFail:", HeapWrite),
    ("moduleInstanceNamed:ifFail:", Reflective),
    ("shippedModuleClassNamed:ifFail:", Reflective),
    ("recordShippedModule:ifFail:", Reflective),
    ("futureState:ifFail:", HeapRead),
    ("futureComputation:ifFail:", HeapRead),
    ("futureTakeOver:ifFail:", HeapWrite),
    ("future:resolveTo:ifFail:", HeapWrite),
    ("futureAbandon:ifFail:", HeapWrite),
    ("objectIsFuture:ifFail:", HeapRead),
    ("float:lessOrEqual:ifFail:", Pure),
    ("float:greaterOrEqual:ifFail:", Pure),
    ("integer:modulo:ifFail:", Pure),
    ("largeInteger:modulo:ifFail:", Pure),
    ("integer:bitAnd:ifFail:", Pure),
    ("largeInteger:bitAnd:ifFail:", Pure),
    ("integerAsFloat:ifFail:", Pure),
    ("largeIntegerAsFloat:ifFail:", Pure),
    ("float:asStringFixed:ifFail:", Pure),
    ("float:asStringExponential:ifFail:", Pure),
    ("float:asStringPrecision:ifFail:", Pure),
    ("floatClass:parse:ifFail:", Pure),
    ("clockMonotonicNanoseconds:ifFail:", Input),
    ("integer:bitOr:ifFail:", Pure),
    ("largeInteger:bitOr:ifFail:", Pure),
    ("integer:bitXor:ifFail:", Pure),
    ("largeInteger:bitXor:ifFail:", Pure),
    ("integer:shiftLeft:ifFail:", Pure),
    ("largeInteger:shiftLeft:ifFail:", Pure),
    ("integer:gcd:ifFail:", Pure),
    ("integer:shiftRight:ifFail:", Pure),
    ("integer:digitAt:ifFail:", Pure),
    ("integerDigitLength:ifFail:", Pure),
    ("integer:asStringRadix:ifFail:", Pure),
    ("integerClass:parse:radix:ifFail:", Pure),
    ("floatSquareRoot:ifFail:", Pure),
    ("string:at:ifFail:", Pure),
    ("string:copyFrom:to:ifFail:", Pure),
    ("string:indexOf:startingAt:ifFail:", Pure),
    ("string:lastIndexOf:startingAt:ifFail:", Pure),
    ("stringClass:withAll:ifFail:", HeapRead),
    ("stringClass:with:ifFail:", Pure),
    ("floatSine:ifFail:", Pure),
    ("floatCosine:ifFail:", Pure),
    ("floatTangent:ifFail:", Pure),
    ("floatArcSine:ifFail:", Pure),
    ("floatArcCosine:ifFail:", Pure),
    ("floatArcTangent:ifFail:", Pure),
    ("float:arcTangent:ifFail:", Pure),
    ("floatExponential:ifFail:", Pure),
    ("floatNaturalLogarithm:ifFail:", Pure),
    ("floatLogarithm:ifFail:", Pure),
    ("float:raisedTo:ifFail:", Pure),
    ("floatFloor:ifFail:", Pure),
    ("floatCeiling:ifFail:", Pure),
    ("floatRounded:ifFail:", Pure),
    ("floatTruncated:ifFail:", Pure),
    ("floatNegated:ifFail:", Pure),
    ("floatAbsolute:ifFail:", Pure),
    ("floatIsNaN:ifFail:", Pure),
    ("floatIsFinite:ifFail:", Pure),
    ("floatIsInfinite:ifFail:", Pure),
    ("floatAsInteger:ifFail:", Pure),
    ("fractionNumerator:ifFail:", Pure),
    ("fractionDenominator:ifFail:", Pure),
    ("fractionClass:numerator:denominator:ifFail:", Pure),
    ("fractionClass:reducedNumerator:denominator:ifFail:", Pure),
    ("number:lessThan:ifFail:", Pure),
    ("number:greaterThan:ifFail:", Pure),
    ("number:lessOrEqual:ifFail:", Pure),
    ("number:greaterOrEqual:ifFail:", Pure),
    ("number:equals:ifFail:", Pure),
    ("numberHash:ifFail:", Pure),
    ("number:add:ifFail:", Pure),
    ("number:subtract:ifFail:", Pure),
    ("number:multiply:ifFail:", Pure),
    ("number:divide:ifFail:", Pure),
    ("number:floorDivide:ifFail:", Pure),
    ("number:modulo:ifFail:", Pure),
    ("number:quotient:ifFail:", Pure),
    ("number:remainder:ifFail:", Pure),
    ("numberAsFloat:ifFail:", Pure),
    ("futureMade:ifFail:", Control),
    ("byteArrayClass:new:ifFail:", HeapWrite),
    ("byteArrayClass:fits:ifFail:", Input),
    ("byteArraySize:ifFail:", HeapRead),
    ("byteArray:at:ifFail:", HeapRead),
    ("byteArray:at:put:ifFail:", HeapWrite),
    ("byteArray:copyFrom:to:ifFail:", HeapWrite),
    (
        "byteArray:replaceFrom:to:with:startingAt:ifFail:",
        HeapWrite,
    ),
    ("byteArray:concatenate:ifFail:", HeapWrite),
    ("byteArray:indexOf:startingAt:ifFail:", HeapRead),
    ("byteArray:lastIndexOf:startingAt:ifFail:", HeapRead),
    ("byteArray:startsWith:ifFail:", HeapRead),
    ("byteArray:endsWith:ifFail:", HeapRead),
    ("stringAsUtf8:ifFail:", HeapWrite),
    ("stringClass:fromUtf8:from:to:ifFail:", HeapRead),
    ("stringUtf8Size:ifFail:", Pure),
    ("byteArray:at:putCodePoint:ifFail:", HeapWrite),
    ("byteArray:int8ElementAt:ifFail:", HeapRead),
    ("byteArray:int8ElementAt:put:ifFail:", HeapWrite),
    ("byteArray:int16ElementAt:ifFail:", HeapRead),
    ("byteArray:int16ElementAt:put:ifFail:", HeapWrite),
    ("byteArray:uint16ElementAt:ifFail:", HeapRead),
    ("byteArray:uint16ElementAt:put:ifFail:", HeapWrite),
    ("byteArray:int32ElementAt:ifFail:", HeapRead),
    ("byteArray:int32ElementAt:put:ifFail:", HeapWrite),
    ("byteArray:uint32ElementAt:ifFail:", HeapRead),
    ("byteArray:uint32ElementAt:put:ifFail:", HeapWrite),
    ("byteArray:int64ElementAt:ifFail:", HeapRead),
    ("byteArray:int64ElementAt:put:ifFail:", HeapWrite),
    ("byteArray:uint64ElementAt:ifFail:", HeapRead),
    ("byteArray:uint64ElementAt:put:ifFail:", HeapWrite),
    ("byteArray:float32ElementAt:ifFail:", HeapRead),
    ("byteArray:float32ElementAt:put:ifFail:", HeapWrite),
    ("byteArray:float64ElementAt:ifFail:", HeapRead),
    ("byteArray:float64ElementAt:put:ifFail:", HeapWrite),
    ("byteArray:int8At:ifFail:", HeapRead),
    ("byteArray:int8At:put:ifFail:", HeapWrite),
    ("byteArray:uint8At:ifFail:", HeapRead),
    ("byteArray:uint8At:put:ifFail:", HeapWrite),
    ("byteArray:littleEndianInt16At:ifFail:", HeapRead),
    ("byteArray:littleEndianInt16At:put:ifFail:", HeapWrite),
    ("byteArray:littleEndianUint16At:ifFail:", HeapRead),
    ("byteArray:littleEndianUint16At:put:ifFail:", HeapWrite),
    ("byteArray:littleEndianInt32At:ifFail:", HeapRead),
    ("byteArray:littleEndianInt32At:put:ifFail:", HeapWrite),
    ("byteArray:littleEndianUint32At:ifFail:", HeapRead),
    ("byteArray:littleEndianUint32At:put:ifFail:", HeapWrite),
    ("byteArray:littleEndianInt64At:ifFail:", HeapRead),
    ("byteArray:littleEndianInt64At:put:ifFail:", HeapWrite),
    ("byteArray:littleEndianUint64At:ifFail:", HeapRead),
    ("byteArray:littleEndianUint64At:put:ifFail:", HeapWrite),
    ("byteArray:littleEndianFloat32At:ifFail:", HeapRead),
    ("byteArray:littleEndianFloat32At:put:ifFail:", HeapWrite),
    ("byteArray:littleEndianFloat64At:ifFail:", HeapRead),
    ("byteArray:littleEndianFloat64At:put:ifFail:", HeapWrite),
    ("byteArray:bigEndianInt16At:ifFail:", HeapRead),
    ("byteArray:bigEndianInt16At:put:ifFail:", HeapWrite),
    ("byteArray:bigEndianUint16At:ifFail:", HeapRead),
    ("byteArray:bigEndianUint16At:put:ifFail:", HeapWrite),
    ("byteArray:bigEndianInt32At:ifFail:", HeapRead),
    ("byteArray:bigEndianInt32At:put:ifFail:", HeapWrite),
    ("byteArray:bigEndianUint32At:ifFail:", HeapRead),
    ("byteArray:bigEndianUint32At:put:ifFail:", HeapWrite),
    ("byteArray:bigEndianInt64At:ifFail:", HeapRead),
    ("byteArray:bigEndianInt64At:put:ifFail:", HeapWrite),
    ("byteArray:bigEndianUint64At:ifFail:", HeapRead),
    ("byteArray:bigEndianUint64At:put:ifFail:", HeapWrite),
    ("byteArray:bigEndianFloat32At:ifFail:", HeapRead),
    ("byteArray:bigEndianFloat32At:put:ifFail:", HeapWrite),
    ("byteArray:bigEndianFloat64At:ifFail:", HeapRead),
    ("byteArray:bigEndianFloat64At:put:ifFail:", HeapWrite),
    ("weakArrayClass:new:ifFail:", HeapWrite),
    ("weakArraySize:ifFail:", HeapRead),
    ("weakArray:at:ifFail:", HeapRead),
    ("weakArray:at:put:ifFail:", HeapWrite),
    ("garbageCollect:ifFail:", Resource),
    ("objectIsValue:ifFail:", HeapRead),
    ("ephemeronKey:ifFail:", HeapRead),
    ("ephemeron:key:ifFail:", HeapWrite),
    ("ephemeronValue:ifFail:", HeapRead),
    ("ephemeron:value:ifFail:", HeapWrite),
    ("ephemeronFinalizer:ifFail:", HeapRead),
    ("ephemeron:finalizer:ifFail:", HeapWrite),
    ("reflectionMixinOf:ifFail:", HeapWrite),
    ("reflectionIsMetaclass:ifFail:", HeapRead),
    ("reflectionEnclosingObjectOf:ifFail:", HeapRead),
    ("reflectionSlotNamesOf:ifFail:", HeapWrite),
    ("reflectionSlotOf:named:ifFail:", HeapRead),
    ("reflectionMixinName:ifFail:", HeapRead),
    ("reflectionMixinIsMeta:ifFail:", HeapRead),
    ("reflectionMixinEnclosing:ifFail:", HeapWrite),
    ("reflectionMixinInstanceSide:ifFail:", HeapWrite),
    ("reflectionMixinClassSide:ifFail:", HeapWrite),
    ("reflectionMixinSlots:ifFail:", HeapWrite),
    ("reflectionMixinMethods:ifFail:", HeapWrite),
    ("reflectionMixinNested:ifFail:", HeapWrite),
    ("reflectionMixinAccess:ifFail:", HeapWrite),
    ("reflectionMixin:methodSource:ifFail:", HeapRead),
    ("reflectionMixinSource:ifFail:", HeapRead),
    ("reflectionMixinIsShipped:ifFail:", HeapRead),
    ("reflectionObject:identicalTo:ifFail:", Pure),
    ("reflectionSymbolText:ifFail:", Pure),
    ("elementsOf:forwardIdentityToElementsOf:ifFail:", Reflective),
    ("reflectionMixin:checkEdit:ifFail:", Reflective),
    ("behaviorLevelEnclosing:ifFail:", HeapRead),
    ("exceptionUnhandled:ifFail:", Control),
    ("exceptionCaught:at:ifFail:", Control),
    ("block:valueWithArguments:ifFail:", Control),
    ("reflectionPrepareInstall:ifFail:", Reflective),
    ("reflectionInstall:evaluateClause:epoch:ifFail:", Reflective),
    (
        "reflectionInstall:commitEpoch:superclasses:ifFail:",
        Reflective,
    ),
];

// spec: vm.mirror.effect-classified
#[test]
fn every_row_has_a_class_and_writes_only_if_it_writes_the_heap() {
    for (selector, primitive) in mirror_rows() {
        assert_eq!(
            primitive.written().is_some(),
            primitive.effect() == HeapWrite,
            "{selector}: what it writes is named exactly when it writes the heap"
        );
    }
}

// spec: vm.mirror.effect-classified
#[test]
fn the_classes_are_pinned() {
    let classified: Vec<(&str, Effect)> = mirror_rows()
        .map(|(selector, primitive)| (selector, primitive.effect()))
        .collect();
    assert_eq!(classified.len(), CLASSES.len(), "one pinned class a row");
    for (row, (actual, pinned)) in classified.iter().zip(CLASSES).enumerate() {
        assert_eq!(actual, pinned, "row {row}");
    }
}

/// Whether `primitive`'s leaf reaches outside the VM: a host function of
/// `platform.rs`, or the reservation and the operating system, which
/// `ByteArray`'s `fits:` asks whether they grant memory of a size
/// (`Heap::byte_array_fits`).
fn reaches_outside(primitive: Primitive) -> bool {
    matches!(
        primitive,
        Primitive::Platform(_) | Primitive::Bytes(BytePrimitive::Fits)
    )
}

// spec: vm.mirror.effect-classified
#[test]
fn only_input_and_output_rows_reach_the_host_or_the_operating_system() {
    let mut outside_rows: Vec<(&str, Effect)> = mirror_rows()
        .filter(|(_, primitive)| reaches_outside(*primitive))
        .map(|(selector, primitive)| (selector, primitive.effect()))
        .collect();
    outside_rows.sort_unstable_by_key(|(selector, _)| *selector);
    assert_eq!(
        outside_rows,
        [
            ("byteArrayClass:fits:ifFail:", Input),
            ("clockMonotonicNanoseconds:ifFail:", Input),
            ("transcript:show:ifFail:", Output),
            ("transcriptNewLine:ifFail:", Output),
        ]
    );
    for (selector, primitive) in mirror_rows() {
        if !reaches_outside(primitive) {
            assert!(
                !matches!(primitive.effect(), Input | Output),
                "{selector} reaches neither the host nor the operating system,                  so it takes nothing in and sends nothing out"
            );
        }
    }
}

// spec: vm.mirror.effect-classified
#[test]
fn a_send_to_the_mirror_object_has_the_class_of_the_row_it_names() {
    for (selector, primitive) in mirror_rows() {
        let row = mirror_primitive_named(selector).expect("every row is named by its selector");
        let sent = Primitive::Mirror(row);
        assert_eq!(sent.effect(), primitive.effect(), "{selector}");
        assert_eq!(sent.written(), primitive.written(), "{selector}");
    }
}

/// Whether `primitive`'s leaf can answer a step other than a value: a
/// block or a method to activate, or an unwind, a restart or the end of
/// the run (`builtins::block`, `builtins::message`,
/// `builtins::activation`). The install's clause evaluation answers one
/// too, and is held apart: it changes the program, which is more than
/// transferring control.
fn answers_a_step(primitive: Primitive) -> bool {
    matches!(
        primitive,
        Primitive::Block(BlockPrimitive::Value | BlockPrimitive::ValueWithArguments)
            | Primitive::Message(MessagePrimitive::SendTo)
            | Primitive::Activation(
                ActivationPrimitive::ReturnValue
                    | ActivationPrimitive::Restart
                    | ActivationPrimitive::Terminate
            )
    )
}

// spec: vm.mirror.effect-classified
#[test]
fn a_row_answering_a_step_is_control() {
    let stepping: Vec<&str> = mirror_rows()
        .filter(|(_, primitive)| answers_a_step(*primitive))
        .map(|(selector, primitive)| {
            assert_eq!(primitive.effect(), Control, "{selector}");
            selector
        })
        .collect();
    assert_eq!(
        stepping,
        [
            "blockValue:ifFail:",
            "block:value:ifFail:",
            "block:value:value:ifFail:",
            "block:value:value:value:ifFail:",
            "activation:returnValue:ifFail:",
            "activationRestart:ifFail:",
            "terminate:selector:receiver:description:ifFail:",
            "message:sendTo:ifFail:",
            "block:valueWithArguments:ifFail:",
        ]
    );
    let evaluate_clause = Primitive::Reflection(ReflectionPrimitive::EvaluateClause);
    assert!(mirror_rows().any(|(_, primitive)| primitive == evaluate_clause));
    assert_eq!(evaluate_clause.effect(), Reflective);
}

mod support;
