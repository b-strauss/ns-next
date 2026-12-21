//! Resolver entry point: `Module` -> `ResolvedModule`. See the runtime
//! spec's Resolver section for the algorithm this transcribes.

mod classes;
pub mod local_writes;
mod scope;
pub(crate) mod sends;

pub use classes::RootShape;
pub use classes::root_class_is_value;
pub(crate) use classes::{declared_members, own_member_names};
pub(crate) use classes::{root_clause_defect, root_shape};

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ns_syntax::Span;
use ns_syntax::ast::{self, Expression, ExpressionKind, Statement, StatementKind};

use crate::Symbol;
use crate::debugger::metadata::VariablePlace;
use crate::types::{Binding, EditorResolution, ResolveError, ResolvedModule, SourceOrigin};

use scope::{LocalScope, ScopeStack};
use sends::EnclosingClass;

/// A variable of a stopped frame an evaluated expression can name: one
/// entry of the frame's variable table (`debugger::metadata::VariableEntry`),
/// with whether an assignment may write it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FrameVariable {
    pub(crate) name: Symbol,
    /// Where the stopped frame reads it.
    pub(crate) place: VariablePlace,
    /// Whether an assignment may write it.
    pub(crate) assignability: Assignability,
    /// Whether the stopped frame holds it where it reads it: `false` for
    /// one the variables view shows as not available, which a read and
    /// an assignment alike refuse (`debugger::stack::available`).
    pub(crate) available: bool,
}

/// Whether an evaluated assignment may write a frame variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Assignability {
    /// A mutable local no block holds a copy of.
    Assignable,
    /// A parameter or an immutable local (§3.6): it declares no setter, so
    /// an assignment passes it by for one further out of the same name.
    NotAssignable,
    /// A mutable local a block may already hold a copy of, which the
    /// assignment would leave stale (`docs/design/debugger.md`, "Assigning
    /// a captured variable"): it declares a setter, so an assignment names
    /// it, and is refused.
    Captured,
    /// A vector variable whose frame has not made its vector yet -- stopped
    /// before its `MakeVector` (`docs/design/debugger.md`, "Evaluation"):
    /// it declares a setter, so an assignment names it, and is refused,
    /// since the value has nowhere to live, and a vector the assignment
    /// made would be replaced by the frame's own `MakeVector`.
    NotMade,
}

/// What an expression evaluated in a stopped frame is resolved against
/// (`docs/design/debugger.md`, decision 8, "Marking objects").
pub(crate) struct EvaluationScope<'a> {
    /// The stopped body's declaration chain, innermost first: an implicit
    /// receiver send of the expression is resolved as the body's own are.
    pub(crate) classes: &'a [EnclosingClass<'a>],
    /// The frame's variables, innermost scope's first: of two of one name
    /// the first is the one a read names.
    pub(crate) variables: &'a [FrameVariable],
    /// The marked labels the expression names, each spelled with its
    /// suffix: the expression's block takes the marked objects as its
    /// arguments, in this order.
    pub(crate) labels: &'a [Symbol],
}

/// What a `Resolver` resolving an evaluated expression knows beyond a
/// module's walk.
struct Evaluating<'a> {
    variables: &'a [FrameVariable],
    labels: &'a [Symbol],
}

/// Resolves `expression` as the body of a block standing in a stopped
/// frame (`docs/design/debugger.md`, decision 8): a marked label is the
/// block's parameter, a name the frame's variable table holds is
/// `Binding::FrameVariable`, and every other name is resolved against the
/// stopped body's class chain as the body's own names are. The first
/// error is the answer: an assignment to a variable that is not assignable,
/// a `^` anywhere, nested blocks included -- the block has no home a return
/// could leave for -- or any error a module's walk reports.
pub(crate) fn resolve_evaluation(
    expression: &mut ast::CodeBody,
    scope: &EvaluationScope,
) -> Result<Rc<HashMap<Span, Binding>>, String> {
    // A `FrameVariable` counts a variable in a `u16`; a table longer than
    // that is a frame of more variables than any body that fits the
    // registers has, and is refused rather than read in part.
    if scope.variables.len() > usize::from(u16::MAX) + 1 {
        return Err("the frame has more variables than an evaluation can name".to_string());
    }
    let mut resolver = Resolver {
        bindings: HashMap::new(),
        errors: Vec::new(),
        local_writes: HashSet::new(),
        kernel: false,
        evaluating: Some(Evaluating {
            variables: scope.variables,
            labels: scope.labels,
        }),
    };
    // The labels are named by the debugger, not written in the expression,
    // so its temporaries are the only names it declares.
    resolver.check_activation_names(&[], &expression.temporaries, "the expression");
    let mut scopes = ScopeStack::new();
    scopes.push(LocalScope::new(scope.labels, &expression.temporaries));
    resolver.resolve_local_initializers(&expression.temporaries, &mut scopes, scope.classes);
    for statement in &expression.statements {
        resolver.resolve_statement(statement, &mut scopes, scope.classes);
    }
    match resolver.errors.into_iter().next() {
        Some(error) => Err(error.message),
        None => {
            local_writes::rewrite_body(expression, &resolver.local_writes);
            Ok(Rc::new(resolver.bindings))
        }
    }
}

