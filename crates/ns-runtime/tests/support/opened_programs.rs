//! Programs made from a seed, whose frames a debugger reads and opens while they
//! stand in machine code: by the runtime's own tests at a search for a handler
//! (`jit/opening_tests.rs`), and by `tests/debugger.rs` from another thread.

/// The seeds of the programs held here, each of which has a shape the others do
/// not: which are run, and nothing else, decides what is covered.
pub(crate) const SEEDS: std::ops::Range<u64> = 1..13;

/// How many blocks made over frames a program keeps at a time.
pub(crate) const KEPT: usize = 6;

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
}

/// How a method of a generated program calls the next, `NEXT`; `#` is the
/// method's number, which each of its variables ends in.
const CALLS: [&str; 9] = [
    "b#:: NEXT.",
    "b#:: self once: [:x# | | y# ::= x# + d. | y#:: y# + NEXT. a#:: a# + 1. y#].",
    "d >= 0
        ifTrue: [| z# ::= {d}. | b#:: NEXT. a#:: a# + (z# at: 1)]
        ifFalse: [b#:: 3].",
    "b#:: [NEXT] on: ZeroDivide do: [:e | 0].",
    "b#:: [NEXT] ensure: [self note: a#].",
    "b#:: 0. j#:: 0.
      [j# < 2] whileTrue: [
        | z# ::= j# * 5. |
        j#:: j# + 1.
        j# = 2 ifTrue: [b#:: b# + NEXT].
        b#:: b# + z#].",
    "b#:: self once: [:x# |
        | y# ::= x#. |
        y#:: y# + (self once: [:w# |
          | v# ::= w# + y#. |
          v#:: v# + NEXT. b#:: v#. v# + 1]).
        y# + a#].",
    "self once: [:x# | | y# ::= x#. | y#:: y# + NEXT. ^self note: y# + a#].",
    "k#:: [:x# | x# + a# + (o# at: 1)]. b#:: NEXT. b#:: b# + (k# value: 2).",
];

/// What a debugger evaluates in a frame, `#` one of the program's methods: a
/// block over its variables, which outlives the evaluation. It copies what an inlined
/// block's temporary, `z#`, holds, whose register is another's once that block ends
/// (issue 447).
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

/// The most methods a program has.
pub(crate) const MOST_METHODS: usize = 6;

/// How deep the program of `seed` recurses.
pub(crate) fn depth(seed: u64) -> u64 {
    1 + seed % 3
}

/// A program of two to five methods, each calling the next in one of `CALLS`'
/// ways and holding a `Float` nobody made an object of, an array and numbers
/// across it, the last recursing into one of them, until `bottom:` signals.
/// After each signal the program runs the blocks the debugger made and handed it,
/// and keeps what each answers, a block over the frame's variables, which it runs
/// at once, again at the next signal and once more when every frame returned. What
/// it answers says what each variable held.
pub(crate) fn program(seed: u64) -> String {
    let mut dice = Dice::new(seed);
    let count = 2 + dice.roll(MOST_METHODS - 2);
    let mut methods = String::new();
    for method in 0..count {
        let next = if method + 1 < count {
            format!("(self m{}: d)", method + 1)
        } else {
            let again = dice.roll(count);
            format!("(d > 0 ifTrue: [self m{again}: d - 1] ifFalse: [self bottom: d])")
        };
        // Too heavy to inline, or not.
        let heavy = "self yourself. ".repeat(if dice.roll(3) == 0 { 40 } else { 0 });
        let call = CALLS[dice.roll(CALLS.len())].replace("NEXT", &next);
        let body = format!(
            "
    m#: d = (
      | a# ::= d * 3 + #. f# ::= 0.5. o# ::= {{d. #}}. b# ::= 0. j# ::= 0. k# ::= nil. |
      {heavy}
      f#:: f# * 1.0e-120.
      {call}
      (f# * 1.0e120) > 0.7 ifTrue: [self note: 19].
      (f# * 1.0e120) > 1.7 ifTrue: [self note: 23].
      ^self note: a# + b# + j# + ((o# at: 1) * 7)
    )
"
        );
        methods += &body.replace('#', &method.to_string());
    }
    (GENERATED.replace("DEPTH", &depth(seed).to_string())).replace("METHODS", &methods)
}

const GENERATED: &str = "
  class Subject usingPlatform: platform = Object new (
    | made ::= Array new: 6. kept = Array new: 6. log ::= 0. stops ::= false.
      mirrors = platform mirrors. |
  ) (
    here = (stops ifFalse: [^0]. ^1)
    note: value = (log:: (log * 31 + value) \\\\ 1000003. ^value \\\\ 100003)
    once: block = (^(block value: 1) + 1)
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
        'class Subject usingPlatform: platform = Object new (
    | log ::= 0. made ::= Array new: 6. kept = Array new: 6. stops ::= false.
      mirrors = platform mirrors. |
  )'.
      builder install.
      ^0
    )
    public warm = (stops:: false. 40 timesRepeat: [self run: DEPTH]. ^0)
    public run = (stops:: true. ^self run: DEPTH)
    public take: handed = (made:: handed. ^0)
    public run: value = (
      | answer |
      log:: 0.
      answer:: [(self m0: value) + 0] on: Exception do: [:signalled | signalled resume: 7].
      self runKept.
      ^answer * 1000003 + log
    )
  ) : ()
";
