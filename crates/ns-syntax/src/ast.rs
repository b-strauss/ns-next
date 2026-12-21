//! Abstract syntax tree for a compilation unit of either dialect,
//! Newspeak3 or NewspeakNext (`Dialect`).

use crate::comment::CommentKind;
use crate::span::Span;
use crate::token::TokenKind;

#[derive(Debug, Clone, PartialEq)]
pub struct Module {
    /// The language id that opens the module, e.g. `Newspeak3`; `None` when
    /// the source leaves it out.
    pub language_id: Option<Identifier>,
    /// The dialect the lexer decided before the module's first token
    /// (`r[lex.next.dialect]`), which on a source the lexer accepts is the
    /// one the language id selects (`r[syntax.language-id]`): Newspeak3 for
    /// no id and for an id the parser refused, which only an editor's
    /// recovered module carries.
    pub dialect: Dialect,
    /// The category string before the root class; `None` when the source
    /// leaves it out.
    pub category: Option<Category>,
    pub root_class: ClassDeclaration,
    /// The comments attached to the module, in source order (the rule is
    /// `attach.rs`'s).
    pub comments: Vec<AttachedComment>,
    pub span: Span,
}

/// The dialect a module is written in, which its language id selects
/// (`r[syntax.language-id]`, `r[syntax.dialect]`). Both derive the same
/// trees but where a production of NewspeakNext's own says otherwise: so
/// far its brackets (`Dialect::brackets`) -- class bodies and method
/// bodies in braces without `=`, closures in braces, tuples in brackets
/// and a `[` after a name opening type arguments --, its class header
/// with `extends` and `with`, and its types -- a tuple type in brackets,
/// a block type in braces, a bound after `satisfies` and a closing `>`
/// never split (the `syntax.next` rules).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Dialect {
    /// Bracha's Newspeak3, selected by `Newspeak3` and by a module without
    /// a language id.
    #[default]
    Newspeak3,
    /// ns-next's own dialect, selected by `NewspeakNext`.
    NewspeakNext,
}

impl Dialect {
    /// The dialect the language id `id` names; `None` for an id the
    /// grammar refuses (`r[syntax.language-id.unknown]`).
    pub fn of_language_id(id: &str) -> Option<Dialect> {
        match id {
            "Newspeak3" => Some(Dialect::Newspeak3),
            "NewspeakNext" => Some(Dialect::NewspeakNext),
            _ => None,
        }
    }

    /// The brackets the dialect writes its groups in: Newspeak3's class
    /// bodies and method bodies in parentheses, its blocks in brackets and
    /// its tuples in braces, a method's body after an `=`; NewspeakNext's
    /// bodies and blocks in braces and its tuples in brackets, a method's
    /// body right after its pattern (`r[syntax.next.class-body]`,
    /// `r[syntax.next.method]`, `r[syntax.next.block]`,
    /// `r[syntax.next.tuple]`).
    pub fn brackets(self) -> Brackets {
        let parentheses = Bracket {
            open: TokenKind::LeftParenthesis,
            close: TokenKind::RightParenthesis,
            open_text: "(",
            close_text: ")",
        };
        let square = Bracket {
            open: TokenKind::LeftBracket,
            close: TokenKind::RightBracket,
            open_text: "[",
            close_text: "]",
        };
        let braces = Bracket {
            open: TokenKind::LeftBrace,
            close: TokenKind::RightBrace,
            open_text: "{",
            close_text: "}",
        };
        match self {
            Dialect::Newspeak3 => Brackets {
                body: parentheses,
                block: square,
                tuple: braces,
                equals_before_body: true,
            },
            Dialect::NewspeakNext => Brackets {
                body: braces,
                block: braces,
                tuple: square,
                equals_before_body: false,
            },
        }
    }

    /// The rule a refusal at a class body's, a method's, a block's or a
    /// tuple's brackets names, given Newspeak3's: Newspeak3's own, and in
    /// NewspeakNext the rule of the construct its brackets are, a class
    /// body's every group under `r[syntax.next.class-body]`, as the
    /// formal model's reference parser labels them.
    pub fn bracket_rule(self, newspeak3: &'static str) -> &'static str {
        match self {
            Dialect::Newspeak3 => newspeak3,
            Dialect::NewspeakNext => match newspeak3 {
                "syntax.class-header"
                | "syntax.class-body"
                | "syntax.instance-side"
                | "syntax.class-side" => "syntax.next.class-body",
                "syntax.method" => "syntax.next.method",
                "syntax.block" => "syntax.next.block",
                "syntax.tuple" => "syntax.next.tuple",
                other => other,
            },
        }
    }

    /// The rule a refusal names where NewspeakNext's production differs
    /// from Newspeak3's by more than its brackets: `newspeak3` in
    /// Newspeak3 and `next` in NewspeakNext, as the formal model's
    /// reference parser labels the two dialects' productions -- a type's
    /// tuple and block brackets (`r[syntax.next.type]`), a class's type
    /// parameters (`r[syntax.next.type-parameters]`), a where clause
    /// (`r[syntax.next.where-clause]`) and a closing `>`
    /// (`r[syntax.next.closing-angle]`).
    pub fn rule_of(self, newspeak3: &'static str, next: &'static str) -> &'static str {
        match self {
            Dialect::Newspeak3 => newspeak3,
            Dialect::NewspeakNext => next,
        }
    }

    /// Whether a binary selector that begins with `>` is split where a
    /// `>` closes a type, a class's §6 type parameters or a pattern
    /// literal (`r[syntax.closing-angle]`): in Newspeak3 alone, since
    /// NewspeakNext's closing `>` is the token `>` and nothing else
    /// (`r[syntax.next.closing-angle]`).
    pub fn splits_closing_angle(self) -> bool {
        self == Dialect::Newspeak3
    }

    /// Whether a `||` is read as two `|` where the grammar expects one --
    /// a block's parameters' end, a slot section's delimiter
    /// (`r[syntax.vertical-bar]`): in Newspeak3 alone, since NewspeakNext's
    /// delimiter `|` is the token `|` alone and its simultaneous section's
    /// the token `||` (`r[syntax.next.vertical-bar]`).
    pub fn splits_double_bar(self) -> bool {
        self == Dialect::Newspeak3
    }
}