pub fn resolve(
    module: ast::Module,
    source: Rc<str>,
    origin: SourceOrigin,
) -> Result<ResolvedModule, Vec<ResolveError>> {
    resolve_with(module, source, origin, false)
}

/// `resolve`, for the shipped core-library modules alone -- `Kernel.ns`,
/// and the entries of `interpreter::core_library`'s table: additionally
/// marks each send to the root class's `vmMirror` with
/// `Binding::MirrorSend`. Only the bootstrap (`interpreter::kernel`,
/// `interpreter::core_library`) and crate-internal tests call it.
pub(crate) fn resolve_kernel(
    module: ast::Module,
    source: Rc<str>,
    origin: SourceOrigin,
) -> Result<ResolvedModule, Vec<ResolveError>> {
    resolve_with(module, source, origin, true)
}

/// The one body of `resolve` and `resolve_kernel`: `kernel` is the only
/// thing that differs, so a user module and the kernel can never be resolved
/// by two drifting copies of the walk.
fn resolve_with(
    mut module: ast::Module,
    source: Rc<str>,
    origin: SourceOrigin,
    kernel: bool,
) -> Result<ResolvedModule, Vec<ResolveError>> {
    let (bindings, errors, writes) = walk(&module, kernel);
    if errors.is_empty() {
        local_writes::rewrite_module(&mut module, &writes);
        Ok(ResolvedModule {
            module: Rc::new(module),
            source,
            origin,
            bindings: Rc::new(bindings),
            kernel,
            identity: None,
        })
    } else {
        Err(errors)
    }
}

/// `resolve`'s walk for the editor's language server, answering what it
/// found whether or not it found errors. Always the user path (`kernel` is
/// false): no `Binding::MirrorSend` is ever recorded here, so this entry
/// cannot be used to reach the VM mirror (`docs/design/core-library.md`,
/// "The VM mirror is the whole Rust boundary"), and `Kernel.ns` opened in an
/// editor shows its `vmMirror` sends as the ordinary sends they are to it.
///
/// The module keeps the source's own shape: a send `id: e` that writes a
/// local stays a send (`local_writes`), its target's binding keyed by the
/// keyword's name, as an assignment's is.
pub fn resolve_for_editor(module: ast::Module) -> EditorResolution {
    let (bindings, errors, _) = walk(&module, false);
    EditorResolution {
        module,
        bindings,
        errors,
    }
}

/// The walk every entry shares: the bindings, the errors, and the spans
/// of the sends that write a local (`local_writes`).
fn walk(
    module: &ast::Module,
    kernel: bool,
) -> (HashMap<Span, Binding>, Vec<ResolveError>, HashSet<Span>) {
    let mut resolver = Resolver {
        bindings: HashMap::new(),
        errors: Vec::new(),
        local_writes: HashSet::new(),
        kernel,
        evaluating: None,
    };
    resolver.resolve_class(&module.root_class, &[]);
    (resolver.bindings, resolver.errors, resolver.local_writes)
}

struct Resolver<'a> {
    bindings: HashMap<Span, Binding>,
    errors: Vec<ResolveError>,
    /// The span of each implicit-receiver send `id: e` that writes a local
    /// (`local_writes`), which the module's rewrite makes an assignment.
    local_writes: HashSet<Span>,
    /// Whether this is shipped core-library source, whose sends to
    /// `vmMirror` are marked (`resolve_kernel`). `false` for every user
    /// module.
    kernel: bool,
    /// The stopped frame an evaluated expression is resolved in
    /// (`resolve_evaluation`); `None` for every module's walk, which so
    /// records no `Binding::FrameVariable`.
    evaluating: Option<Evaluating<'a>>,
}

