//! Programs made from a seed: every construct of `CONSTRUCTS`, in a mix the
//! dice weigh, in methods that call each other as deep as a budget lets them. What
//! runs them is compared with the interpreter alone: `tests/generated_programs.rs`
//! what they answer and what a debugger of another thread shows of them, and
//! the runtime's own `jit/opening_tests.rs` their frames opened at a search for
//! a handler.
//!
//! A change that adds a construct, or a path no program here reaches, adds a
//! row to `CONSTRUCTS`.

use std::collections::BTreeSet;
use std::fmt::Write;

/// How many blocks made over frames a program keeps at a time.
pub(crate) const KEPT: usize = 6;

/// The most methods a program has.
pub(crate) const MOST_METHODS: usize = 6;

/// Numbers from a seed, the same at every run.
pub(crate) struct Dice(pub(crate) u64);

impl Dice {
    pub(crate) fn new(seed: u64) -> Dice {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 77);
        for _ in 0..4 {
            dice.roll(2);
        }
        dice
    }

    pub(crate) fn roll(&mut self, sides: usize) -> usize {
        self.0 = (self.0.wrapping_mul(6_364_136_223_846_793_005))
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).expect("31 bits") % sides
    }

    /// The index of one of `weights`, each as likely as it says.
    pub(crate) fn weighed(&mut self, weights: impl Iterator<Item = usize> + Clone) -> usize {
        let mut rolled = self.roll(weights.clone().sum());
        for (index, weight) in weights.enumerate() {
            if rolled < weight {
                return index;
            }
            rolled -= weight;
        }
        unreachable!("the roll is below the sum")
    }
}

/// What a program is made without: its numbered parts and, where a debugger
/// serves it, the numbered commands not given. The same seed and the same
/// numbers make the same program, so that a failure is made smaller and
/// repeated by them.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub(crate) struct LeftOut {
    pub(crate) parts: BTreeSet<usize>,
    pub(crate) commands: BTreeSet<usize>,
}

impl LeftOut {
    /// `text`, as `Display` writes it: `p<number>` a part, `c<number>` a
    /// command, `p<first>-<last>` every part from one to another.
    pub(crate) fn parse(text: &str) -> Result<LeftOut, String> {
        let mut left_out = LeftOut::default();
        for word in text.split([' ', ',']).filter(|word| !word.is_empty()) {
            let refused = || format!("`{word}` is no part, p<number>, and no command, c<number>");
            let (kind, numbers) = word.split_at_checked(1).ok_or_else(refused)?;
            let (first, last) = numbers.split_once('-').unwrap_or((numbers, numbers));
            let first: usize = first.parse().map_err(|_| refused())?;
            let last: usize = last.parse().map_err(|_| refused())?;
            match kind {
                "p" => left_out.parts.extend(first..=last),
                "c" => left_out.commands.extend(first..=last),
                _ => return Err(refused()),
            }
        }
        Ok(left_out)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.commands.is_empty()
    }
}

impl std::fmt::Display for LeftOut {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut words = Vec::new();
        for (kind, numbers) in [("p", &self.parts), ("c", &self.commands)] {
            let mut stretches: Vec<(usize, usize)> = Vec::new();
            for &number in numbers {
                match stretches.last_mut() {
                    Some((_, last)) if *last + 1 == number => *last = number,
                    _ => stretches.push((number, number)),
                }
            }
            words.extend(stretches.into_iter().map(|(first, last)| {
                if first == last {
                    format!("{kind}{first}")
                } else {
                    format!("{kind}{first}-{last}")
                }
            }));
        }
        formatter.write_str(&words.join(","))
    }
}

/// A construct a program may hold: a statement of a method.
///
/// In `text`, `#` is the method's number, in which each of its variables ends
/// (`FRAME` declares them), and a word in capitals a hole: `NEXT` a call of the
/// next method, `INT`, `FLOAT` and `COND` an expression, `MORE` statements,
/// which may be none and may return from the method, and `RAN` the count
/// that the construct was run, which stands where it was. No loop over a
/// variable of the method holds a `MORE`, whose own loop would start it over.
pub(crate) struct Construct {
    pub(crate) name: &'static str,
    weight: usize,
    text: &'static str,
}

const fn construct(name: &'static str, weight: usize, text: &'static str) -> Construct {
    Construct { name, weight, text }
}