/// One kind of group: the token that opens it and the one that closes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bracket {
    pub open: TokenKind,
    pub close: TokenKind,
    pub open_text: &'static str,
    pub close_text: &'static str,
}

/// The groups a dialect writes in brackets of their own (`Dialect::brackets`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Brackets {
    /// A class's header, its instance side and its class side, and a
    /// method's body.
    pub body: Bracket,
    /// A block, the closure a primary writes.
    pub block: Bracket,
    /// A tuple.
    pub tuple: Bracket,
    /// Whether an `=` stands between a method's pattern and its body.
    pub equals_before_body: bool,
}

/// The module's category string (§8.1's `classCategory`).
#[derive(Debug, Clone, PartialEq)]
pub struct Category {
    /// The string unescaped, quotes left off.
    pub value: String,
    /// The string as written, quotes included.
    pub text: String,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessModifier {
    Public,
    Protected,
    Private,
}

/// A side of a class: the instance side, whose members follow the
/// header, or the class side after the `:` (`r[syntax.instance-side]`,
/// `r[syntax.class-side]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidePlace {
    Instance,
    Class,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClassDeclaration {
    pub access: Option<AccessModifier>,
    pub name: Identifier,
    /// The type parameters after the name, `<[K, V]>` or `[E <: Bound]`.
    pub type_parameters: Option<TypeParameters>,
    pub factory: Option<MessagePattern>, // absent form: `class C = Super (...)`
    /// The factory's return type, Newspeak3's `^<Type>` or NewspeakNext's
    /// `-> <Type>` (`r[syntax.next.return-type]`), the caret or the arrow
    /// left out.
    pub factory_return_type: Option<TypeAnnotation>,
    /// The factory's `where { ... }` clause.
    pub factory_where_clause: Option<WhereClause>,
    pub superclass: Option<SuperclassClause>,
    /// The `<:` clauses of a mixin application (§6.2), in written order; empty
    /// for a declaration with no `<:` at all. Each has the same shape as
    /// `superclass`, because §6.2's suffix is `(mixinOperator inheritanceClause)+`
    /// over §6.1's very production.
    pub mixin_applications: Vec<SuperclassClause>,
    pub instance_side: ClassBody,
    pub class_side: Option<ClassBody>, // the `: ( ... )` block
    /// The comments attached to the declaration, in source order (the rule is
    /// `attach.rs`'s).
    pub comments: Vec<AttachedComment>,
    pub span: Span,
}

impl ClassDeclaration {
    /// The class comment: the first comment in the header, before any slot
    /// or initializer expression -- one right after the header's `(`
    /// (`Inner(1)` on the instance side, before the slot section's bar and
    /// before the first initializer expression), else one leading the first
    /// header slot, else, the slot section declaring none, one leading the
    /// first initializer expression. A `///` after the `(` on its line is a
    /// remark on that line, not the class comment. `None` for a mixin
    /// application ended by `.`, which has no header.
    pub fn class_comment(&self) -> Option<&AttachedComment> {
        let side = &self.instance_side;
        side.delimiters?;
        let first_initializer = side.initializer_expressions.first();
        // `Inner(1)` follows the initializer expressions when no slot bar
        // stands between them and the `(`.
        let after_open = side.comments.iter().filter(|comment| {
            comment.anchor == Anchor::Inner(1)
                && first_initializer
                    .is_none_or(|statement| comment.span.end <= statement.span.start)
        });
        let leading_the_first_slot = side
            .header_slots
            .first()
            .map_or(&[][..], |slot| slot.comments.as_slice());
        let leading_the_first_initializer = match first_initializer {
            Some(statement) if side.header_slots.is_empty() => statement.comments.as_slice(),
            _ => &[],
        };
        let leading = leading_the_first_slot
            .iter()
            .chain(leading_the_first_initializer)
            .filter(|comment| comment.anchor == Anchor::Before);
        after_open.chain(leading).find(|comment| {
            !(comment.kind == CommentKind::Line && comment.placement == Placement::EndOfLine)
        })
    }
}

/// The opening and closing token of a bracketed construct, which an
/// editor folds between. `close` is `None` when the source has no closing
/// token there and the parser recovered without one; the construct then
/// ends where its node's span ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Delimiters {
    pub open: Span,
    pub close: Option<Span>,
}

/// A member of one side of a class, `sideDecl`'s `nestedClassDecl | lazySlotDecl |
/// methodDecl` (§6.3); a class side's `classSideDecl` holds methods only.
/// A nested class is boxed: it is several times the size of the other two.
#[derive(Debug, Clone, PartialEq)]
pub enum Member {
    Class(Box<ClassDeclaration>),
    LazySlot(SlotDeclaration),
    Method(MethodDeclaration),
}

/// One side of a class. The instance side is the header's group (its slots
/// and initializer expressions) and the members' group; the class side,
/// `: ( ... )`, has members only, every one a method.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassBody {
    /// The header's slots (instance side only), in written order.
    pub header_slots: Vec<SlotDeclaration>,
    pub initializer_expressions: Vec<Statement>, // instance side only; empty on class side
    /// The side's members in source order.
    pub members: Vec<Member>,
    /// The instance side's first `(` (the header's) and last `)` (the
    /// members'), or the class side's `( )`; `None` for a mixin
    /// application ended by `.`.
    pub delimiters: Option<Delimiters>,
    /// The instance side's members' `( )`, after the header's; `None` on a
    /// class side, for a mixin application ended by `.`, and when recovery
    /// found no `(` there.
    pub members_delimiters: Option<Delimiters>,
    /// The header's slot section, `| |` or `|| ||`; `None` without one and
    /// on a class side.
    pub slot_delimiters: Option<Delimiters>,
    /// The comments attached to the side, in source order (the rule is
    /// `attach.rs`'s).
    pub comments: Vec<AttachedComment>,
    pub span: Span,
}

impl ClassBody {
    /// The header's slots, then the lazy slots in source order: the order
    /// slot indices and image rows have always used.
    pub fn slots(&self) -> impl Iterator<Item = &SlotDeclaration> {
        self.header_slots.iter().chain(self.lazy_slots())
    }

    /// The methods, in source order.
    pub fn methods(&self) -> impl Iterator<Item = &MethodDeclaration> {
        self.members.iter().filter_map(|member| match member {
            Member::Method(method) => Some(method),
            _ => None,
        })
    }