impl Resolver<'_> {
    /// `enclosing` is the chain of declarations around this one, innermost
    /// first. Each level borrows the member set of *its own* declaration,
    /// computed here as the walk enters it, so two classes of one simple name
    /// can never share or overwrite a set (`docs/design/dispatch.md`,
    /// "Resolution"). Nothing inherited goes in: §5.7 looks for the innermost
    /// lexically enclosing construct in which a member "is declared", and
    /// §2.3.1 proceeds "up the inheritance chain of self" only once no
    /// lexically visible declaration matches -- dispatch's job at run time.
    fn resolve_class(
        &mut self,
        declaration: &ast::ClassDeclaration,
        enclosing: &[EnclosingClass<'_>],
    ) {
        let name = Symbol::intern(&declaration.name.name);
        for duplicate in classes::duplicate_member_names(declaration) {
            self.errors.push(ResolveError {
                span: declaration.name.span,
                message: format!("class `{name}` has multiple definitions of `{duplicate}`"),
            });
        }
        if let Some(message) =
            classes::clause_count_error(declaration.mixin_applications.len(), &name.to_string())
        {
            self.errors.push(ResolveError {
                span: declaration.name.span,
                message,
            });
        }
        let own_members = classes::own_member_names(declaration);
        let class_chain: Vec<EnclosingClass<'_>> = std::iter::once(EnclosingClass {
            name,
            members: &own_members,
        })
        .chain(enclosing.iter().copied())
        .collect();

        // A module root's clauses are decided by the root rule alone
        // (`classes::root_clause_defect`), a resolve error here, so they
        // bind nothing: a receiver with no binding lowers to the deferred
        // `UnresolvedIdentifier`, and a root's clause receiver is never run.
        // Refusing `Missing` by name lookup while `Array` passed would be one
        // rule on two paths.
        if enclosing.is_empty() {
            if let Some((defect, span)) = classes::root_clause_defect(declaration) {
                self.errors.push(ResolveError {
                    span,
                    message: defect.describe(),
                });
            }
        } else {
            // The superclass clause's receiver (e.g. `Object` in `Object new`)
            // is evaluated "as if it occurred inside an instance method of the
            // enclosing class" (`newspeak-spec.pdf` §6.1; `docs/design/dispatch.md`,
            // "Binding variants") -- so it is resolved against the
            // chain of classes *enclosing* this declaration, not against this
            // class's own not-yet-existing member set.
            if let Some(clause) = &declaration.superclass {
                self.resolve_superclass_clause(clause, enclosing);
            }
            // §6.2 builds a mixin application out of §6.1's very `inheritanceClause`
            // production -- "followed by the mixin application operator `<:`,
            // followed by an inheritance clause" -- so each `<:` clause's receiver
            // is evaluated under the same rule as the superclass clause's, in the
            // same enclosing scope. That is why `resolve_superclass_clause` is
            // called for them rather than a second copy of the rule being written
            // here. Their deferred *message* arguments are resolved below, beside
            // the superclass clause's, for the same reason.
            for clause in &declaration.mixin_applications {
                self.resolve_superclass_clause(clause, enclosing);
            }
        }

        for method in declaration.instance_side.methods() {
            self.resolve_method(method, &class_chain);
        }
        if let Some(class_side) = &declaration.class_side {
            for method in class_side.methods() {
                self.resolve_method(method, &class_chain);
            }
        }
        // Slot initializers and initExprs execute in the instance
        // initializer's activation (`docs/design/object-model.md`,
        // "Instantiation", step 2: that activation is created with the
        // factory message's arguments), so this class's *own* factory
        // parameters are locals there -- exactly the way a method's own
        // parameters are locals in its body. `| t = platform transcript. |` inside
        // `class M usingPlatform: platform = Object new (...)` is the
        // single most common real Newspeak module idiom and depends on it.
        //
        // A class declaration with no explicit factory pattern (`class C =
        // Super (...)`) contributes no parameters, matching
        // `interpreter/instantiate.rs`'s `build_mixin`, which defaults such a
        // class's mixin `factory` to a bare unary `new` pattern. Parameter
        // order here is the same order `LocalScope::new` indexes by, which is
        // the order `Interpreter::instantiate` fills `Frame.arguments` with its
        // `factory_arguments` -- so `Binding::Local(i)` reads the right
        // argument at runtime.
        let factory_parameters: Vec<Symbol> = declaration
            .factory
            .as_ref()
            .map(pattern_parameter_names)
            .unwrap_or_default();
        if let Some(factory) = &declaration.factory {
            self.check_activation_names(
                &pattern_parameters(factory),
                &[],
                &format!("the factory of class `{name}`"),
            );
        }
        let mut scope = ScopeStack::new();
        scope.push(LocalScope::new(&factory_parameters, &[]));
        for slot in declaration.instance_side.slots() {
            // A lazy slot (§6.3.3) is resolved below, after this scope is
            // popped: its initializer is not part of the instance
            // initializer's activation.
            if slot.lazy {
                continue;
            }
            if let Some(initializer) = &slot.initializer {
                if slot.simultaneous {
                    self.resolve_simultaneous_initializer(initializer, &mut scope, &class_chain);
                } else {
                    self.resolve_expression(initializer, &mut scope, &class_chain);
                }
            }
        }
        for statement in &declaration.instance_side.initializer_expressions {
            self.resolve_statement(statement, &mut scope, &class_chain);
        }
        // The superclass clause's *deferred message* arguments (`m + 1` in
        // `= Base withBase: m + 1`) run in that same activation:
        // `newspeak-spec.pdf` §6.2 evaluates the clause's message on every
        // instantiation, in the instance initializer's own context, so this
        // class's factory parameters are in scope for them exactly as they
        // are for a slot initializer. The clause's *receiver* is resolved
        // separately, above, against the enclosing chain instead -- it is
        // evaluated once, when the declaration is evaluated, and never sees
        // a factory argument.
        //
        // §6.2 evaluates each `<:` clause's message in that same instance
        // initializer, after the superclass clause's, so its arguments see
        // the same factory parameters.
        for clause in declaration
            .superclass
            .iter()
            .chain(&declaration.mixin_applications)
        {
            if let Some(message) = crate::interpreter::nested::superclass_clause_message(clause) {
                for argument in &message.arguments {
                    self.resolve_expression(argument, &mut scope, &class_chain);
                }
            }
        }

        // A lazy slot's initializer (§6.3.3) runs when its getter is
        // invoked, not when the instance is built, so it is part of the
        // class body the spec's rule for the primary factory's parameters
        // excludes: they "are in scope in the instance initializer but not
        // in the rest of the class body" (§6). Resolve it the way
        // `resolve_method` resolves a unary method's body -- a fresh scope
        // with no locals but its own, over the same `class_chain` -- since
        // the compiler (a later task) lowers it as a zero-argument method
        // body.
        for slot in declaration.instance_side.slots() {
            if !slot.lazy {
                continue;
            }
            if let Some(initializer) = &slot.initializer {
                let mut lazy_scope = ScopeStack::new();
                lazy_scope.push(LocalScope::new(&[], &[]));
                self.resolve_expression(initializer, &mut lazy_scope, &class_chain);
            }
        }

        for nested in declaration.instance_side.nested_classes() {
            self.resolve_class(nested, &class_chain);
        }
        if let Some(class_side) = &declaration.class_side {
            for nested in class_side.nested_classes() {
                self.resolve_class(nested, &class_chain);
            }
        }
    }

    fn resolve_method(&mut self, method: &ast::MethodDeclaration, class_chain: &[EnclosingClass]) {
        self.check_activation_names(
            &pattern_parameters(&method.pattern),
            &method.body.temporaries,
            &format!("method `{}`", selector_of_pattern(&method.pattern)),
        );
        let parameter_names: Vec<Symbol> = pattern_parameter_names(&method.pattern);
        let mut scope = ScopeStack::new();
        scope.push(LocalScope::new(&parameter_names, &method.body.temporaries));
        self.resolve_local_initializers(&method.body.temporaries, &mut scope, class_chain);
        for statement in &method.body.statements {
            self.resolve_statement(statement, &mut scope, class_chain);
        }
    }

    /// §3.6: "It is a compile-time error to define a method or closure that
    /// has a parameter and a local with the same name." An activation has
    /// one parameter slot per formal parameter and one local slot per
    /// declaration, and a name must pick one of them, so two parameters or
    /// two locals of one name are the same error as a parameter and a local
    /// -- the rule's reason, applied to every pair (no prior art checks any
    /// of them: Primordial Soup's compiler checks a class's members only).
    /// Each later declaration of a name is reported, at its own span, naming
    /// the kind of the name's first declaration.
    fn check_activation_names(
        &mut self,
        parameters: &[&ast::Identifier],
        temporaries: &[ast::SlotDeclaration],
        owner: &str,
    ) {
        // A map, since a factory may declare thousands of parameters and a
        // linear search per declaration made the check quadratic.
        let mut seen: HashMap<&str, &'static str> = HashMap::new();
        let declarations = parameters
            .iter()
            .map(|parameter| (*parameter, "a parameter"))
            .chain(
                temporaries
                    .iter()
                    .map(|temporary| (&temporary.name, "a local")),
            );
        for (identifier, kind) in declarations {
            match seen.get(identifier.name.as_str()) {
                Some(first_kind) => self.errors.push(ResolveError {
                    span: identifier.span,
                    message: format!(
                        "{owner} declares `{}` twice, as {first_kind} and as {kind} (§3.6)",
                        identifier.name
                    ),
                }),
                None => {
                    seen.insert(&identifier.name, kind);
                }
            }
        }
    }

    /// A local slot's initializer runs in the activation it belongs to
    /// (§3.6), so it resolves in the scope its body's statements do.
    fn resolve_local_initializers(
        &mut self,
        temporaries: &[ast::SlotDeclaration],
        scope: &mut ScopeStack,
        chain: &[EnclosingClass],
    ) {
        for temporary in temporaries {
            if let Some(initializer) = &temporary.initializer {
                if temporary.simultaneous {
                    self.resolve_simultaneous_initializer(initializer, scope, chain);
                } else {
                    self.resolve_expression(initializer, scope, chain);
                }
            }
        }
    }

    /// §6.3.2: a simultaneous declaration's initializer runs inside a future's
    /// block (`compiler::simultaneous::future_block`), so it resolves in a
    /// scope of its own, one block deeper than its neighbours' -- a sibling
    /// or a factory parameter it reads is an outer local.
    fn resolve_simultaneous_initializer(
        &mut self,
        initializer: &Expression,
        scope: &mut ScopeStack,
        chain: &[EnclosingClass],
    ) {
        scope.push(LocalScope::new(&[], &[]));
        self.resolve_expression(initializer, scope, chain);
        scope.pop();
    }

    fn resolve_statement(
        &mut self,
        statement: &Statement,
        scope: &mut ScopeStack,
        chain: &[EnclosingClass],
    ) {
        if self.evaluating.is_some() && matches!(statement.kind, StatementKind::Return(_)) {
            self.errors.push(ResolveError {
                span: statement.span,
                message: crate::debugger::RETURN_FROM_AN_EVALUATION.to_string(),
            });
        }
        match &statement.kind {
            StatementKind::Expression(expression) | StatementKind::Return(expression) => {
                self.resolve_expression(expression, scope, chain)
            }
        }
    }

    /// The frame variable an evaluated expression's `name` reads: the first
    /// of that name, the innermost scope's -- the one the variables view
    /// shows -- or the refusal of a read of one not available; `None`
    /// outside an evaluation.
    fn frame_variable(&self, name: Symbol) -> Option<Result<u16, String>> {
        let evaluating = self.evaluating.as_ref()?;
        let position = evaluating
            .variables
            .iter()
            .position(|variable| variable.name == name)?;
        if !evaluating.variables[position].available {
            return Some(Err(format!("{name} {}", crate::debugger::NOT_AVAILABLE)));
        }
        Some(Ok(frame_variable_index(position)))
    }

    /// The frame variable `name:: e` writes in an evaluated expression, or
    /// the refusal of the assignment. As `ScopeStack::resolve_setter`
    /// passes a local without a setter by, a variable that is not
    /// assignable is passed by for one further out of the same name; one
    /// with none to pass on to, and a marked label, are refused -- the
    /// frame's own variable, never a slot of the same name, is what the
    /// user means -- and so is the mutable local it names when a block may
    /// already hold a copy of it, or when it is not available. `None`
    /// outside an evaluation, and for a name the frame does not hold.
    fn frame_variable_target(&self, name: Symbol) -> Option<Result<u16, String>> {
        let evaluating = self.evaluating.as_ref()?;
        let refusal = || Err(format!("{name} {}", crate::debugger::NOT_ASSIGNABLE));
        if evaluating.labels.contains(&name) {
            return Some(refusal());
        }
        let mut named = evaluating
            .variables
            .iter()
            .enumerate()
            .filter(|(_, variable)| variable.name == name)
            .peekable();
        named.peek()?;
        Some(
            match named.find(|(_, variable)| variable.assignability != Assignability::NotAssignable)
            {
                Some((_, variable)) if !variable.available => {
                    Err(format!("{name} {}", crate::debugger::NOT_AVAILABLE))
                }
                Some((_, variable)) if variable.assignability == Assignability::Captured => {
                    Err(format!("{name} {}", crate::debugger::CAPTURED))
                }
                Some((_, variable)) if variable.assignability == Assignability::NotMade => {
                    Err(format!("{name} {}", crate::debugger::NOT_MADE))
                }
                Some((position, _)) => Ok(frame_variable_index(position)),
                None => refusal(),
            },
        )
    }

    fn resolve_expression(
        &mut self,
        expression: &Expression,
        scope: &mut ScopeStack,
        chain: &[EnclosingClass],
    ) {
        match &expression.kind {
            ExpressionKind::Identifier(id) => self.resolve_identifier(id, scope, chain),
            // `parse` refuses an object literal (`r[syntax.gap.object-literal]`).
            ExpressionKind::Literal(_) | ExpressionKind::ObjectLiteral(_) => {}
            ExpressionKind::Interpolation(interpolation) => {
                for inner in interpolation.expressions() {
                    self.resolve_expression(inner, scope, chain);
                }
            }
            ExpressionKind::Send(send) => self.resolve_send(send, scope, chain),
            ExpressionKind::Cascade(cascade) => {
                self.resolve_expression(&cascade.receiver, scope, chain);
                self.resolve_message_send(&cascade.first, scope, chain);
                for message in &cascade.rest {
                    self.resolve_message_send(message, scope, chain);
                }
            }
            ExpressionKind::Assign { target, value, .. } => {
                self.resolve_setter_target(target, scope, chain);
                self.resolve_expression(value, scope, chain);
            }
            ExpressionKind::Block(block) => {
                let parameters: Vec<&ast::Identifier> = block
                    .parameters
                    .iter()
                    .map(|parameter| &parameter.name)
                    .collect();
                self.check_activation_names(&parameters, &block.body.temporaries, "a block");
                let parameter_names: Vec<Symbol> = block
                    .parameters
                    .iter()
                    .map(|parameter| Symbol::intern(&parameter.name.name))
                    .collect();
                scope.push(LocalScope::new(&parameter_names, &block.body.temporaries));
                self.resolve_local_initializers(&block.body.temporaries, scope, chain);
                for statement in &block.body.statements {
                    self.resolve_statement(statement, scope, chain);
                }
                scope.pop();
            }
            ExpressionKind::DynamicArray { elements, .. } => {
                for element in elements {
                    self.resolve_expression(element, scope, chain);
                }
            }
        }
    }

    fn resolve_message_send(
        &mut self,
        message: &ast::MessageSend,
        scope: &mut ScopeStack,
        chain: &[EnclosingClass],
    ) {
        for argument in &message.arguments {
            self.resolve_expression(argument, scope, chain);
        }
    }

    /// A bare `ExpressionKind::Identifier` standing alone (not the receiver of an
    /// enclosing `Send`, since that case is handled in `resolve_send`
    /// below): try locals first, then the §5.7 depth search treating the
    /// name itself as a zero-argument implicit send. `self`/`super` alone (no
    /// message) need no binding entry -- the interpreter special-cases
    /// them directly against the current `Frame`.
    ///
    /// A name that no local and no lexically enclosing declaration declares
    /// is §5.7's self send, `LexicalSend { depth: 0 }`, whatever the name:
    /// a predefined class such as `String` is answered by `Object`'s
    /// accessor (§3.2) through the receiver's inheritance chain, so a class
    /// that inherits a member of that name reaches its own (§2.3.1), and a
    /// name nothing answers raises `doesNotUnderstand:` at run time.
    fn resolve_identifier(
        &mut self,
        id: &ast::Identifier,
        scope: &mut ScopeStack,
        chain: &[EnclosingClass],
    ) {
        if id.name == "self" || id.name == "super" {
            return;
        }
        let name = Symbol::intern(&id.name);
        if let Some(binding) = scope.resolve(name) {
            self.bindings.insert(id.span, binding);
            return;
        }
        match self.frame_variable(name) {
            Some(Ok(index)) => {
                self.bindings.insert(id.span, Binding::FrameVariable(index));
                return;
            }
            Some(Err(message)) => {
                self.errors.push(ResolveError {
                    span: id.span,
                    message,
                });
                return;
            }
            None => {}
        }
        let depth = sends::find_member_depth(chain, name).unwrap_or(0);
        self.bindings
            .insert(id.span, Binding::LexicalSend { depth });
    }

    /// A chain of messages is resolved link by link, in the order a
    /// recursion into each receiver would take -- the links from the
    /// outermost in, down to the first whose receiver is resolved with it
    /// or is no send, then the arguments from the innermost link out --
    /// since it nests as deep as the source is long.
    fn resolve_send(&mut self, send: &ast::Send, scope: &mut ScopeStack, chain: &[EnclosingClass]) {
        let mut explicit_receivers = Vec::new();
        let mut link = send;
        loop {
            if self.resolve_send_to_a_named_receiver(link, scope, chain) {
                break;
            }
            // Ordinary explicit-receiver send: resolve the receiver
            // sub-expression on its own merits; the send itself needs no
            // binding (dispatch.rs's lookupPublic runs on the receiver's
            // actual runtime class). In shipped source, a send to `vmMirror` is
            // marked for the recognizers that inline a mirror send.
            if self.kernel && is_the_mirror_slot(&link.receiver, scope, chain) {
                self.bindings.insert(link.span, Binding::MirrorSend);
            }
            explicit_receivers.push(link);
            match &link.receiver.kind {
                ExpressionKind::Send(receiver) => link = receiver,
                _ => {
                    self.resolve_expression(&link.receiver, scope, chain);
                    break;
                }
            }
        }
        for link in explicit_receivers.iter().rev() {
            self.resolve_message_send(&link.message, scope, chain);
        }
    }

    /// A send to `super`, `self`, the implicit receiver or `outer N`, its
    /// arguments included, and whether `send` was one: its receiver is
    /// part of the binding, not an expression of its own.
    fn resolve_send_to_a_named_receiver(
        &mut self,
        send: &ast::Send,
        scope: &mut ScopeStack,
        chain: &[EnclosingClass],
    ) -> bool {
        if sends::is_explicit_super(&send.receiver) {
            self.bindings.insert(send.span, Binding::SuperSend);
            self.resolve_message_send(&send.message, scope, chain);
            return true;
        }
        if sends::is_explicit_self(&send.receiver) {
            self.bindings
                .insert(send.span, Binding::LexicalSend { depth: 0 });
            self.resolve_message_send(&send.message, scope, chain);
            return true;
        }
        if sends::is_synthesized_implicit_receiver(&send.receiver) {
            // The name is looked up, never interned: every local's and
            // frame variable's name is, so one that is not names none of
            // them, and a send such as `show: x` leaves the symbol table as
            // it found it.
            if let Some(target) = local_writes::target(&send.message)
                && let Some(name) = Symbol::lookup(&target.name)
                && self.resolve_local_setter(name, target.span, scope)
            {
                self.local_writes.insert(send.span);
                self.resolve_message_send(&send.message, scope, chain);
                return true;
            }
            let selector_name = member_name_of_message(&send.message);
            let depth = sends::depth_search(chain, selector_name);
            self.bindings
                .insert(send.span, Binding::LexicalSend { depth });
            self.resolve_message_send(&send.message, scope, chain);
            return true;
        }
        if let Some(class_name) = sends::bare_outer_class_name(send) {
            let name = Symbol::intern(class_name);
            match sends::depth_of_named_outer(chain, name) {
                Some(depth) => {
                    self.bindings
                        .insert(send.span, Binding::EnclosingObject { depth });
                }
                None => self.errors.push(ResolveError {
                    span: send.span,
                    message: format!(
                        "`outer {class_name}` does not name a lexically enclosing class"
                    ),
                }),
            }
            return true;
        }
        if let Some(class_name) = sends::outer_class_name(&send.receiver) {
            let name = Symbol::intern(class_name);
            match sends::depth_of_named_outer(chain, name) {
                Some(depth) => {
                    self.bindings
                        .insert(send.span, Binding::LexicalSend { depth });
                }
                None => self.errors.push(ResolveError {
                    span: send.span,
                    message: format!(
                        "`outer {class_name}` does not name a lexically enclosing class"
                    ),
                }),
            }
            self.resolve_message_send(&send.message, scope, chain);
            return true;
        }
        false
    }

    /// The `id` in `id:: e` (`ExpressionKind::Assign { target, .. }`) resolves
    /// exactly like an implicit-receiver keyword send to `id:` -- see
    /// `docs/design/dispatch.md`, "Setter sends", and `newspeak-spec.pdf`
    /// §5.4.3, which makes `id:: e` the send of `id:`. Only a local that
    /// declares a setter wins first -- a parameter or an immutable local
    /// declares no `id:`, so it is passed by, as the canonical compiler
    /// does. Otherwise it is a `LexicalSend` at the depth of the innermost
    /// declaration of the setter `id:` itself (§5.7) -- a mutable slot `id`,
    /// or a method `id:`.
    fn resolve_setter_target(
        &mut self,
        target: &ast::Identifier,
        scope: &mut ScopeStack,
        chain: &[EnclosingClass],
    ) {
        let name = Symbol::intern(&target.name);
        if self.resolve_local_setter(name, target.span, scope) {
            return;
        }
        let setter = Symbol::intern(&format!("{}:", target.name));
        let depth = sends::depth_search(chain, setter);
        self.bindings
            .insert(target.span, Binding::LexicalSend { depth });
    }

    /// Whether the setter `name:` an implicit-receiver send names is a
    /// local's -- `id:: e`'s and `id: e`'s alike (`local_writes`) -- its
    /// binding then recorded at `span`, the target's: the innermost local
    /// that declares a setter, or in an evaluated expression the stopped
    /// frame's variable, whose refusal is recorded as the error it is.
    /// `false` hands the search on to the enclosing classes.
    fn resolve_local_setter(&mut self, name: Symbol, span: Span, scope: &ScopeStack) -> bool {
        if let Some(binding) = scope.resolve_setter(name) {
            self.bindings.insert(span, binding);
            return true;
        }
        match self.frame_variable_target(name) {
            Some(Ok(index)) => {
                self.bindings.insert(span, Binding::FrameVariable(index));
                true
            }
            Some(Err(message)) => {
                self.errors.push(ResolveError { span, message });
                true
            }
            None => false,
        }
    }

    /// Resolves a superclass clause's `receiver` (e.g. `Object` in
    /// `Object new`) -- see `docs/design/dispatch.md`, "Binding variants".
    /// `prefix` is handled the same way an explicit
    /// self/super/outer receiver would be in an ordinary send; a bare
    /// receiver is looked up as a member name (a nested class is referenced
    /// through its auto-generated accessor, so it is already present in
    /// `own_member_names`) against `enclosing_chain`, and a name no
    /// enclosing declaration declares -- `Object` in `Object new` among
    /// them -- is a self send to the enclosing object, answered at run time
    /// by its inheritance chain, which for a predefined class ends at
    /// `Object`'s accessor (§3.2). Only a nested class's clauses come here:
    /// a module root's are decided by the root rule and bind nothing.
    fn resolve_superclass_clause(
        &mut self,
        clause: &ast::SuperclassClause,
        enclosing_chain: &[EnclosingClass],
    ) {
        // NewspeakNext's parenthesized receiver is an expression of an
        // instance method of the enclosing class without parameters
        // (§6.1): a scope of no locals over the enclosing chain, so that
        // the declaration's factory parameters are not visible in it
        // (§6.3) -- a name there is the enclosing class's -- and `outer`
        // names a class around the declaration, never the declaration
        // itself. The name after the parentheses is sent to its value and
        // binds nothing.
        if let ast::SuperclassReceiver::Parenthesized { expression, .. } = &clause.receiver {
            let mut scope = ScopeStack::new();
            scope.push(LocalScope::new(&[], &[]));
            self.resolve_expression(expression, &mut scope, enclosing_chain);
            return;
        }
        let receiver_span = clause.name().span;
        match clause.prefix() {
            Some(ast::SuperclassPrefix::SelfPrefix) => {
                self.bindings
                    .insert(receiver_span, Binding::LexicalSend { depth: 0 });
            }
            Some(ast::SuperclassPrefix::SuperPrefix) => {
                self.bindings.insert(receiver_span, Binding::SuperSend);
            }
            Some(ast::SuperclassPrefix::Outer(outer_id)) => {
                let name = Symbol::intern(&outer_id.name);
                match sends::depth_of_named_outer(enclosing_chain, name) {
                    Some(depth) => {
                        self.bindings
                            .insert(receiver_span, Binding::LexicalSend { depth });
                    }
                    None => self.errors.push(ResolveError {
                        span: clause.span,
                        message: format!(
                            "`outer {}` does not name a lexically enclosing class",
                            outer_id.name
                        ),
                    }),
                }
            }
            None => {
                debug_assert!(
                    !enclosing_chain.is_empty(),
                    "internal: a module root's clauses are the root rule's, never resolved"
                );
                // §6.1 evaluates the clause "as if it occurred inside an
                // instance method of E", the enclosing class, where a name
                // no enclosing declaration declares is an implicit receiver
                // send "equivalent to a self send" (§5.7) -- a nested class
                // the enclosing class only inherits, and a predefined class
                // through `Object`'s accessor, are found that way, at run
                // time.
                let name = Symbol::intern(&clause.name().name);
                let depth = sends::find_member_depth(enclosing_chain, name).unwrap_or(0);
                self.bindings
                    .insert(receiver_span, Binding::LexicalSend { depth });
            }
        }
    }
}