pub(crate) const CONSTRUCTS: &[Construct] = &[
    construct("a call", 6, "RAN. b#:: b# + NEXT."),
    construct(
        "a block that writes its method's variables",
        5,
        "b#:: self once: [:x# | | y# ::= x# + d. | RAN. MORE y#:: y# + NEXT. a#:: a# + 1. y#].",
    ),
    construct(
        "a conditional whose blocks have temporaries",
        4,
        "COND
        ifTrue: [| z# ::= {d}. | RAN. b#:: NEXT. MORE a#:: a# + (z# at: 1)]
        ifFalse: [| z# ::= INT. | MORE b#:: 3 + z#].",
    ),
    construct(
        "a conditional's value",
        3,
        "RAN. b#:: b# + (COND ifTrue: [MORE NEXT] ifFalse: [MORE INT]).",
    ),
    construct(
        "code that first runs under a debugger",
        3,
        "stops ifTrue: [RAN. MORE b#:: b# + NEXT. o#:: {INT. FLOAT}].",
    ),
    construct(
        "a handler searched past",
        3,
        "b#:: [RAN. MORE NEXT] on: Unmatched do: [:e | 0].",
    ),
    construct(
        "an error handled",
        4,
        "b#:: [MORE NEXT + (Error new signal)] on: Error do: [:e | RAN. self note: 1. e return: a#].",
    ),
    construct(
        "an error the program's own send makes",
        2,
        "b#:: [COND ifTrue: [nil + NEXT] ifFalse: [INT // 0]] on: Error do: [:e | RAN. e return: INT].",
    ),
    construct(
        "a signal resumed",
        3,
        "b#:: [| t# | t#:: NEXT. (Exception new signal) + t#] on: everyException do: [:e |
        RAN. self note: 2. MORE e resume: 4].",
    ),
    construct(
        "a block retried",
        3,
        "j#:: 0. b#:: [NEXT. j# < 2 ifTrue: [self note: 1. Error new signal]. 6]
        on: Error do: [:e | j# < 2 ifTrue: [RAN. j#:: j# + 1. e retry]. e return: 1].",
    ),
    construct(
        "an error passed on",
        3,
        "b#:: [[NEXT. Error new signal] on: Error do: [:e | RAN. self note: 5. e pass]]
        on: Error do: [:e | e return: INT].",
    ),
    construct(
        "an error handled by an object that is no block",
        3,
        "[MORE b#:: b# + NEXT. Error new signal] on: Error do: Answering new. RAN. b#:: b# + 1.",
    ),
    construct(
        "an error past another's handler",
        2,
        "b#:: [[NEXT. Error new signal] on: Unmatched do: [:e | 0]]
        on: Error do: [:e | RAN. self note: 5. e return: 2].",
    ),
    construct(
        "a block ensured",
        5,
        "b#:: [RAN. MORE NEXT] ensure: [MORE self note: a#].",
    ),
    construct(
        "an ensured block that writes, and one that recurses",
        2,
        "b#:: [self down: 3 do: [:x# | RAN. a#:: a# + x#. NEXT]] ensure: [
        self note: (self down: 2 do: [:x# | b#:: b# + x#. x#])].",
    ),
    construct(
        "a loop whose block has a temporary",
        4,
        "b#:: 0. j#:: 0.
      [j# < 2] whileTrue: [
        | z# ::= j# * 5. |
        RAN.
        j#:: j# + 1.
        j# = 2 ifTrue: [b#:: b# + NEXT].
        b#:: b# + z#].",
    ),
    construct(
        "a long loop",
        2,
        "b#:: 0. fuel:: fuel - 4. j#:: 0. [j# < 60] whileTrue: [
        j#:: j# + 1. b#:: b# + (self tick: j#). j# = 58 ifTrue: [RAN. b#:: b# + NEXT]].",
    ),
    construct(
        "a loop in a loop",
        2,
        "j#:: 0. [j# < 3] whileTrue: [
        | w# ::= 0. |
        [w# < 2] whileTrue: [RAN. b#:: b# + INT. w#:: w# + 1].
        j#:: j# + 1].
      b#:: b# + NEXT.",
    ),
    construct(
        "an interval's loop",
        3,
        "1 to: 3 do: [:w# | RAN. a#:: a# + w#. MORE w# = 3 ifTrue: [b#:: b# + NEXT]].",
    ),
    construct(
        "blocks in blocks that write each other's variables",
        4,
        "b#:: self once: [:x# |
        | y# ::= x#. |
        y#:: y# + (self once: [:w# |
          | v# ::= w# + y#. |
          RAN. v#:: v# + NEXT. MORE b#:: v#. v# + 1]).
        y# + a#].",
    ),
    construct(
        "a block called with its method's variables changed since",
        3,
        "k#:: [:x# | RAN. x# + a# + (o# at: 1)]. b#:: NEXT. MORE b#:: b# + (k# value: 2).",
    ),
    construct(
        "a block forgotten while it runs",
        2,
        "k#:: [:x# | RAN. b#:: x# + a#. NEXT]. b#:: k# value: d.
      b#:: b# + (self each: [:y# | k#:: nil. y#]).",
    ),
    construct(
        "a block down a recursion",
        4,
        "b#:: self down: 3 do: [:x# | RAN. a#:: a# + x#. MORE NEXT + x#].
      b#:: b# + (self down: 5 do: [:y# | b#:: b# + y#. y#]).",
    ),
    construct(
        "a block called from another down a recursion",
        3,
        "k#:: [:x# | b#:: b# + x#. x# < 2 ifTrue: [RAN. NEXT] ifFalse: [x#]].
      b#:: b# + (self down: 4 do: k#)
        + (self down: 2 do: [:x# | a#:: a# + x#. x# + (k# value: 7)]).",
    ),
    construct(
        "no Boolean where one is expected",
        3,
        "b#:: chooser ifTrue: [RAN. a#:: a# + 1. MORE NEXT].",
    ),
    construct(
        "no Boolean, far down a recursion",
        2,
        "k#:: [:x# | a#:: a# + 1. x# > 1 ifTrue: [x#] ifFalse: [NEXT]].
      b#:: (chooser deep: 3 ifTrue: [RAN. a#:: a# + 1. k# value: 2]) + (self down: 3 do: k#).",
    ),
    // A receiver that is a Boolean many times and then none (`mostly:of:`): the
    // variables its block names lie in registers until it is made.
    construct(
        "no Boolean after many, in a loop that carries a float",
        4,
        "fuel:: fuel - 4. j#:: 0. [j# < 40] whileTrue: [
        j#:: j# + 1. f#:: f# * 0.5 + 0.25.
        (self mostly: j# of: 33) ifTrue: [RAN. f#:: f# + 1.0. b#:: b# + NEXT]].
      self noteFloat: f#.",
    ),
    // Nothing makes the block of a turn, and the loop computes on with the
    // variable whose value it captured, which another block may name.
    construct(
        "a block that a loop's turn evaluates at its end",
        3,
        "fuel:: fuel - 4. j#:: 0. [j# < 40] whileTrue: [
        | w# = f# * 0.5. t# = [:x# | x# + w#]. |
        j#:: j# + 1. f#:: w# + 0.25.
        (self mostly: j# of: 33) ifTrue: [RAN. f#:: f# + 1.0. b#:: b# + NEXT].
        f#:: (t# value: f#) * 0.5].
      self noteFloat: f#.",
    ),
    // What lies past a callee that ends in a trap on every way is left out of a
    // plan, and taken in again since the callee makes a block and so is sent. It
    // names the variable the turn before it holds a block in.
    construct(
        "a block kept past a callee that never comes back, in a loop",
        4,
        "fuel:: fuel - 4. j#:: 0. [j# < 40] whileTrue: [
        k#:: [:x# | x# + 1]. j#:: j# + 1. a#:: a# + (k# value: j#).
        j# > 33 ifTrue: [b#:: b# + keeper again].
        k#:: nil. refuser refuse.
        (self mostly: j# of: 33 or: keeper) ifTrue: [RAN. b#:: b# + (k# isNil ifTrue: [NEXT] ifFalse: [k# value: 2]). 3]].
      b#:: b# + keeper again.",
    ),
    construct(
        "no Boolean after many, in a loop in a loop",
        3,
        "fuel:: fuel - 4. j#:: 0. [j# < 6] whileTrue: [
        | w# ::= 0. |
        j#:: j# + 1.
        [w# < 9] whileTrue: [
          w#:: w# + 1. f#:: FLOAT * 0.5 + 0.25.
          (self mostly: j# * 9 + w# of: 41) ifTrue: [RAN. f#:: f# + 1.0. a#:: a# + w#]].
        self noteFloat: f#].
      b#:: b# + NEXT.",
    ),
    construct(
        "no Boolean after many, three loops deep in a block",
        3,
        "b#:: b# + (self once: [:x# | | y# ::= f#. u# ::= x#. |
        fuel:: fuel - 4. 1 to: 3 do: [:s# | 1 to: 3 do: [:t# |
          | w# ::= 0. |
          [w# < 5] whileTrue: [
            w#:: w# + 1. y#:: y# * 0.5 + 0.25.
            (self mostly: s# * 20 + (t# * 5) + w# of: 73) ifTrue: [RAN. y#:: y# + 1.0. u#:: u# + INT] ifFalse: [u#:: u# + 1]].
          y#:: y# + 0.5]].
        self noteFloat: y#. u# + NEXT]).",
    ),
    construct(
        "no Boolean after many, in a callee's loop",
        4,
        "fuel:: fuel - 4. j#:: 0. [j# < 12] whileTrue: [
        j#:: j# + 1. f#:: (self halve: f# times: j# but: 9) * 0.5].
      RAN. self noteFloat: f#. b#:: b# + NEXT.",
    ),
    construct(
        "no Boolean after many, in callees a loop inlines",
        4,
        "fuel:: fuel - 4. j#:: 0. [j# < 40] whileTrue: [
        j#:: j# + 1. f#:: self nudge: f# at: j# but: 33.
        f#:: self nudge: f# * 0.5 at: j# but: 37.
        (self mostly: j# of: 35) ifTrue: [RAN. f#:: f# + 1.0. b#:: b# + NEXT]].
      self noteFloat: f#.",
    ),
    construct(
        "no Boolean after many, its block kept",
        4,
        "fuel:: fuel - 4. j#:: 0. [j# < 40] whileTrue: [
        j#:: j# + 1. f#:: f# * 0.5 + 0.25.
        (self mostly: j# of: 33 or: keeper) ifTrue: [RAN. f#:: f# + 1.0. a#:: a# + 1. a#].
        j# = 36 ifTrue: [b#:: b# + keeper again]].
      self noteFloat: f#. b#:: b# + NEXT + keeper again.",
    ),
    construct(
        "no Boolean twice after many, in loops one after another",
        3,
        "fuel:: fuel - 2. j#:: 0. [j# < 20] whileTrue: [
        j#:: j# + 1. f#:: f# * 0.5 + 0.25.
        (self mostly: j# of: 17) ifTrue: [RAN. f#:: f# + 1.0]].
      b#:: b# + NEXT. fuel:: fuel - 2. j#:: 0. [j# < 20] whileTrue: [
        j#:: j# + 1. f#:: f# * 0.5 + 0.125.
        (self mostly: j# of: 11 or: keeper) ifTrue: [a#:: a# + 1. f#:: f# + 2.0. 5] ifFalse: [6]].
      self noteFloat: f#.",
    ),
    // The ways of the split that enter the arm come together within it, at
    // whatever its callee begins with.
    construct(
        "no Boolean after many, in a loop an arm leaves",
        5,
        "fuel:: fuel - 5. j#:: 0. [j# < 6] whileTrue: [
        j#:: j# + 1.
        b#:: b# + (self leave: j# with: j# \\\\ 3 = 0 but: j# * 2)].
      RAN. b#:: b# + NEXT + (self leave: a# with: COND but: 5).",
    ),
    // The loop's head is what its condition was inlined from: a callee's first
    // instruction, whose activation ends within the turn, one that makes a block
    // there, and a block's. The last carries what is a Float on most of its ways in.
    construct(
        "a loop whose condition is an inlined callee or block",
        6,
        "fuel:: fuel - 8. j#:: 0. [self below: j#] whileTrue: [
        j#:: j# + 1. f#:: f# * 0.5 + 0.25.
        (self mostly: j# of: 26 or: passer) ifTrue: [RAN. f#:: f# + 1.0. a#:: a# + 1]].
      self noteFloat: f#. j#:: 0. [self below: j# but: 24] whileTrue: [
        j#:: j# + 1. (self mostly: j# of: 21 or: passer) ifTrue: [b#:: b# + 1]].
      (self turned: 3) ifTrue: [f#:: 2].
      j#:: 0. k#:: [:x# | x# < 30]. [k# value: j#] whileTrue: [
        j#:: j# + 1. f#:: f# * 0.5 + 0.125.
        (self mostly: j# of: 27 or: passer) ifTrue: [a#:: a# + j#]].
      self noteFloat: f#. b#:: b# + NEXT.",
    ),
    // Callees light enough to be inlined, whose block one receiver in many has
    // made: the ways of an inlined scope are laid out apart. The first of all
    // is one, before anything is optimized: code that met it later would keep
    // a send for what else may come, which the block escapes to.
    construct(
        "no Boolean after many, given to a tiny callee",
        6,
        "fuel:: fuel - 4. j#:: 0. [j# < 40] whileTrue: [
        j#:: j# + 1. f#:: self more: f# * 0.5 if: (self mostly: j# \\\\ 32 of: 1 or: passer).
        a#:: a# + (self more: 1 if: (self mostly: j# \\\\ 36 of: 1 or: passer))].
      RAN. self noteFloat: f#. b#:: b# + NEXT.",
    ),
    construct(
        "no Boolean after many, given to a tiny callee that loops",
        5,
        "fuel:: fuel - 4. j#:: 0. [j# < 30] whileTrue: [
        j#:: j# + 1. f#:: (self more: f# times: 3 if: (self mostly: j# \\\\ 20 of: 1 or: passer)) * 0.25].
      RAN. self noteFloat: f#. b#:: b# + NEXT.",
    ),
    construct(
        "no Boolean after many, given to tiny callees in one another",
        5,
        "fuel:: fuel - 4. j#:: 0. [j# < 40] whileTrue: [
        j#:: j# + 1.
        f#:: self more: f# * 0.5 if: (self mostly: j# \\\\ 26 of: 1 or: passer) then: (self mostly: j# \\\\ 32 of: 1 or: passer)].
      RAN. self noteFloat: f#. b#:: b# + NEXT.",
    ),
    // No ways meet past the blocks of this callee, each of which returns. A
    // debugger has every register kept, so that a block one way holds and another
    // does not escapes where the two meet, and its scope is not inlined: under one
    // this callee alone is split.
    construct(
        "no Boolean after many, given to a tiny callee whose ways never meet",
        10,
        "fuel:: fuel - 4. j#:: 0. [j# < 40] whileTrue: [
        j#:: j# + 1. f#:: self either: f# * 0.5 if: (self mostly: j# \\\\ 32 of: 1 or: passer)].
      RAN. self noteFloat: f#. b#:: b# + NEXT.",
    ),
    // Callees in one another whose steps are dealt out for each program (`act`).
    construct(
        "callees in one another that make and read blocks",
        5,
        "fuel:: fuel - 12. k#:: [:x# | x# + a#]. j#:: 0. [j# < 18] whileTrue: [
        j#:: j# + 1.
        a#:: a# + (around act: k# at: j# round: log rare: (self mostly: j# of: 17 or: passer)) \\\\ 100003].
      RAN. b#:: b# + NEXT.",
    ),
    construct(
        "callees in one another given a block that returns",
        3,
        "fuel:: fuel - 12. j#:: 0. [j# < 18] whileTrue: [
        j#:: j# + 1.
        a#:: a# + (around act: [:x# | x# = 6 ifTrue: [RAN. ^self note: a# + j#]. x# + j#]
          at: j# round: log rare: (self mostly: j# of: 13 or: passer)) \\\\ 100003].
      RAN. b#:: b# + NEXT.",
    ),
    construct(
        "a message not understood",
        3,
        "b#:: chooser missing: [:x# | RAN. a#:: a# + x#. MORE NEXT].",
    ),
    // Returns from the method out of a block.
    construct(
        "a return from a block",
        4,
        "COND ifTrue: [self once: [:x# | | y# ::= x#. | y#:: y# + NEXT. RAN. ^self note: y# + a#]].",
    ),
    construct(
        "a return from a block a loop runs",
        6,
        "b#:: self each: [:x# | a#:: a# + x#. (COND and: [x# > 1]) ifTrue: [RAN. ^a# + NEXT]. x#].",
    ),
    construct(
        "a return from a block's later run",
        8,
        "b#:: self each: [:x# | b#:: b# + NEXT. COND ifTrue: [RAN. ^self note: a# + x#]. x#].",
    ),
    construct(
        "a return from a later run of a block in a block",
        8,
        "b#:: self each: [:x# | self each: [:y# |
        a#:: a# + NEXT. COND ifTrue: [RAN. ^self note: x# + y#]. x# + y#]].",
    ),
    construct(
        "a return from blocks in blocks",
        3,
        "b#:: self once: [:x# | self once: [:y# | self down: 1 do: [:w# |
        COND ifTrue: [RAN. ^self note: x# + y# + w#]. INT]]].",
    ),
    construct(
        "a return past several methods",
        3,
        "b#:: self down: 4 do: [:x# | COND ifTrue: [RAN. ^self note: a# + x#]. NEXT].",
    ),
    construct(
        "a return past methods that signalled what nothing handles",
        4,
        "b#:: self telling: [:x# | a#:: a# + NEXT. COND ifTrue: [RAN. ^self note: a# + x#]. x#].",
    ),
    construct(
        "a return through an ensured block",
        3,
        "b#:: [self down: 2 do: [:x# | COND ifTrue: [RAN. ^self note: a# + x#]. NEXT]]
        ensure: [a#:: a# + 1. MORE self note: a#].",
    ),
    construct(
        "a return through a curtailed block",
        3,
        "b#:: [self down: 2 do: [:x# | COND ifTrue: [^self note: a# + x#]. NEXT]]
        ifCurtailed: [RAN. a#:: a# + 1. self note: a#].",
    ),
    construct(
        "a return through handlers",
        3,
        "b#:: [[self once: [:x# | COND ifTrue: [RAN. ^self note: a# + x#]. NEXT]]
        on: Unmatched do: [:e | 0]] on: Error do: [:e | e return: 3].",
    ),
    construct(
        "a return out of a handler",
        3,
        "b#:: [self down: 1 do: [:x# | COND ifTrue: [Error new signal]. NEXT]]
        on: Error do: [:e | RAN. ^self note: a#].",
    ),
    construct(
        "a return out of a loop",
        3,
        "j#:: 0. [j# < 5] whileTrue: [
        j#:: j# + 1. (j# = 4 and: [COND]) ifTrue: [RAN. ^self note: j# + NEXT]].",
    ),
    construct(
        "a return out of a collection's loop",
        3,
        "{1. 2. 3} do: [:x# | (x# = 2 and: [COND]) ifTrue: [RAN. ^self note: x# + NEXT]. MORE b#:: b# + x#].",
    ),
    construct(
        "a return out of an ensure block",
        3,
        "b#:: [NEXT] ensure: [COND ifTrue: [RAN. ^self note: a#]].",
    ),
    construct(
        "a return to a method that is gone",
        2,
        "k#:: self returning. b#:: [k# value: INT] on: Error do: [:e | RAN. e return: 3].
      b#:: b# + NEXT.",
    ),
    // Simultaneous temporaries.
    construct(
        "simultaneous temporaries",
        4,
        "b#:: self once: [:x# | || y# = v# + 1. v# = NEXT. || RAN. y# + v#].",
    ),
    construct(
        "simultaneous temporaries of a method",
        3,
        "b#:: b# + (self simultaneously: INT). RAN. b#:: b# + NEXT.",
    ),
    construct(
        "simultaneous temporaries of an inlined block",
        3,
        "COND ifTrue: [|| s# = t# + n#. t# = n# * 2. n# = self tick: a#. || RAN. b#:: b# + s# + NEXT].",
    ),
    construct(
        "simultaneous temporaries that are blocks",
        3,
        "b#:: self once: [:x# |
        || y# = [:w# | w# + v#]. v# = NEXT. u# = (self each: y#) + v#. || RAN. u# + (y# value: 1)].",
    ),
    construct(
        "a simultaneous temporary that signals",
        3,
        "b#:: self once: [:x# |
        || y# = v# + (Exception new signal). v# = INT + (Exception new signal). || RAN. y# + NEXT].",
    ),
    construct(
        "a simultaneous temporary that returns",
        3,
        "b#:: self once: [:x# |
        || y# = v# + 1. v# = COND ifTrue: [RAN. ^self note: a#] ifFalse: [4]. || y# + NEXT].",
    ),
    construct(
        "simultaneous slots",
        2,
        "b#:: (Twined of: INT in: self) sum. RAN. b#:: b# + NEXT.",
    ),
    // Lazy slots, each in an object of its own, so that it is made anew.
    construct(
        "a lazy slot read far down",
        4,
        "o#:: {a#. Lazy of: d in: self}.
      b#:: self down: 3 do: [:x# | RAN. (o# at: 2) counted + x#]. b#:: b# + NEXT.",
    ),
    construct(
        "a lazy slot that signals",
        3,
        "o#:: {a#. Lazy of: d in: self}. b#:: (o# at: 2) signalled + NEXT + (o# at: 2) signalled. RAN.",
    ),
    construct(
        "a lazy slot whose initializer is left",
        3,
        "o#:: {a#. Lazy of: d in: self}. j#:: 0.
      [j# < 2] whileTrue: [
        j#:: j# + 1.
        b#:: b# + ([(o# at: 2) failing] on: Error do: [:e | RAN. e return: 4])].
      b#:: b# + NEXT.",
    ),
    construct(
        "a lazy slot that is a block",
        3,
        "o#:: {a#. Lazy of: d in: self}.
      b#:: self once: [:x# | RAN. ((o# at: 2) block value: x#) + ((o# at: 2) block value: NEXT)].",
    ),
    // Blocks as values.
    construct(
        "a block that answers a block",
        4,
        "b#:: ([:x# | [:y# | RAN. a#:: a# + 1. x# + y# + a#]] value: INT) value: NEXT.",
    ),
    construct(
        "a block kept in a slot",
        3,
        "stored:: [:x# | RAN. a#:: a# + x#. a#]. b#:: b# + NEXT + (self run: stored with: 3).",
    ),
    construct(
        "a block that outlives its method",
        3,
        "stored isNil ifTrue: [self keeping: a#]. b#:: b# + NEXT. stored isNil ifFalse: [RAN. b#:: b# + (self run: stored with: INT)].",
    ),
    construct(
        "blocks kept in an array",
        3,
        "blocks at: d \\\\ 4 + 1 put: [:x# | a#:: a# + x#. f# < 2.0 ifTrue: [a#] ifFalse: [0 - a#]].
      b#:: NEXT. blocks do: [:q# | q# isNil ifFalse: [RAN. b#:: b# + (self run: q# with: d)]].",
    ),
    construct(
        "collect:",
        3,
        "o#:: ({3. 1. d} collect: [:x# | RAN. a#:: a# + 1. x# + a#]). b#:: b# + NEXT + (o# at: 2).",
    ),
    construct(
        "inject:into:",
        3,
        "b#:: {1. INT. 3} inject: NEXT into: [:x# :y# | RAN. b#:: b# + y#. (x# + y#) \\\\ 1009].",
    ),
    construct(
        "cull:",
        3,
        "b#:: ([RAN. a#:: a# + 1. NEXT] cull: 5) + ([:x# | x# + a#] cull: 6 cull: 7).",
    ),
    construct(
        "a block given itself",
        3,
        "k#:: [:x# :q# | x# < 1 ifTrue: [RAN. NEXT] ifFalse: [b#:: b# + x#. q# value: x# - 1 value: q#]].
      b#:: b# + (k# value: 3 value: k#).",
    ),
    construct(
        "blocks composed",
        3,
        "k#:: self compose: [:x# | RAN. x# + a#] with: (self compose: [:y# | y# * 2] with: [:w# | w# + NEXT]).
      b#:: k# value: INT.",
    ),
    construct(
        "a method that keeps a block it is given",
        2,
        "o#:: self make: [RAN. a#:: a# + 1. FLOAT] and: FLOAT. self noteFloat: (o# at: 1).
      self noteFloat: (o# at: 2). o#:: {a#. o#}. b#:: b# + NEXT.",
    ),
    // Classes.
    construct(
        "an instance whose initializer runs blocks",
        3,
        "b#:: (Node of: INT in: self) weight. RAN. b#:: b# + NEXT.",
    ),
    construct(
        "an instance of a class with a superclass clause",
        3,
        "b#:: (Heavy of: INT in: self) weigh: NEXT. RAN.",
    ),
    construct(
        "super through a mixin",
        4,
        "b#:: (Mixed of: d in: self) weigh: NEXT. RAN.",
    ),
    construct(
        "super with a block and many arguments",
        3,
        "b#:: (Mixed of: d in: self)
        carry: [:x# | RAN. a#:: a# + x#. NEXT] with: INT and: a# and: INT and: b# and: d.",
    ),
    construct(
        "values",
        3,
        "RAN. (values Pair of: INT and: a#) = (values Pair of: a# and: a#) ifTrue: [b#:: b# + 1] ifFalse: [
        b#:: b# + (values Pair of: b# and: NEXT) sum].",
    ),
    construct(
        "values that are the runtime's",
        2,
        "(INT / 7) = (a# / 7) ifTrue: [b#:: b# + 1].
      RAN. self note: ('a' , b# printString) size. b#:: b# + NEXT + (INT / 3) floor.",
    ),
    construct(
        "eight arguments",
        3,
        "RAN. b#:: self sum: INT and: a# and: INT and: NEXT and: b# and: d and: INT and: a#.",
    ),
    construct(
        "a slot's setter as an expression",
        2,
        "b#:: b# + (taken:: INT) + NEXT + (taken:: a#) + taken. RAN.",
    ),
    // Numbers.
    construct(
        "floats across a call",
        4,
        "f#:: FLOAT. b#:: b# + NEXT. RAN. self noteFloat: f# + FLOAT.",
    ),
    construct(
        "floats a loop carries",
        4,
        "j#:: 0. self once: [:x# | | y# ::= f#. z# ::= 1.5. |
        [j# < 7] whileTrue: [
          RAN. z#:: y#. y#:: FLOAT + (y# * 0.5). j#:: j# + 1.
          j# = 6 ifTrue: [b#:: b# + NEXT]].
        self noteFloat: y# + z#. 1].",
    ),
    construct(
        "a float a loop stores now and then",
        3,
        "fuel:: fuel - 4. j#:: 0. [j# < 60] whileTrue: [
        j#:: j# + 1. j# \\\\ 29 = 3 ifTrue: [RAN. o#:: {j#. f#}]. f#:: f# * 0.5 + 0.25].
      self noteFloat: f#. b#:: b# + NEXT.",
    ),
    construct(
        "a negative zero",
        2,
        "f#:: 0.0 * (0.0 - 1.0). b#:: b# + NEXT. RAN. self noteFloat: f#.",
    ),
    construct(
        "a float compared",
        3,
        "FLOAT < FLOAT ifTrue: [RAN. MORE f#:: f# + 0.5] ifFalse: [RAN. MORE b#:: b# + NEXT].",
    ),
    construct(
        "large integers",
        3,
        "self once: [:x# | | y# ::= 4611686018427387904 + a#. |
        y#:: y# * 3 + NEXT. RAN. self note: y# // 7. self note: y# - (y# - INT). 1].",
    ),
    construct(
        "integers and floats together",
        2,
        "f#:: INT + FLOAT. RAN. self noteFloat: f# * 2. b#:: b# + NEXT.",
    ),
    // The runtime under the program's own feet.
    construct("a collection", 1, "RAN. MORE platform kernel garbageCollect. b#:: b# + NEXT."),
    construct(
        "a method replaced while it runs",
        3,
        "stops ifTrue: [RAN. self replace]. b#:: b# + NEXT.",
    ),
    construct(
        "an instance laid out anew under its methods",
        3,
        "stops ifTrue: [RAN. self relayout]. b#:: b# + NEXT.",
    ),
    // What `FRAME` counts, which no method holds.
    construct("a signal below every method", 0, ""),
    construct("a run an error ended", 0, ""),
];

/// Counts in the place of a construct: where `bottom:` signals, below every
/// method, and a run that an error no program handles by itself ended. A
/// generator that makes programs which fail early, all of them alike, would
/// find nothing.
pub(crate) const FOOT: usize = CONSTRUCTS.len() - 2;
pub(crate) const ENDED: usize = CONSTRUCTS.len() - 1;

/// What a debugger evaluates in a frame, `#` one of the program's methods: a
/// block over its variables, which outlives the evaluation. It copies what an inlined
/// block's temporary, `z#`, holds, whose register is another's once that block ends
/// (issue 447): no other inlined block's temporary has a name of these.
pub(crate) const BLOCKS: [&str; 9] = [
    "[a#:: a# + 10. a#]",
    "[f#:: f# * 2.0. a#:: a# + 1. (f# * 1.0e120) > 0.9 ifTrue: [3] ifFalse: [4]]",
    "[o#:: {(o# at: 1) + 1. 5}. o# at: 1]",
    "[b#:: b# + 100. self note: b#]",
    "[y#:: y# + 1000. y#]",
    "[v#:: v# + 1. y#:: y# + 2. v# + a#]",
    "[self note: a# + (o# at: 1)]",
    "| was ::= z#. | z#:: was. [was. a#:: a# + 5. a#]",
    "[x# + y# + a#]",
];

/// How deep the program of `seed` recurses.
pub(crate) fn depth(seed: u64) -> u64 {
    1 + seed % 3
}

/// A program made from a seed.
pub(crate) struct Program {
    pub(crate) source: String,
    /// How many numbered parts it has, those left out among them.
    pub(crate) parts: usize,
}

/// A method of a program: its number, and how many arguments it has beside
/// `d`, named `p`, `q` and so on.
#[derive(Clone, Copy)]
struct Method {
    number: usize,
    arguments: usize,
}

const ARGUMENTS: [&str; 6] = ["p", "q", "r", "s", "t", "u"];

impl Method {
    fn pattern(self) -> String {
        let mut text = format!("m{}: d", self.number);
        for argument in &ARGUMENTS[..self.arguments] {
            write!(text, " and: {argument}#").expect("a string takes it");
        }
        text
    }
}

struct Generator<'program> {
    dice: Dice,
    left_out: &'program BTreeSet<usize>,
    parts: usize,
    methods: Vec<Method>,
    /// The method written, and how deep in its statements.
    method: usize,
    nesting: usize,
}

impl Generator<'_> {
    /// The part `made` makes, or `without` where it is left out. It is made
    /// all the same, so that every later part is what it was.
    fn part(&mut self, without: &str, made: impl FnOnce(&mut Self) -> String) -> String {
        let number = self.parts;
        self.parts += 1;
        let text = made(self);
        if self.left_out.contains(&number) {
            without.to_owned()
        } else {
            text
        }
    }

    /// A call of the next method, or, in the last, of any while `d` lasts.
    fn next(&mut self) -> String {
        let is_last = self.method + 1 == self.methods.len();
        let called = if is_last {
            self.dice.roll(self.methods.len())
        } else {
            self.method + 1
        };
        let depth = if is_last { "d - 1" } else { "d" };
        let mut call = format!("self m{called}: {depth}");
        for _ in 0..self.methods[called].arguments {
            let argument = self.integer(1);
            write!(call, " and: {argument}").expect("a string takes it");
        }
        if is_last {
            format!("(d > 0 ifTrue: [{call}] ifFalse: [self bottom: d])")
        } else {
            format!("({call})")
        }
    }

    fn integer(&mut self, depth: usize) -> String {
        let kinds = if depth > 2 { 5 } else { 16 };
        match self.dice.roll(kinds) {
            0 => "a#".to_owned(),
            1 => "b#".to_owned(),
            2 => "d".to_owned(),
            3 => self.dice.roll(100).to_string(),
            4 => match self.methods[self.method].arguments {
                0 => "(o# at: 1)".to_owned(),
                count => format!("{}#", ARGUMENTS[self.dice.roll(count)]),
            },
            5 => format!("(self tick: {})", self.integer(depth + 1)),
            6 => {
                let (first, second) = (self.integer(depth + 1), self.integer(depth + 1));
                format!("({first} + {second})")
            }
            7 => format!("({} * 3 \\\\ 1009)", self.integer(depth + 1)),
            8 => {
                let condition = self.condition(depth + 1);
                let (first, second) = (self.integer(depth + 1), self.integer(depth + 1));
                format!("({condition} ifTrue: [{first}] ifFalse: [{second}])")
            }
            9 => {
                let (added, value) = (self.integer(depth + 1), self.integer(depth + 1));
                format!("([:w# | w# + {added}] value: {value})")
            }
            10 => {
                let (first, second) = (self.integer(depth + 1), self.integer(depth + 1));
                format!(
                    "([:x# :y# :w# :v# | x# - y# + w# - v#] valueWithArguments: {{{first}. 2. {second}. a#}})"
                )
            }
            11 => format!(
                "({} max: {})",
                self.integer(depth + 1),
                self.integer(depth + 1)
            ),
            12 => format!("(taken:: {})", self.integer(depth + 1)),
            13 => {
                let (first, second) = (self.integer(depth + 1), self.integer(depth + 1));
                format!(
                    "(self sum: {first} and: a# and: b# and: 1 and: {second} and: d and: 2 and: 3)"
                )
            }
            14 => "(o# at: 1)".to_owned(),
            _ => "([a#] value \\\\ 50)".to_owned(),
        }
    }

    fn float(&mut self, depth: usize) -> String {
        let kinds = if depth > 2 { 4 } else { 9 };
        match self.dice.roll(kinds) {
            0 | 1 => "f#".to_owned(),
            2 => ["0.5", "2.25", "3.0", "1.0e-200"][self.dice.roll(4)].to_owned(),
            3 => "(f# * 1.0e120)".to_owned(),
            4 => format!("({} * 0.5)", self.float(depth + 1)),
            5 => format!("({} + {})", self.float(depth + 1), self.float(depth + 1)),
            6 => format!("({} - 1.5)", self.float(depth + 1)),
            7 => format!("(self same: {})", self.float(depth + 1)),
            _ => {
                let condition = self.condition(depth + 1);
                let (first, second) = (self.float(depth + 1), self.float(depth + 1));
                format!("({condition} ifTrue: [{first}] ifFalse: [{second}])")
            }
        }
    }

    fn condition(&mut self, depth: usize) -> String {
        match self.dice.roll(if depth > 2 { 6 } else { 9 }) {
            0 => "stops".to_owned(),
            1 => "(d > 0)".to_owned(),
            2 => "(fuel \\\\ 2 = 0)".to_owned(),
            3 => "(a# \\\\ 3 = 1)".to_owned(),
            // One that the same block answers otherwise at its next run.
            4 | 5 => format!("(self turned: {})", 2 + self.dice.roll(2)),
            6 => format!(
                "({} < {})",
                self.integer(depth + 1),
                self.integer(depth + 1)
            ),
            7 => format!("({} < {})", self.float(depth + 1), self.float(depth + 1)),
            _ => format!(
                "({} = {})",
                self.integer(depth + 1),
                self.integer(depth + 1)
            ),
        }
    }

    /// None, one or two statements inside another.
    fn more(&mut self) -> String {
        if self.nesting >= 3 || self.dice.roll(3) > 0 {
            return String::new();
        }
        let count = 1 + self.dice.roll(2);
        (0..count).map(|_| self.statement(3)).collect()
    }

    /// A construct, its calls of the next method made one time in
    /// `calls_one_in`: for 1 one that calls it whatever its values are, or most
    /// programs would end above the method that signals.
    fn statement(&mut self, calls_one_in: usize) -> String {
        self.part("", |generator| {
            let calls = |construct: &Construct| {
                construct.text.contains("NEXT")
                    && !["COND", "stops", "isNil"]
                        .iter()
                        .any(|word| construct.text.contains(word))
            };
            let weights = (CONSTRUCTS.iter()).map(|construct| {
                construct.weight * usize::from(calls_one_in > 1 || calls(construct))
            });
            let index = generator.dice.weighed(weights);
            generator.nesting += 1;
            let text = generator.filled(index, calls_one_in);
            generator.nesting -= 1;
            text + " "
        })
    }

    /// The construct at `index`, each hole filled.
    fn filled(&mut self, index: usize, calls_one_in: usize) -> String {
        const HOLES: [&str; 6] = ["NEXT", "INT", "FLOAT", "COND", "MORE ", "RAN"];
        let mut rest = CONSTRUCTS[index].text;
        let mut text = String::new();
        while let Some((place, hole)) = (HOLES.iter())
            .filter_map(|hole| Some((rest.find(hole)?, *hole)))
            .min()
        {
            text += &rest[..place];
            rest = &rest[place + hole.len()..];
            text += &match hole {
                "NEXT" => self.part("1", |generator| {
                    let calls = generator.dice.roll(calls_one_in) == 0;
                    if calls {
                        generator.next()
                    } else {
                        generator.integer(1)
                    }
                }),
                "INT" => self.part("1", |generator| generator.integer(0)),
                "FLOAT" => self.part("0.5", |generator| generator.float(0)),
                "COND" => self.part("(d >= 0)", |generator| generator.condition(0)),
                "MORE " => self.more(),
                _ => format!("self ran: {}", index + 1),
            };
        }
        text + rest
    }

    /// A condition of `Around` or `Within`: a Boolean many times and then none, by
    /// the turn `index` or by what the callee was given.
    fn rarely(&mut self, index: &str) -> String {
        match self.dice.roll(4) {
            0 => "rare".to_owned(),
            kind => format!(
                "({index} + round \\\\ {} = 3 ifTrue: [passer] ifFalse: [{index} \\\\ 2 = 0])",
                [7, 13, 29][kind - 1]
            ),
        }
    }

    /// A loop of `Around` or `Within`, its condition a callee, a block or neither,
    /// which carries a `Float` and, where the condition never ends it, is left by a
    /// return.
    fn acting_loop(&mut self, callee: Option<&str>) -> String {
        // The callee's turns are the caller's times its own.
        let longest = if callee.is_some() { 6 } else { 2 };
        let most = [2, 3, longest][self.dice.roll(3)];
        let (before, condition, is_endless) = match self.dice.roll(5) {
            0 => ("", format!("self more: turn than: {most}"), false),
            1 => (
                "less:: [:x :y | x < y]. ",
                format!("less value: turn value: {most}"),
                false,
            ),
            2 => ("again:: [fixed >= 0]. ", "again value".to_owned(), true),
            3 => ("", "self goes".to_owned(), true),
            _ => ("", format!("turn < {most}"), false),
        };
        let steps: String = (0..2 + self.dice.roll(3))
            .map(|_| self.act("turn", 1, callee))
            .collect();
        let left = if is_endless {
            format!("turn >= {most} ifTrue: [turn:: 0. ^own + turn].")
        } else {
            String::new()
        };
        format!(
            "turn:: 0. {before}[{condition}] whileTrue: [
          turn:: turn + 1. sum:: sum * 0.5 + 1.25. {steps}{left}]. "
        )
    }

    /// A step of `Around` or `Within` at the turn `index`: a making that is none
    /// most times, a block read or made anew, a loop, an arm or a call of `callee`.
    /// Two makings follow one another, and a `Float` boxed where ways meet lies
    /// between them.
    fn act(&mut self, index: &str, depth: usize, callee: Option<&str>) -> String {
        const BLOCKS: [&str; 5] = [
            "block",
            "first",
            "second",
            "[:it | ^own + it]",
            "[:it | it + own]",
        ];
        self.part("", |generator| {
            let kind = generator.dice.roll(9);
            let text = match (kind, callee) {
                (0 | 1, _) => {
                    let condition = generator.rarely(index);
                    format!("{condition} ifTrue: [own:: own + 1].")
                }
                (2, _) => {
                    let block = BLOCKS[generator.dice.roll(3)];
                    format!("own:: own + ({block} value: {index}).")
                }
                (3, _) => {
                    let turn = [7, 50, 1000][generator.dice.roll(3)];
                    let block = BLOCKS[generator.dice.roll(3)];
                    format!("{index} = {turn} ifTrue: [^{block} value: 1].")
                }
                (4, _) => {
                    let block = BLOCKS[1 + generator.dice.roll(2)];
                    let held = ["round", index, "fixed"][generator.dice.roll(3)];
                    format!("{block}:: [:it | it + {held} + fixed].")
                }
                (5, _) if depth == 0 => generator.acting_loop(callee),
                (6, _) if depth < 2 => {
                    let turns = [2, 3, 5][generator.dice.roll(3)];
                    let [first, second] = [(); 2].map(|()| {
                        (0..2)
                            .map(|_| generator.act(index, 2, callee))
                            .collect::<String>()
                    });
                    format!("{index} \\\\ {turns} = 0 ifTrue: [{first}] ifFalse: [{second}].")
                }
                (7, Some(callee)) => {
                    let turn = [format!("{index} = 5"), "fixed = 4".to_owned()];
                    let turn = &turn[generator.dice.roll(2)];
                    let block = BLOCKS[generator.dice.roll(BLOCKS.len())];
                    let condition = generator.rarely(index);
                    format!(
                        "own:: own + (({turn} ifTrue: [reader] ifFalse: [{callee}])
            act: {block} at: {index} round: round rare: {condition})."
                    )
                }
                _ => format!("own:: own + {index}."),
            };
            text + " "
        })
    }

    /// The steps of the method of `Within`, or of `Around`, which calls it.
    fn acts(&mut self, callee: Option<&str>) -> String {
        (0..3 + self.dice.roll(4))
            .map(|_| self.act("at", 0, callee))
            .collect()
    }

    fn method(&mut self) -> String {
        // Too heavy to inline, or not.
        let heavy = "self yourself. ".repeat(if self.dice.roll(3) == 0 { 40 } else { 0 });
        let heavy = self.part("", |_| heavy);
        let before: String = (0..self.dice.roll(2)).map(|_| self.statement(3)).collect();
        let call = self.statement(1);
        let after: String = (0..self.dice.roll(3)).map(|_| self.statement(3)).collect();
        let method = self.methods[self.method];
        format!(
            "
    {} = (
      | a# ::= d * 3 + #. f# ::= 0.5. o# ::= {{d. #}}. b# ::= 0. j# ::= 0. k# ::= nil. |
      fuel:: fuel - 1. fuel < 0 ifTrue: [^d].
      {heavy}
      f#:: f# * 1.0e-120.
      {before}
      {call}
      {after}
      (f# * 1.0e120) > 0.7 ifTrue: [self note: 19].
      (f# * 1.0e120) > 1.7 ifTrue: [self note: 23].
      ^self note: a# + b# + j# + ((o# at: 1) * 7)
    )
",
            method.pattern()
        )
        .replace('#', &method.number.to_string())
    }
}

/// The program of `seed` without the parts `left_out`: two to five methods,
/// each calling the next in one of `CONSTRUCTS`' ways among others and holding a
/// `Float` nobody made an object of, an array and numbers across it, the last
/// recursing into one of them, until `bottom:` signals. After each signal the
/// program runs the blocks a debugger made and handed it, and keeps what each
/// answers, a block over the frame's variables, which it runs at once, again at
/// the next signal and once more when every frame returned. What it answers
/// says what each variable held.
///
/// It ends: every call of a method takes one from its budget, `fuel`, so does
/// every run of a block it kept, and `bottom:`, at whose signals a debugger or
/// a collection may do most, takes three. A construct whose loop turns often
/// takes about one for ten turns, so that no program runs many times as long
/// as most do, which under stress modes that act at every safepoint is minutes.
/// No other loop or recursion has a
/// bound that something else moves.
pub(crate) fn program(seed: u64, left_out: &LeftOut) -> Program {
    let mut dice = Dice::new(seed);
    let count = 2 + dice.roll(MOST_METHODS - 2);
    let methods = (0..count)
        .map(|number| Method {
            number,
            arguments: [0, 0, 0, 0, 1, 2, 4, 6][dice.roll(8)] * usize::from(number > 0),
        })
        .collect();
    let fuel = 22 + dice.roll(30);
    let mut generator = Generator {
        dice,
        left_out: &left_out.parts,
        parts: 0,
        methods,
        method: 0,
        nesting: 0,
    };
    let mut text = String::new();
    for method in 0..count {
        generator.method = method;
        text += &generator.method();
    }
    let (within, around) = (generator.acts(None), generator.acts(Some("within")));
    let source = (FRAME.replace("DEPTH", &depth(seed).to_string()))
        .replace("FUEL", &fuel.to_string())
        .replace("COUNTED", &CONSTRUCTS.len().to_string())
        .replace("FOOT", &(FOOT + 1).to_string())
        .replace("ENDED", &(ENDED + 1).to_string())
        .replace("PUSHED", &"self yourself. ".repeat(40))
        .replace("WITHIN", &ACTING.replace("STEPS", &within))
        .replace("AROUND", &ACTING.replace("STEPS", &around))
        .replace("METHODS", &text);
    Program {
        source,
        parts: generator.parts,
    }
}

/// The module an instance of which every program is handed by `values:`: a
/// class that stands in a program's own object, which is no value, makes none.
pub(crate) const VALUES: &str = "class Values = Value () (
  public class Pair of: first and: second = Value new (
    | public first = first. public second = second. |
  ) (
    public sum = (^first + second)
  )
)";

/// What `Within` and `Around` of a program understand, around the steps
/// `Generator::acts` deals out.
const ACTING: &str = "
      private more: x than: y = (^x < y)
      private goes = (^true)
      public act: block at: at round: round rare: rare = (
        | own ::= 1. less again first second turn ::= 0. fixed = round \\\\ 5.
          sum ::= round \\\\ 50 = 7 ifTrue: [3] ifFalse: [0.75]. |
        first:: [:it | it + fixed]. second:: [:it | it + 2].
        STEPS
        ^own + (sum * 1000) truncated
      )";

/// The program every one of them is, around its methods. Its `Exception` is a
/// class of its own, which `run:` handles, and `Told` is none of it: no handler
/// is found, so that a step out of a method that signals one goes on in it,
/// in the machine code it stands in. Its `defaultAction` is too heavy to inline:
/// the exception's stop comes at the first push after the search, which optimized
/// code that inlined it leaves out (issue 147).
const FRAME: &str = "
  class Subject usingPlatform: p = Object new (
    | made ::= Array new: 6. kept = Array new: 6. log ::= 0. stops ::= false. fuel ::= 0.
      platform = p. mirrors = p mirrors. counts = Array new: COUNTED.
      leaver = Leaver new. stayer = Stayer new.
      everyException = p kernel Exception. stored ::= nil. blocks = Array new: 4. taken ::= 0.
      chooser = Chooser new. keeper = Keeper new. passer = Passer new. public values ::= nil.
      turns ::= 0. reader = Reader new. within = Within new. around = Around new.
      refuser = Refuser new. |
  ) (
    class Answering = Object new (| public cull ::= nil. |) ()
    class Exception = everyException new () ()
    class Told = everyException new () (public defaultAction = (PUSHED^3))
    class Unmatched = Error new () ()
    class Chooser = Object new (| held ::= 0. |) (
      public ifTrue: action = (held:: held + 1. ^(self again: action) + 1)
      public ifTrue: action ifFalse: other = (^(self ifTrue: action) + other value)
      public deep: k ifTrue: action = (
        k = 0 ifTrue: [^self ifTrue: action].
        ^(self deep: k - 1 ifTrue: action) + 1)
      again: action = (
        | i ::= 0. r ::= 0. |
        [i < 2] whileTrue: [r:: r + action value. i:: i + 1].
        ^r \\\\ 1000)
      public doesNotUnderstand: message = (^(message arguments at: 1) value: 3)
    )
    class Leaver = Object new () (
      public act: action with: condition with: first with: second = (
        | own ::= 1. |
        condition ifTrue: [own:: own + 1].
        ^action value: first * 10 + second + own)
    )
    class Stayer = Object new () (
      public act: action with: condition with: first with: second = (^second)
    )
    class Passer = Object new () (
      public ifTrue: action = (^action value)
      public ifTrue: action ifFalse: other = (^action value)
    )
    class Reader = Object new () (
      public act: block at: at round: round rare: rare = (^block value: at)
    )
    class Refusing = Object new (| doesNotUnderstand ::= nil. |) ()
    class Refuser = Refusing new () (
      pass: block = (^block)
      public refuse = (self pass: [2]. super unknown. ^1)
    )
    class Within = Object new () (WITHIN
    )
    class Around = Object new () (AROUND
    )
    class Keeper = Object new (| held ::= nil. |) (
      public ifTrue: action = (held:: action. ^action value)
      public ifTrue: action ifFalse: other = (held:: action. ^action value + other value)
      public again = (held isNil ifTrue: [^0]. ^held value)
    )
    class Node of: d in: ways = Object new (
      | public weight ::= ways tick: d. ways = ways.
        other = ways each: [:x | weight:: weight + x. x]. |
      weight:: weight + other.
    ) (
      public weigh: value = (^weight + value + (tick: value))
      public carry: action with: a and: b and: c and: e and: f = (
        ^(action value: a) + b - c + e - f + weight
      )
    )
    class Heavy of: d in: ways = Node of: d + 1 in: ways (
      | more = ways each: [:x | x + 1]. |
      weight:: weight + more.
    ) (
      public weigh: value = (^(super weigh: value + 1) + more)
    )
    class Weighing by: amount = Object new (| amount = amount. |) (
      public weigh: value = (
        {1. 2} do: [:x | value + x = 3 ifTrue: [^super weigh: x]].
        ^(super weigh: value) + amount
      )
      public carry: action with: a and: b and: c and: e and: f = (
        ^(super carry: [:x | (action value: x) + amount] with: b and: a and: e and: c and: f) + 1
      )
    )
    class Mixed of: d in: ways = Heavy of: d in: ways <: Weighing by: d + 2 () (
      public weigh: value = (^(super weigh: value) + (once: [:x | super weigh: x]))
    )
    class Twined of: d in: ways = Object new (
      || public sum = first + second. first = second * 2. second = ways tick: d. ||
    ) ()
    class Lazy of: d in: ways = Object new (
      | tries ::= 0. ways = ways. depth = d. |
    ) (
      lazy public counted = (ways note: depth) + 1.
      lazy public signalled = (ways once: [:x | x + Exception new signal]) + counted.
      lazy public failing = attempt.
      lazy public block = [:x | tries:: tries + 1. x + tries + counted].
      attempt = (tries:: tries + 1. tries < 2 ifTrue: [Error new signal]. ^tries + 5)
    )
    here = (stops ifFalse: [^0]. ^1)
    public ran: index = (counts at: index put: (counts at: index) + 1. ^0)
    public note: value = (log:: ((log * 31 + value) \\\\ 1000003) asInteger. ^value \\\\ 100003)
    noteFloat: value = (
      self note: value printString size.
      ^self note: ((value * 1024.0) max: -1.0e6) asInteger
    )
    public tick: value = (^value \\\\ 7)
    turned: times = (turns:: turns + 1. ^turns \\\\ times = 0)
    same: value = (^value)
    public once: block = (^(block value: 1) + 1)
    public each: action = (
      | sum ::= 0. |
      sum:: sum + (action value: 1).
      sum:: sum + (action value: 2).
      ^sum \\\\ 1000
    )
    mostly: index of: turn = (^self mostly: index of: turn or: chooser)
    mostly: index of: turn or: other = (index = turn ifTrue: [^other]. ^index \\\\ 2 = 0)
    below: value = (^value < 30)
    below: value but: turn = (
      | more ::= value < 30. |
      (self mostly: value of: turn or: passer) ifTrue: [more:: value < 29].
      ^more
    )
    more: value if: condition = (
      | sum ::= value. |
      condition ifTrue: [sum:: sum + 1].
      ^sum
    )
    either: value if: condition = (
      | sum ::= value. |
      condition ifTrue: [sum:: sum + 1. ^sum] ifFalse: [^sum]
    )
    more: value times: count if: condition = (
      | sum ::= value. i ::= 0. |
      [i < count] whileTrue: [i:: i + 1. condition ifTrue: [sum:: sum + i]].
      ^sum
    )
    more: value if: first then: second = (
      | sum ::= self more: value if: first. |
      second ifTrue: [sum:: sum + 2].
      ^sum
    )
    nudge: value at: index but: turn = (
      | nudged ::= value * 0.5. |
      (self mostly: index of: turn) ifTrue: [nudged:: nudged + 1.0].
      ^nudged
    )
    leave: value with: condition but: turn = (
      | sum ::= value \\\\ 50. i ::= 0. actor |
      [i < 30] whileTrue: [
        i:: i + 1.
        (self mostly: i of: turn or: passer) ifTrue: [sum:: sum + 1].
        actor:: i = 12 ifTrue: [leaver] ifFalse: [stayer].
        actor act: [:left | ^left \\\\ 1000] with: condition with: 7 with: sum].
      ^sum
    )
    halve: value times: count but: turn = (
      | halved ::= value. i ::= 0. |
      [i < count] whileTrue: [
        i:: i + 1. halved:: halved * 0.5 + 0.25.
        (self mostly: i of: turn) ifTrue: [halved:: halved + 1.0]].
      ^halved
    )
    telling: action = (^(self tell: action) + 1)
    tell: action = (
      | sum ::= Told new signal. |
      sum:: sum + (action value: 1).
      ^(sum + (action value: 2)) \\\\ 1000
    )
    down: k do: action = (
      k = 0 ifTrue: [
        | s ::= 0. i ::= 0. |
        [i < 3] whileTrue: [s:: s + (action value: i). i:: i + 1].
        ^s \\\\ 1000].
      ^(self down: k - 1 do: action) + k
    )
    run: block with: value = (
      fuel:: fuel - 1. fuel < 0 ifTrue: [^0].
      ^(block value: value) \\\\ 1000
    )
    returning = (^[:x | ^x])
    keeping: value = (| held ::= value. | stored:: [:x | held:: held + x. held]. ^0)
    compose: first with: second = (^[:x | first value: (second value: x)])
    make: block and: value = (
      | keeps ::= value. |
      keeps:: keeps + 1.0.
      ^{block value. keeps}
    )
    simultaneously: count = (
      || first = second + third value. second = self tick: count. third = [second + 1]. ||
      ^first + second
    )
    sum: a and: b and: c and: e and: f and: g and: h and: i = (
      ^((a + b + c - e) + (f - g) + (h * i)) \\\\ 1009
    )
    runMade = (
      | index ::= 1. block |
      [index <= 6] whileTrue: [
        block:: made at: index.
        block isNil ifFalse: [
          made at: index put: nil.
          (kept at: index) isNil ifFalse: [self note: (kept at: index) value].
          kept at: index put: block value.
          self note: (kept at: index) value].
        index:: index + 1].
      ^0
    )
    runKept = (
      | index ::= 1. |
      [index <= 6] whileTrue: [
        (kept at: index) isNil ifFalse: [self note: (kept at: index) value].
        kept at: index put: nil. made at: index put: nil.
        index:: index + 1].
      ^0
    )
    bottom: d = (
      | answer |
      fuel:: fuel - 3. fuel < 0 ifTrue: [^d].
      self ran: FOOT.
      self here.
      answer:: Exception new signal.
      self runMade.
      self here.
      answer:: answer + Exception new signal.
      self runMade.
      ^answer
    )
METHODS
    edit = (^(mirrors ClassMirror reflecting: self class) mixin declaration asBuilder)
    replace = (
      | builder = edit. |
      builder instanceSide methods addFromSource:
        'once: block = (^(block value: 1) + 2 - 1)'.
      builder install.
      ^0
    )
    relayout = (
      | builder = edit. |
      builder header source:
        'class Subject usingPlatform: p = Object new (
    | log ::= 0. made ::= Array new: 6. kept = Array new: 6. stops ::= false. fuel ::= 0.
      taken ::= 0. platform = p. mirrors = p mirrors. counts = Array new: COUNTED.
      leaver = Leaver new. stayer = Stayer new.
      everyException = p kernel Exception. stored ::= nil. blocks = Array new: 4. chooser = Chooser new.
      keeper = Keeper new. passer = Passer new. public values ::= nil. turns ::= 0.
      reader = Reader new. within = Within new. around = Around new. refuser = Refuser new. |
  )'.
      builder install.
      ^0
    )
    public warm = (stops:: false. 4 timesRepeat: [self run: DEPTH]. ^0)
    public run = (stops:: true. ^self run: DEPTH)
    public take: handed = (made:: handed. ^0)
    public runAfresh: value = (stored:: nil. ^self run: value)
    public forget = (1 to: counts size do: [:index | counts at: index put: 0]. ^0)
    public count: index = (^counts at: index)
    public run: value = (
      | answer |
      log:: 0. fuel:: FUEL. taken:: 0. turns:: 0.
      (counts at: 1) isNil ifTrue: [self forget].
      1 to: 4 do: [:index | blocks at: index put: nil].
      answer:: [[(self m0: value) + 0] on: Error do: [:signalled |
        self ran: ENDED. self note: 29. signalled return: 5]]
        on: Exception do: [:signalled | signalled resume: 7].
      [[self runKept. answer:: (self note: answer) asInteger] on: Error do: [:signalled |
        answer:: 5. signalled return: 5]] on: Exception do: [:signalled |
        answer:: 5. signalled return: 5].
      ^answer * 1000003 + log
    )
  ) : ()
";