    /// The nested classes, in source order.
    pub fn nested_classes(&self) -> impl Iterator<Item = &ClassDeclaration> {
        self.members.iter().filter_map(|member| match member {
            Member::Class(class) => Some(class.as_ref()),
            _ => None,
        })
    }

    /// The lazy slots, in source order.
    pub fn lazy_slots(&self) -> impl Iterator<Item = &SlotDeclaration> {
        self.members.iter().filter_map(|member| match member {
            Member::LazySlot(slot) => Some(slot),
            _ => None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SuperclassClause {
    /// What the clause's unary send names its class by: a name after an
    /// optional prefix, or in NewspeakNext a name sent to a parenthesized
    /// expression (`r[syntax.next.inheritance-clause.parenthesized]`).
    pub receiver: SuperclassReceiver,
    /// Type arguments written right after the receiver, `Collection[E]`.
    pub receiver_type_arguments: Option<TypeArguments>,
    pub messages: Vec<MessageSend>, // trailing `message?` (0 or more sends)
    /// The comments attached to the clause, in source order (the rule is
    /// `attach.rs`'s).
    pub comments: Vec<AttachedComment>,
    pub span: Span,
}

impl SuperclassClause {
    /// The name the clause's unary send sends, `Panel` in `extends (platform
    /// ui) Panel` as in `= Panel`: the class it names.
    pub fn name(&self) -> &Identifier {
        match &self.receiver {
            SuperclassReceiver::Name { name, .. }
            | SuperclassReceiver::Parenthesized { name, .. } => name,
        }
    }

    /// The prefix before the name, `self`, `super` or `outer` and a name;
    /// `None` without one and for a parenthesized receiver.
    pub fn prefix(&self) -> Option<&SuperclassPrefix> {
        match &self.receiver {
            SuperclassReceiver::Name { prefix, .. } => prefix.as_ref(),
            SuperclassReceiver::Parenthesized { .. } => None,
        }
    }

    /// Whether the clause's receiver is NewspeakNext's parenthesized
    /// expression (`r[syntax.next.inheritance-clause.parenthesized]`).
    pub fn is_parenthesized(&self) -> bool {
        matches!(self.receiver, SuperclassReceiver::Parenthesized { .. })
    }

    /// Whether the clause names its class by a bare name: no prefix and
    /// no parenthesized receiver.
    pub fn is_bare(&self) -> bool {
        matches!(self.receiver, SuperclassReceiver::Name { prefix: None, .. })
    }
}

/// What a superclass clause's unary send goes to and the name it sends
/// (§6.1's `inheritanceClause → [inheritancePrefix] unarySelector
/// [message]`).
#[derive(Debug, Clone, PartialEq)]
pub enum SuperclassReceiver {
    /// The name, sent to the implicit receiver, `self`, `super` or `outer
    /// N`, which `prefix` says.
    Name {
        prefix: Option<SuperclassPrefix>,
        name: Identifier,
    },
    /// NewspeakNext's `(expression) Name`, the name sent to what the
    /// parenthesized expression evaluates to, §6.1's announced receiver
    /// (`r[syntax.next.inheritance-clause.parenthesized]`; issue 430).
    /// `expression` holds its parentheses as every parenthesized
    /// expression does.
    Parenthesized {
        expression: Box<Expression>,
        name: Identifier,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum SuperclassPrefix {
    SelfPrefix,
    SuperPrefix,
    Outer(Identifier),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SlotDeclaration {
    pub access: Option<AccessModifier>,
    pub name: Identifier,
    /// The `<Type>` after the name.
    pub type_annotation: Option<TypeAnnotation>,
    pub mutability: SlotMutability,
    pub initializer: Option<Expression>,
    /// §6.3.3: declared `lazy` in a class body -- initialized on first read
    /// of its getter, not by the instance initializer. Never set on a header
    /// slot or a temporary, which the grammar gives no `lazy` form.
    pub lazy: bool,
    /// A lazy slot's access modifier was written before `lazy` (`public
    /// lazy x`), not after it (`lazy public x`): the written order, which
    /// means nothing. `false` without an access modifier and on every slot
    /// that is not lazy.
    pub access_before_lazy: bool,
    /// §6.3.2: declared in a simultaneous slot clause, `|| ... ||`, whose
    /// initializers run as futures resolved at the clause's end
    /// (`docs/design/object-model.md`, "Simultaneous slots"). Never set on a
    /// lazy slot, which stands in no clause.
    pub simultaneous: bool,
    /// The comments attached to the slot, in source order (the rule is
    /// `attach.rs`'s).
    pub comments: Vec<AttachedComment>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotMutability {
    /// `name = expression.`  immutable, initialized
    Immutable,
    /// `name ::= expression.`  mutable, initialized
    MutableInitialized,
    /// `name.`  mutable, uninitialized
    MutableBare,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MethodDeclaration {
    pub access: Option<AccessModifier>,
    pub pattern: MessagePattern,
    /// The return type after the pattern, Newspeak3's `^<Type>` or
    /// NewspeakNext's `-> <Type>` (`r[syntax.next.return-type]`), the caret
    /// or the arrow left out.
    pub return_type: Option<TypeAnnotation>,
    /// The `where { ... }` clause after the pattern.
    pub where_clause: Option<WhereClause>,
    pub body: CodeBody,
    /// The body's `( )`.
    pub body_delimiters: Option<Delimiters>,
    /// The comments attached to the method, in source order (the rule is
    /// `attach.rs`'s).
    pub comments: Vec<AttachedComment>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MessagePattern {
    Unary {
        selector: Identifier,
        /// The selector's type parameters, `echo[R]`: names only, in the
        /// bracketed form.
        type_parameters: Option<TypeParameters>,
    },
    Binary {
        selector: Identifier,
        parameter: Parameter,
    },
    Keyword {
        parts: Vec<KeywordPart>,
        /// The type arguments of a generic first keyword, `pick[T]: x`.
        type_arguments: Option<TypeArguments>,
    },
}

/// A parameter of a message pattern or a block, and the `<Type>` after it.
#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: Identifier,
    pub type_annotation: Option<TypeAnnotation>,
}

/// One keyword of a keyword pattern and its parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct KeywordPart {
    /// The keyword without its colon.
    pub keyword: Identifier,
    pub parameter: Parameter,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CodeBody {
    pub temporaries: Vec<SlotDeclaration>,
    /// The temporaries' `| |`; `None` without any.
    pub temporaries_delimiters: Option<Delimiters>,
    pub statements: Vec<Statement>,
    /// The comments attached to the body, in source order (the rule is
    /// `attach.rs`'s).
    pub comments: Vec<AttachedComment>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub kind: StatementKind,
    /// The comments attached to the statement, in source order (the rule is
    /// `attach.rs`'s).
    pub comments: Vec<AttachedComment>,
    /// From the statement's first token (for a return Newspeak3's `^` or
    /// NewspeakNext's `return`, `r[syntax.next.return]`) to its last,
    /// the separating period excluded.
    pub span: Span,
}

impl Statement {
    /// A statement of `expression` alone, spanning it.
    pub fn of_expression(expression: Expression) -> Statement {
        Statement {
            span: expression.span,
            kind: StatementKind::Expression(expression),
            comments: Vec::new(),
        }
    }

    /// A statement returning `expression`, spanning the expression: one
    /// the compiler builds, which has no `^` or `return` in the source.
    pub fn of_return(expression: Expression) -> Statement {
        Statement {
            span: expression.span,
            kind: StatementKind::Return(expression),
            comments: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StatementKind {
    Expression(Expression),
    Return(Expression), // `^ expression`, NewspeakNext's `return expression`
}

/// An expression: its shape, and what surrounds the shape in the source
/// without changing what it means.
#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    pub kind: ExpressionKind,
    /// The parentheses around the shape, innermost first.
    pub parentheses: Vec<Parenthesis>,
    /// Type arguments written right after a name, `self`, `super`, `outer`
    /// or `true`, `false` and `nil`: `Box[Integer]`.
    pub type_arguments: Option<TypeArguments>,
    /// The parser made this node up; nothing in the source spells it (the
    /// implicit receiver of a send).
    pub synthesized: bool,
    /// The comments attached to this expression, in source order (the rule is
    /// `attach.rs`'s).
    pub comments: Vec<AttachedComment>,
    /// The shape's span, widened over the parentheses.
    pub span: Span,
}

impl Expression {
    /// An expression of `kind` with nothing around it, spanning `span`.
    pub fn bare(kind: ExpressionKind, span: Span) -> Expression {
        Expression {
            kind,
            parentheses: Vec::new(),
            type_arguments: None,
            synthesized: false,
            comments: Vec::new(),
            span,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parenthesis {
    pub delimiters: Delimiters,
}

/// A type, `<…>`, after a slot's, a temporary's or a parameter's name, or
/// a return type's `^` or NewspeakNext's `->` (`r[syntax.type]`). Like every annotation it has no
/// meaning (`r[syntax.type-annotation]`): the resolver and the compiler
/// ignore it. Its `<` and `>` are own tokens of the node it annotates, so
/// a comment around an annotation attaches as it does around a name; the
/// type expression inside is a node of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeAnnotation {
    pub expression: TypeExpression,
    /// The `<` and the `>`, which may be the first character of a binary
    /// selector the parser split (`r[syntax.closing-angle]`); `close` is
    /// `None` when recovery found none.
    pub delimiters: Delimiters,
    pub span: Span,
}

/// A type expression of the canonical type grammar (`r[syntax.type]`).
#[derive(Debug, Clone, PartialEq)]
pub struct TypeExpression {
    pub kind: TypeExpressionKind,
    /// The comments attached to the type expression, in source order (the
    /// rule is `attach.rs`'s).
    pub comments: Vec<AttachedComment>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeExpressionKind {
    /// `typePrimary`: a name and its type arguments, `Map[K, V]`.
    Primary(TypePrimary),
    /// `typeTerm` with at least one primary after its factor, each applied
    /// to what stands before it: `JS Array[String]`.
    Term {
        factor: Box<TypeExpression>,
        operators: Vec<TypePrimary>,
    },
    /// `typeExpr` with at least one operator: `A | B ; C`, which the
    /// grammar groups to the right, `A | (B ; C)`. Kept as the list of its
    /// operands, one more than its operators, so that a union of any length
    /// is no deeper than one node.
    Combined {
        operands: Vec<TypeExpression>,
        operators: Vec<TypeOperator>,
    },
    /// `blockType`: `[:A :B | R]`, `[R]`, `[]`. Each parameter is a type
    /// term.
    Block {
        parameters: Vec<TypeExpression>,
        /// One for each parameter: whether its `:` is the end of the
        /// keyword that spells the previous parameter's last name,
        /// `[:Class:Symbol]` (`r[syntax.type]`), rather than a token of
        /// its own.
        colons_in_keywords: Vec<bool>,
        result: Option<Box<TypeExpression>>,
    },
    /// `tupleType`: `{A. B}`, `{}`.
    Tuple(Vec<TypeExpression>),
    /// `"(" typeExpr ")"`.
    Parenthesized(Box<TypeExpression>),
}

/// `typePrimary`: a name -- a reserved word among them (`<Integer | nil>`)
/// -- and optional type arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct TypePrimary {
    pub name: Identifier,
    pub arguments: Option<TypeArguments>,
}

/// The operator of a combined type expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeOperator {
    /// `|`
    Bar,
    /// `;`
    Semicolon,
    /// `/`
    Slash,
}

impl TypeOperator {
    /// The operator as written.
    pub fn text(self) -> &'static str {
        match self {
            TypeOperator::Bar => "|",
            TypeOperator::Semicolon => ";",
            TypeOperator::Slash => "/",
        }
    }
}

/// `typeArguments`: `[`, type expressions separated by `,`, and `]`, after
/// a name, a unary selector or a generic keyword's name.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeArguments {
    pub arguments: Vec<TypeExpression>,
    /// From the `[` through the `]`.
    pub span: Span,
}

/// A class's or a unary selector's type parameters
/// (`r[syntax.type-parameters]`).
#[derive(Debug, Clone, PartialEq)]
pub struct TypeParameters {
    pub form: TypeParameterForm,
    pub parameters: Vec<TypeParameter>,
    /// From the first `<` or `[` through the last `]` or `>`.
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeParameterForm {
    /// The canonical grammar's `[E <: Bound, …]`, and a selector's `[R]`.
    Bracketed,
    /// Bracha §6's `<[K, V]>`, names only.
    Angled,
}

/// A type parameter's name and its bound after `<:`.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeParameter {
    pub name: Identifier,
    pub bound: Option<TypeExpression>,
}

/// `where { … }` after a message pattern and its return type
/// (`r[syntax.where-clause]`).
#[derive(Debug, Clone, PartialEq)]
pub struct WhereClause {
    pub entries: Vec<WhereEntry>,
    /// From `where` through the `}`.
    pub span: Span,
}

/// A where clause's entry: a name, an optional bound and an inference
/// expression after the `::`.
#[derive(Debug, Clone, PartialEq)]
pub struct WhereEntry {
    pub name: Identifier,
    pub bound: Option<TypeExpression>,
    /// The `::` was written as part of a setter keyword, `R:: receiverType`
    /// or `E <: B:: arg 1`, touching the name before it -- the entry's own
    /// or the bound's last primary's -- rather than as two `:` tokens.
    pub setter_keyword: bool,
    pub inference: InferenceExpression,
    pub span: Span,
}

/// A where clause's inference expression.
#[derive(Debug, Clone, PartialEq)]
pub enum InferenceExpression {
    /// `selector message of (inference)`.
    Message {
        selector: Selector,
        /// One span per selector token: a unary selector, a binary
        /// operator, or each keyword with its colon.
        selector_spans: Vec<Span>,
        argument: Box<InferenceExpression>,
        span: Span,
    },
    /// `arg n`, optionally `of (inference)`.
    Argument {
        /// The number as written.
        index: String,
        argument: Option<Box<InferenceExpression>>,
        span: Span,
    },
    /// `receiverType`.
    ReceiverType { span: Span },
    /// `returnType of (inference)`.
    ReturnType {
        argument: Box<InferenceExpression>,
        span: Span,
    },
}

impl InferenceExpression {
    pub fn span(&self) -> Span {
        match self {
            InferenceExpression::Message { span, .. }
            | InferenceExpression::Argument { span, .. }
            | InferenceExpression::ReceiverType { span }
            | InferenceExpression::ReturnType { span, .. } => *span,
        }
    }
}

/// A comment, kept in the AST at the node it belongs to.
#[derive(Debug, Clone, PartialEq)]
pub struct AttachedComment {
    pub kind: CommentKind,
    /// `Line`: the text after `///` on each line of the block, trailing
    /// whitespace removed. `Block`: the comment's lines from `(*` through
    /// `*)`, trailing whitespace removed; continuation lines keep their own
    /// leading whitespace.
    pub lines: Vec<String>,
    /// `Block`: the column, in `char`s from the start of its line, at which
    /// `(*` stood; the printer shifts the continuation lines by the
    /// difference to where it prints `(*`. `Line`: 0.
    pub column: u32,
    pub anchor: Anchor,
    /// Where the comment stood on its line, which the printer keeps: an
    /// `After` comment printed on a line of its own (`OwnLine`) is read
    /// back as leading the next node (`print_module`).
    pub placement: Placement,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// Before the node, after whatever precedes it.
    Before,
    /// After the node, before whatever follows it.
    After,
    /// Inside the node, after its `n`-th own token and the commentable
    /// children that follow that token, before its next own token
    /// (`attach.rs` lists each node's own tokens).
    Inner(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// Nothing but whitespace before it on its line (comments beside it
    /// count as nothing).
    OwnLine,
    /// Code before it on its line, a line break (or the end) after it
    /// (comments beside it count as nothing).
    EndOfLine,
    /// Code, or a delimiter, on both sides on the same line.
    Inline,
}

/// What an expression is, apart from what surrounds it.
#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionKind {
    Identifier(Identifier),
    Literal(Literal),
    /// `receiver selector: argument ...`, `receiver + argument`, `receiver
    /// unary`
    Send(Box<Send>),
    /// `receiver msg1; msg2; msg3`
    Cascade(Box<Cascade>),
    /// `name:: value`, a setter send at an expression's head (§5.4.3)
    Assign {
        target: Identifier,
        value: Box<Expression>,
        span: Span,
    },
    Block(Box<BlockExpression>),
    /// `{ a. b. c }`
    DynamicArray {
        elements: Vec<Expression>,
        span: Span,
    },
    /// NewspeakNext's interpolated string, `"x = \(x)!"`
    /// (`r[syntax.next.interpolation]`).
    Interpolation(Box<Interpolation>),
    /// NewspeakNext's object literal, `object extends P with M { } { }`,
    /// which the parser refuses as Newspeak3's, its tree kept for the
    /// editor (`r[syntax.next.object-literal]`,
    /// `r[syntax.gap.object-literal]`).
    ObjectLiteral(Box<ObjectLiteral>),
}

/// An interpolated string: its text before, between and after the
/// interpolated expressions, and each expression, in source order -- a
/// text, then an expression and a text for each `\( … )`
/// (`r[syntax.next.interpolation]`).
#[derive(Debug, Clone, PartialEq)]
pub struct Interpolation {
    pub parts: Vec<InterpolationPart>,
    pub span: Span,
}

impl Interpolation {
    /// The interpolated expressions, in source order.
    pub fn expressions(&self) -> impl Iterator<Item = &Expression> {
        self.parts.iter().filter_map(|part| match part {
            InterpolationPart::Expression(expression) => Some(expression),
            InterpolationPart::Text { .. } => None,
        })
    }
}

/// A part of an interpolated string.
#[derive(Debug, Clone, PartialEq)]
pub enum InterpolationPart {
    /// The text of a head, a middle or a tail token: `value` the text it
    /// holds, its escapes read and a multi-line string's indentation
    /// taken from the lines that begin in it
    /// (`literal_values::interpolation_values`), `text` the token as
    /// written, `"x = \(`, `) and \(`, `)!"`.
    Text {
        value: String,
        text: String,
        span: Span,
    },
    Expression(Expression),
}

/// A NewspeakNext object literal, `object`, an optional superclass clause
/// after `extends` and mixin applications after `with`, and a class body
/// (`r[syntax.next.object-literal]`), whose semantics is issue 134's: the
/// parser refuses it (`r[syntax.gap.object-literal]`) and keeps its tree
/// for the editor.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectLiteral {
    pub superclass: Option<SuperclassClause>,
    pub mixin_applications: Vec<SuperclassClause>,
    pub body: ClassBody,
    pub class_side: Option<ClassBody>,
    pub span: Span,
}

impl ExpressionKind {
    /// The span of the shape alone, without the parentheses around it: the
    /// key of every side table, so a parenthesised name finds the binding
    /// the bare one would.
    pub fn span(&self) -> Span {
        match self {
            ExpressionKind::Identifier(identifier) => identifier.span,
            ExpressionKind::Literal(
                Literal::Integer { span, .. }
                | Literal::Float { span, .. }
                | Literal::String { span, .. }
                | Literal::Symbol { span, .. }
                | Literal::Boolean { span, .. }
                | Literal::Nil { span },
            ) => *span,
            ExpressionKind::Literal(Literal::Pattern(pattern)) => pattern.span,
            ExpressionKind::Send(send) => send.span,
            ExpressionKind::Cascade(cascade) => cascade.span,
            ExpressionKind::Assign { span, .. } => *span,
            ExpressionKind::Block(block) => block.span,
            ExpressionKind::DynamicArray { span, .. } => *span,
            ExpressionKind::Interpolation(interpolation) => interpolation.span,
            ExpressionKind::ObjectLiteral(literal) => literal.span,
        }
    }
}

pub struct Send {
    pub receiver: Expression,
    pub message: MessageSend,
    pub span: Span,
}

/// A chain of messages, `a b c + d …`, nests a send per message through
/// its receivers, as deep as the source is long: the parser builds it in a
/// loop, and no depth guard bounds it, since every length is valid. Each
/// send's receiver chain is therefore dropped here link by link, so a
/// dropped chain never recurses deeper than the bracketed nesting the
/// depth guard does bound. An argument's own chain is its sends' to drop.
impl Drop for Send {
    fn drop(&mut self) {
        let mut receiver = std::mem::replace(&mut self.receiver, placeholder(self.span));
        while let ExpressionKind::Send(mut link) = receiver.kind {
            receiver = std::mem::replace(&mut link.receiver, placeholder(link.span));
        }
    }
}

/// A chain of messages is cloned link by link, for the reason it is
/// dropped so (see the `Drop` impl).
impl Clone for Send {
    fn clone(&self) -> Send {
        let (links, start) = self.receiver_chain();
        let mut receiver = start.clone();
        let mut index = links.len();
        loop {
            index -= 1;
            let link = links[index];
            let send = Send {
                receiver,
                message: link.message.clone(),
                span: link.span,
            };
            let Some(outer) = index.checked_sub(1) else {
                return send;
            };
            // The envelope around this link is the receiver of the link
            // outside it.
            let envelope = &links[outer].receiver;
            receiver = Expression {
                kind: ExpressionKind::Send(Box::new(send)),
                parentheses: envelope.parentheses.clone(),
                type_arguments: envelope.type_arguments.clone(),
                synthesized: envelope.synthesized,
                comments: envelope.comments.clone(),
                span: envelope.span,
            };
        }
    }
}

/// Two chains of messages are compared link by link, for the reason a
/// chain is dropped so (see the `Drop` impl): each link's message and
/// span, the expression around each inner link -- its parentheses, type
/// arguments, whether it is synthesized, its comments and span -- and the
/// receivers the chains start from. Each struct is destructured whole,
/// with no `..`, so that a field added to it fails to compile here rather
/// than being left out of the comparison.
impl PartialEq for Send {
    fn eq(&self, other: &Send) -> bool {
        let (links, start) = self.receiver_chain();
        let (other_links, other_start) = other.receiver_chain();
        links.len() == other_links.len()
            && links.iter().zip(&other_links).all(|(link, other_link)| {
                // The receiver is the next link, or the chain's start.
                let Send {
                    receiver: _,
                    message,
                    span,
                } = *link;
                let Send {
                    receiver: _,
                    message: other_message,
                    span: other_span,
                } = *other_link;
                message == other_message && span == other_span
            })
            // Every link but the innermost has a send as its receiver,
            // whose envelope is compared here and its kind as the next link.
            && links[..links.len() - 1]
                .iter()
                .zip(&other_links)
                .all(|(outer, other_outer)| {
                    let Expression {
                        kind: _,
                        parentheses,
                        type_arguments,
                        synthesized,
                        comments,
                        span,
                    } = &outer.receiver;
                    let Expression {
                        kind: _,
                        parentheses: other_parentheses,
                        type_arguments: other_type_arguments,
                        synthesized: other_synthesized,
                        comments: other_comments,
                        span: other_span,
                    } = &other_outer.receiver;
                    parentheses == other_parentheses
                        && type_arguments == other_type_arguments
                        && synthesized == other_synthesized
                        && comments == other_comments
                        && span == other_span
                })
            && start == other_start
    }
}

/// A chain of messages is formatted link by link, for the reason it is
/// dropped so (see the `Drop` impl): the receiver the chain starts from,
/// then each link from the innermost out, its message and span and, for
/// every link but the innermost, the expression around the link before
/// it -- its parentheses, type arguments, whether it is synthesized, its
/// comments and span -- as its `receiver`. Each struct is destructured
/// whole, with no `..`, so that a field added to it fails to compile here
/// rather than being left out of the output.
impl std::fmt::Debug for Send {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (links, start) = self.receiver_chain();
        formatter
            .debug_struct("Send")
            .field("start", start)
            .field("links", &ChainLinks(&links))
            .finish()
    }
}

/// A chain's links, outermost first as `Send::receiver_chain` answers
/// them, formatted innermost first.
struct ChainLinks<'a, 'chain>(&'a [&'chain Send]);

impl std::fmt::Debug for ChainLinks<'_, '_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ChainLinks(links) = *self;
        let mut list = formatter.debug_list();
        for index in (0..links.len()).rev() {
            // The receiver of every link but the innermost is the
            // expression around the link inside it, the next in the list.
            let receiver = (index + 1 < links.len()).then(|| &links[index].receiver);
            list.entry(&ChainLink {
                link: links[index],
                receiver,
            });
        }
        list.finish()
    }
}

/// One link of a chain, with the expression around the link inside it.
struct ChainLink<'a> {
    link: &'a Send,
    receiver: Option<&'a Expression>,
}

impl std::fmt::Debug for ChainLink<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Send {
            receiver: _,
            message,
            span,
        } = self.link;
        let mut link = formatter.debug_struct("SendLink");
        if let Some(receiver) = self.receiver {
            link.field("receiver", &Envelope(receiver));
        }
        link.field("message", message).field("span", span).finish()
    }
}

/// The expression around an inner link, its kind the link itself.
struct Envelope<'a>(&'a Expression);

impl std::fmt::Debug for Envelope<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Expression {
            kind: _,
            parentheses,
            type_arguments,
            synthesized,
            comments,
            span,
        } = self.0;
        formatter
            .debug_struct("Expression")
            .field("parentheses", parentheses)
            .field("type_arguments", type_arguments)
            .field("synthesized", synthesized)
            .field("comments", comments)
            .field("span", span)
            .finish()
    }
}