/// The bare identifier `vmMirror`, not a local, naming a member of the
/// module's root class -- the outermost entry of `chain`. That it is an
/// immutable slot holding the mirror is checked when each shipped module's
/// instance is recorded (`interpreter::kernel`'s `wire_kernel_in`,
/// `interpreter::core_library`'s `factory_holds_the_mirror`), since
/// the resolver cannot know what a slot holds.
fn is_the_mirror_slot(receiver: &Expression, scope: &ScopeStack, chain: &[EnclosingClass]) -> bool {
    let ExpressionKind::Identifier(identifier) = &receiver.kind else {
        return false;
    };
    if identifier.name != "vmMirror" {
        return false;
    }
    let name = Symbol::intern(&identifier.name);
    scope.resolve(name).is_none()
        && sends::find_member_depth(chain, name)
            .is_some_and(|depth| usize::from(depth) + 1 == chain.len())
}

/// A frame variable's position as `Binding::FrameVariable` holds it;
/// `resolve_evaluation` refuses a table whose positions do not all fit.
fn frame_variable_index(position: usize) -> u16 {
    u16::try_from(position)
        .expect("internal: a frame variable past the table resolve_evaluation admits")
}

fn pattern_parameters(pattern: &ast::MessagePattern) -> Vec<&ast::Identifier> {
    match pattern {
        ast::MessagePattern::Unary { .. } => vec![],
        ast::MessagePattern::Binary { parameter, .. } => vec![&parameter.name],
        ast::MessagePattern::Keyword { parts, .. } => {
            parts.iter().map(|part| &part.parameter.name).collect()
        }
    }
}