impl Send {
    /// The send's receiver and message, taken out of it: a send owns its
    /// drop, so its fields cannot be moved out of it by a pattern.
    pub fn into_receiver_and_message(mut self) -> (Expression, MessageSend) {
        let receiver = std::mem::replace(&mut self.receiver, placeholder(self.span));
        let message = MessageSend {
            selector: std::mem::replace(&mut self.message.selector, Selector::Unary(String::new())),
            arguments: std::mem::take(&mut self.message.arguments),
            eventual: self.message.eventual,
            type_arguments: self.message.type_arguments.take(),
            comments: std::mem::take(&mut self.message.comments),
            selector_spans: std::mem::take(&mut self.message.selector_spans),
            span: self.message.span,
        };
        (receiver, message)
    }

    /// This send and every send down its receivers, outermost first, and
    /// the receiver the chain starts from, which is no send. A walk over
    /// the tree takes a chain of messages from here rather than by
    /// recursing into each receiver: the chain is as deep as the source is
    /// long (see the `Drop` impl).
    pub fn receiver_chain(&self) -> (Vec<&Send>, &Expression) {
        let mut links = vec![self];
        let mut receiver = &self.receiver;
        while let ExpressionKind::Send(link) = &receiver.kind {
            links.push(link);
            receiver = &link.receiver;
        }
        (links, receiver)
    }
}