/// A pattern's full selector, `at:put:` for a keyword pattern.
fn selector_of_pattern(pattern: &ast::MessagePattern) -> String {
    match pattern {
        ast::MessagePattern::Unary { selector, .. }
        | ast::MessagePattern::Binary { selector, .. } => selector.name.clone(),
        ast::MessagePattern::Keyword { parts, .. } => parts
            .iter()
            .map(|part| format!("{}:", part.keyword.name))
            .collect(),
    }
}

/// A pattern's parameter names, in the order `LocalScope::new` indexes
/// them.
pub(crate) fn pattern_parameter_names(pattern: &ast::MessagePattern) -> Vec<Symbol> {
    match pattern {
        ast::MessagePattern::Unary { .. } => vec![],
        ast::MessagePattern::Binary { parameter, .. } => vec![Symbol::intern(&parameter.name.name)],
        ast::MessagePattern::Keyword { parts, .. } => parts
            .iter()
            .map(|part| Symbol::intern(&part.parameter.name.name))
            .collect(),
    }
}

/// The member an implicit-receiver send names: `newspeak-spec.pdf` §5.7's
/// "Let s be the selector of the message", the whole selector -- `at:put:`
/// for a keyword send, never its first keyword.
fn member_name_of_message(message: &ast::MessageSend) -> Symbol {
    match &message.selector {
        ast::Selector::Unary(name) | ast::Selector::Binary(name) | ast::Selector::Keyword(name) => {
            Symbol::intern(name)
        }
    }
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::cast_possible_truncation,
        reason = "a test's values are small literals and lengths it built"
    )]

    use crate::types::Binding;

    #[test]
    fn the_editor_entry_answers_bindings_and_errors_together() {
        let source = indoc::indoc! {"
            class Module = Object new (
            ) (
              public broken = ( ^outer Missing foo )
              public echo: argument = ( ^argument )
            ) : ()
        "};
        let module = ns_syntax::parse(source).expect("the fixture parses");
        let resolution = crate::resolve_for_editor(module);
        assert_eq!(resolution.errors.len(), 1, "one `outer Missing`");
        assert!(
            resolution.errors[0].message.contains("outer Missing"),
            "{}",
            resolution.errors[0].message
        );
        let start = source.rfind("argument )").expect("the use of `argument`") as u32;
        let use_of_argument = ns_syntax::Span::new(start, start + "argument".len() as u32);
        assert_eq!(
            resolution.bindings.get(&use_of_argument),
            Some(&Binding::Local(0)),
            "the error in `broken` must not cost `echo:` its bindings"
        );
    }

    // spec: vm.mirror.binding-only-in-shipped-resolution
    #[test]
    fn the_editor_entry_resolves_the_kernel_without_the_mirror_mark() {
        let source = include_str!("../../core-library/Kernel.ns");
        let module = ns_syntax::parse(source).expect("Kernel.ns parses");
        let resolution = crate::resolve_for_editor(module);
        assert!(
            resolution.errors.is_empty(),
            "Kernel.ns resolves through the user path too"
        );
        assert!(
            !resolution
                .bindings
                .values()
                .any(|binding| *binding == Binding::MirrorSend),
            "only resolve_kernel may record MirrorSend"
        );
    }
}