/// What stands in a send's receiver while the chain is taken apart.
fn placeholder(span: Span) -> Expression {
    Expression::bare(ExpressionKind::Literal(Literal::Nil { span }), span)
}

#[derive(Debug, Clone, PartialEq)]
pub struct MessageSend {
    pub selector: Selector,
    pub arguments: Vec<Expression>,
    /// Sent with `<-:` (§5.6). The runtime evaluates its receiver and
    /// arguments and then signals that it builds no actors.
    pub eventual: bool,
    /// Type arguments written right after a unary selector, `foo bar[E]`,
    /// or a generic first keyword's, `self make[Integer]: 3`.
    pub type_arguments: Option<TypeArguments>,
    /// The comments attached to the message, in source order (the rule is
    /// `attach.rs`'s).
    pub comments: Vec<AttachedComment>,
    /// One span per selector token in source order: the identifier of a
    /// unary selector, the operator of a binary one, each keyword with its
    /// colon. A debugger names a send's selector tokens by them. Empty for a
    /// message the compiler builds.
    pub selector_spans: Vec<Span>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cascade {
    pub receiver: Expression, // the receiver of the first message
    pub first: MessageSend,
    pub rest: Vec<MessageSend>, // each `; message`
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selector {
    Unary(String),
    Binary(String),
    Keyword(String), // full selector with colons, e.g. "at:put:"
}

#[derive(Debug, Clone, PartialEq)]
pub struct BlockExpression {
    pub parameters: Vec<Parameter>,
    pub body: CodeBody,
    /// The block's `[ ]`; `None` for a block the compiler builds.
    pub delimiters: Option<Delimiters>,
    /// The comments attached to the block, in source order (the rule is
    /// `attach.rs`'s).
    pub comments: Vec<AttachedComment>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    Integer {
        text: String,
        span: Span,
    }, // keep raw text; runtime parses/validates
    Float {
        text: String,
        span: Span,
    },
    /// `value` is unescaped; `text` is as written, quotes included
    /// (`'it''s'`, `"a"`).
    String {
        value: String,
        text: String,
        span: Span,
    },
    /// `value` is without the `#` and the quotes; `text` is as written
    /// (`#foo`, `#'a b'`, `#at:put:`).
    Symbol {
        value: String,
        text: String,
        span: Span,
    },
    Boolean {
        value: bool,
        span: Span,
    },
    Nil {
        span: Span,
    },
    /// §5.1.9's pattern literal, `<...>` (`r[syntax.pattern]`).
    Pattern(Box<Pattern>),
}

/// A pattern literal, `<`, a pattern and `>` (`r[syntax.pattern]`). What
/// it evaluates to is the semantics' to say; the runtime does not build
/// it yet. Its `<`, `>`, keywords, `_`, literals, `?` and names are its own
/// tokens; a nested pattern and a tuple are its children.
#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    pub body: PatternBody,
    /// The `<` and the `>`, which may be the first character of a binary
    /// selector the parser split (`r[syntax.closing-angle]`); `close` is
    /// `None` when recovery found none.
    pub delimiters: Delimiters,
    /// The comments attached to the pattern, in source order (the rule is
    /// `attach.rs`'s).
    pub comments: Vec<AttachedComment>,
    pub span: Span,
}

/// What stands between a pattern's angles.
#[derive(Debug, Clone, PartialEq)]
pub enum PatternBody {
    /// `_`, at its span.
    Wildcard(Span),
    Literal(PatternLiteral),
    /// One or more keywords, each with an optional value; none only in a
    /// pattern the parser refused.
    Keywords(Vec<PatternKeyword>),
}

/// A keyword of a keyword pattern and its value.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternKeyword {
    /// The keyword with its colon, `x:`.
    pub keyword: Identifier,
    /// Left out before `>` and before the next keyword, `<x: y: 1>`.
    pub value: Option<PatternValue>,
}

/// A keyword's value in a pattern.
#[derive(Debug, Clone, PartialEq)]
pub enum PatternValue {
    /// `_`, at its span.
    Wildcard(Span),
    Literal(PatternLiteral),
    /// `?` and a name, which whitespace may separate.
    Binding(Identifier),
    Nested(Box<Pattern>),
}

/// A pattern's literal (`patternLiteral`): a number, a string or a symbol,
/// each as the literal it is elsewhere, its spelling kept, or a tuple.
#[derive(Debug, Clone, PartialEq)]
pub enum PatternLiteral {
    Integer {
        text: String,
        span: Span,
    },
    Float {
        text: String,
        span: Span,
    },
    /// `value` is unescaped; `text` is as written.
    String {
        value: String,
        text: String,
        span: Span,
    },
    /// `value` is without the `#` and the quotes; `text` is as written.
    Symbol {
        value: String,
        text: String,
        span: Span,
    },
    /// A tuple, an `ExpressionKind::DynamicArray`, attached and printed as
    /// every tuple is.
    Tuple(Box<Expression>),
}

impl PatternLiteral {
    /// A number's, a string's or a symbol's spelling as written; `None`
    /// for a tuple.
    pub fn text(&self) -> Option<&str> {
        match self {
            PatternLiteral::Integer { text, .. }
            | PatternLiteral::Float { text, .. }
            | PatternLiteral::String { text, .. }
            | PatternLiteral::Symbol { text, .. } => Some(text),
            PatternLiteral::Tuple(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identifier {
    pub name: String,
    pub span: Span,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_compare_by_value() {
        let first = Literal::Nil {
            span: Span::new(0, 3),
        };
        let second = Literal::Nil {
            span: Span::new(0, 3),
        };
        assert_eq!(first, second);
    }

    /// `1 + 1 + …` is valid at any length, and its chain nests a send per
    /// `+`: 20,000 of them overflowed a 1 MiB stack when dropped.
    #[test]
    fn a_long_chain_of_sends_drops_on_a_small_stack() {
        const LINKS: u32 = 100_000;
        const STACK_BYTES: usize = 256 * 1024;
        std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn(|| {
                let mut chain = Expression::bare(
                    ExpressionKind::Literal(Literal::Nil {
                        span: Span::new(0, 0),
                    }),
                    Span::new(0, 0),
                );
                for link in 0..LINKS {
                    let span = Span::new(0, link);
                    let send = ExpressionKind::Send(Box::new(Send {
                        receiver: chain,
                        message: MessageSend {
                            selector: Selector::Unary("link".to_string()),
                            arguments: Vec::new(),
                            eventual: false,
                            type_arguments: None,
                            comments: Vec::new(),
                            selector_spans: Vec::new(),
                            span,
                        },
                        span,
                    }));
                    chain = Expression::bare(send, span);
                }
                drop(chain);
            })
            .expect("spawn the dropping thread")
            .join()
            .expect("the chain drops on a small stack");
    }

    /// A chain of messages is formatted link by link, so that `{:?}` of
    /// an expression whose chain is 100,000 messages long runs on a small
    /// stack, and every link is shown (`r[syntax.precedence]`).
    // spec: syntax.precedence
    #[test]
    fn a_long_chain_of_sends_formats_on_a_small_stack() {
        const LINKS: u32 = 100_000;
        const STACK_BYTES: usize = 256 * 1024;
        std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn(|| {
                let chain = chain_of(LINKS);
                let text = format!("{chain:?}");
                assert_eq!(text.matches("SendLink").count(), LINKS as usize);
                assert_eq!(text.matches("Unary(\"link\")").count(), LINKS as usize);
                assert_eq!(text.matches("Nil").count(), 1);
                let pretty = format!("{chain:#?}");
                assert_eq!(pretty.matches("SendLink").count(), LINKS as usize);
            })
            .expect("spawn the formatting thread")
            .join()
            .expect("the chain formats on a small stack");
    }

    /// A chain of `links` unary sends of `link` to `nil`, built in a loop.
    fn chain_of(links: u32) -> Expression {
        let mut chain = Expression::bare(
            ExpressionKind::Literal(Literal::Nil {
                span: Span::new(0, 0),
            }),
            Span::new(0, 0),
        );
        for link in 0..links {
            let span = Span::new(0, link);
            let send = ExpressionKind::Send(Box::new(Send {
                receiver: chain,
                message: MessageSend {
                    selector: Selector::Unary("link".to_string()),
                    arguments: Vec::new(),
                    eventual: false,
                    type_arguments: None,
                    comments: Vec::new(),
                    selector_spans: Vec::new(),
                    span,
                },
                span,
            }));
            chain = Expression::bare(send, span);
        }
        chain
    }

    /// The innermost send of `chain`, reached in a loop.
    fn innermost(chain: &mut Expression) -> &mut Send {
        let ExpressionKind::Send(send) = &mut chain.kind else {
            panic!("a chain is a send");
        };
        let mut send: &mut Send = send;
        while matches!(send.receiver.kind, ExpressionKind::Send(_)) {
            let ExpressionKind::Send(inner) = &mut send.receiver.kind else {
                unreachable!("the receiver is a send");
            };
            send = inner;
        }
        send
    }

    /// Two chains of 100,000 sends compare on a small stack, link by link
    /// as they drop, and a difference in the innermost link, in the
    /// receiver the chain starts from or in the parentheses around an
    /// inner link is seen: an editor's module is compared with `parse`'s
    /// whatever the length of its chains (`r[syntax.precedence]`).
    // spec: syntax.precedence
    #[test]
    fn two_long_chains_of_sends_compare_on_a_small_stack() {
        const LINKS: u32 = 100_000;
        const STACK_BYTES: usize = 256 * 1024;
        std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn(|| {
                let chain = chain_of(LINKS);
                let mut other = chain_of(LINKS);
                assert!(chain == other);
                innermost(&mut other).message.selector = Selector::Unary("other".to_string());
                assert!(chain != other);
                let mut other = chain_of(LINKS);
                innermost(&mut other).receiver.synthesized = true;
                assert!(chain != other);
                let mut other = chain_of(LINKS);
                let ExpressionKind::Send(outer) = &mut other.kind else {
                    panic!("a chain is a send");
                };
                outer.receiver.parentheses.push(Parenthesis {
                    delimiters: Delimiters {
                        open: Span::new(0, 1),
                        close: Some(Span::new(1, 2)),
                    },
                });
                assert!(chain != other);
                assert!(chain_of(LINKS) != chain_of(LINKS - 1));
            })
            .expect("spawn the comparing thread")
            .join()
            .expect("the chains compare on a small stack");
    }
}
