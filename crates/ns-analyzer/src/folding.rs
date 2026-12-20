//! The fold ranges of one document: what an editor can collapse. They come
//! from the AST, so they name what they fold -- a class, its instance
//! side, its class side, a method body, a closure, a slot section -- and
//! from the comments beside it. See `docs/design/editor-support.md`, "Folding".

use lsp_types::{FoldingRange, FoldingRangeKind};
use ns_syntax::ast::{self, Delimiters};
use ns_syntax::{Comment, CommentKind, Span};

use crate::documents::LineIndex;

/// One fold, in byte offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fold {
    pub span: Span,
    pub collapsed_text: String,
    pub comment: bool,
}

/// The longest first line a collapsed comment shows.
const COMMENT_PREVIEW_CHARACTERS: usize = 60;

/// Every fold of `module` and `comments` that spans more than one line,
/// ordered by start, an enclosing fold before those inside it.
pub fn folds(module: &ast::Module, comments: &[Comment], text: &str) -> Vec<Fold> {
    let mut collector = Collector {
        text,
        brackets: module.dialect.brackets(),
        folds: Vec::new(),
    };
    collector.class(&module.root_class);
    for comment in comments {
        collector.push(comment.span, comment_preview(*comment, text), true);
    }
    collector
        .folds
        .sort_by_key(|fold| (fold.span.start, std::cmp::Reverse(fold.span.end)));
    collector.folds
}

/// The LSP form of `folds`, positions in UTF-16 units. A code fold carries
/// no kind: LSP's `region` names `#region` markers, which Newspeak has not.
pub fn encode(folds: &[Fold], text: &str, line_index: &LineIndex) -> Vec<FoldingRange> {
    folds
        .iter()
        .map(|fold| {
            let start = line_index.position(text, fold.span.start);
            let end = line_index.position(text, fold.span.end);
            FoldingRange {
                start_line: start.line,
                start_character: Some(start.character),
                end_line: end.line,
                end_character: Some(end.character),
                kind: fold.comment.then_some(FoldingRangeKind::Comment),
                collapsed_text: Some(fold.collapsed_text.clone()),
            }
        })
        .collect()
}

/// The comment's marker and its text's first non-blank line, cut to
/// `COMMENT_PREVIEW_CHARACTERS`, then ` ...`: `(* first ...*)` or
/// `/// first ...`. Every placeholder writes three ASCII dots rather than
/// `…`, which the editor would draw in a fallback font beside its own.
fn comment_preview(comment: Comment, text: &str) -> String {
    let content = comment.text(text);
    let first = content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| {
            line.chars()
                .take(COMMENT_PREVIEW_CHARACTERS)
                .collect::<String>()
        });
    match (comment.kind, first) {
        (CommentKind::Block, Some(line)) => format!("(* {line} ...*)"),
        (CommentKind::Block, None) => "(*...*)".to_string(),
        (CommentKind::Line, Some(line)) => format!("/// {line} ..."),
        (CommentKind::Line, None) => "///...".to_string(),
    }
}

struct Collector<'a> {
    text: &'a str,
    /// The module's dialect's brackets, which the placeholders write.
    brackets: ast::Brackets,
    folds: Vec<Fold>,
}

impl Collector<'_> {
    /// A body's placeholder, `(...)`, `{...}` in NewspeakNext.
    fn body_placeholder(&self) -> String {
        let body = self.brackets.body;
        format!("{}...{}", body.open_text, body.close_text)
    }

    fn push(&mut self, span: Span, collapsed_text: String, comment: bool) {
        let folded = self
            .text
            .get(span.start as usize..span.end as usize)
            .is_some_and(|folded| folded.contains(['\n', '\r']));
        if folded {
            self.folds.push(Fold {
                span,
                collapsed_text,
                comment,
            });
        }
    }

    /// From the opening token to the closing one, or, when recovery found
    /// none, to where the node ends.
    fn bracketed(&mut self, delimiters: Option<Delimiters>, node_end: u32, collapsed_text: &str) {
        if let Some(delimiters) = delimiters {
            let end = delimiters.close.map_or(node_end, |close| close.end);
            let span = Span::new(delimiters.open.start, end.max(delimiters.open.end));
            self.push(span, collapsed_text.to_string(), false);
        }
    }

    fn class(&mut self, class: &ast::ClassDeclaration) {
        self.sides(
            &class.instance_side,
            class.class_side.as_ref(),
            class.span.end,
        );
        self.clauses(class.superclass.as_ref(), &class.mixin_applications);
    }

    /// A class's or an object literal's sides: the whole, from the
    /// header's `(` to its last `)`, the instance side's members, the
    /// class side, the slot section, and the code inside them. `node_end`
    /// is where the class or the literal ends.
    fn sides(
        &mut self,
        instance: &ast::ClassBody,
        class_side_body: Option<&ast::ClassBody>,
        node_end: u32,
    ) {
        let class_side = class_side_body.and_then(|class_side| class_side.delimiters);
        let whole = instance.delimiters.map(|delimiters| Delimiters {
            open: delimiters.open,
            close: class_side.map_or(delimiters.close, |class_side| class_side.close),
        });
        self.bracketed(whole, node_end, &self.body_placeholder());
        let class_side_folds = class_side.filter(|class_side| {
            let end = class_side.close.map_or(node_end, |close| close.end);
            !self.on_one_line(class_side.open.start, end)
        });
        self.members(instance, class_side_folds);
        self.slot_section(instance.slot_delimiters, &instance.header_slots);
        for slot in instance.slots() {
            self.slot(slot);
        }
        for statement in &instance.initializer_expressions {
            self.statement(statement);
        }
        for method in instance.methods() {
            self.method(method);
        }
        for nested in instance.nested_classes() {
            self.class(nested);
        }
        if let Some(class_side) = class_side_body {
            self.bracketed(
                class_side.delimiters,
                class_side.span.end,
                &self.body_placeholder(),
            );
            for method in class_side.methods() {
                self.method(method);
            }
        }
    }

    /// The code in a class's or an object literal's clauses.
    fn clauses(
        &mut self,
        superclass: Option<&ast::SuperclassClause>,
        mixin_applications: &[ast::SuperclassClause],
    ) {
        for clause in superclass.into_iter().chain(mixin_applications) {
            // NewspeakNext's parenthesized receiver is code, a closure in
            // it as foldable as one anywhere else.
            if let ast::SuperclassReceiver::Parenthesized { expression, .. } = &clause.receiver {
                self.expression(expression);
            }
            for message in &clause.messages {
                message
                    .arguments
                    .iter()
                    .for_each(|argument| self.expression(argument));
            }
        }
    }

    /// The instance side's members, `(` to `)`. An editor shows one fold
    /// marker a line, the smaller fold's, so the members have no fold after
    /// a header of one line, whose line is the whole class's; and before a
    /// class side that folds and opens on the `)`'s line they end with the
    /// line before, whose line is the class side's.
    fn members(&mut self, instance: &ast::ClassBody, class_side: Option<Delimiters>) {
        let Some(members) = instance.members_delimiters else {
            return;
        };
        let header_open = instance
            .delimiters
            .map_or(members.open, |header| header.open);
        if self.on_one_line(header_open.start, members.open.start) {
            return;
        }
        let closer_shares_its_line = members.close.zip(class_side).and_then(|(close, side)| {
            let line_start = self.text[..close.start as usize].rfind('\n')? + 1;
            let alone = self.text[line_start..close.start as usize]
                .trim()
                .is_empty();
            (alone && self.on_one_line(close.end, side.open.start)).then_some(line_start)
        });
        match closer_shares_its_line {
            Some(line_start) => {
                let end = u32::try_from(self.text[..line_start].trim_end().len()).expect(
                    "internal: folding runs over a parsed module, whose source is at most u32::MAX bytes (source_too_long)",
                );
                let span = Span::new(members.open.start, end.max(members.open.end));
                self.push(span, format!("{}...", self.brackets.body.open_text), false);
            }
            None => self.bracketed(Some(members), instance.span.end, &self.body_placeholder()),
        }
    }

    fn on_one_line(&self, start: u32, end: u32) -> bool {
        self.text
            .get(start as usize..end as usize)
            .is_some_and(|between| !between.contains('\n'))
    }

    fn slot_section(&mut self, delimiters: Option<Delimiters>, slots: &[ast::SlotDeclaration]) {
        let end = delimiters.map_or(0, |delimiters| {
            slots
                .last()
                .map_or(delimiters.open.end, |slot| slot.span.end)
        });
        self.bracketed(delimiters, end, "|...|");
    }

    fn slot(&mut self, slot: &ast::SlotDeclaration) {
        if let Some(initializer) = &slot.initializer {
            self.expression(initializer);
        }
    }

    /// A method's body folds from the spaces before its `(` (`{` in
    /// NewspeakNext), when the `(` follows its header on its line, and
    /// collapses to ` (...)` (` {...}`). An editor
    /// that shows a one-line method on its header's line as Java's
    /// one-liners do (the JetBrains plugin's) hides those spaces with the
    /// `(`, and refuses a fold that partly overlaps another: starting here,
    /// the body's fold contains that one instead.
    fn method(&mut self, method: &ast::MethodDeclaration) {
        let Some(delimiters) = method.body_delimiters else {
            return self.body(&method.body);
        };
        let open = delimiters.open.start as usize;
        let before = &self.text[..open];
        let spaces = before.len() - before.trim_end_matches([' ', '\t']).len();
        let follows_its_header = spaces > 0
            && !before[..open - spaces].is_empty()
            && !before[..open - spaces].ends_with(['\n', '\r']);
        if follows_its_header {
            let end = delimiters.close.map_or(method.span.end, |close| close.end);
            let start = u32::try_from(open - spaces).expect(
                "internal: folding runs over a parsed module, whose source is at most u32::MAX bytes (source_too_long)",
            );
            self.push(
                Span::new(start, end.max(delimiters.open.end)),
                format!(" {}", self.body_placeholder()),
                false,
            );
        } else {
            self.bracketed(Some(delimiters), method.span.end, &self.body_placeholder());
        }
        self.body(&method.body);
    }

    fn body(&mut self, body: &ast::CodeBody) {
        self.slot_section(body.temporaries_delimiters, &body.temporaries);
        for temporary in &body.temporaries {
            self.slot(temporary);
        }
        for statement in &body.statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &ast::Statement) {
        match &statement.kind {
            ast::StatementKind::Expression(expression) | ast::StatementKind::Return(expression) => {
                self.expression(expression);
            }
        }
    }

    fn expression(&mut self, expression: &ast::Expression) {
        match &expression.kind {
            ast::ExpressionKind::Identifier(_) | ast::ExpressionKind::Literal(_) => {}
            // Folding is syntactic: an object literal's class body folds as
            // a class's does, though the resolver leaves the construct a
            // gap (`r[syntax.gap.object-literal]`).
            ast::ExpressionKind::ObjectLiteral(literal) => {
                self.sides(&literal.body, literal.class_side.as_ref(), literal.span.end);
                self.clauses(literal.superclass.as_ref(), &literal.mixin_applications);
            }
            ast::ExpressionKind::Interpolation(interpolation) => {
                interpolation
                    .expressions()
                    .for_each(|inner| self.expression(inner));
            }
            // A chain of messages is walked link by link: it nests as deep
            // as the source is long.
            ast::ExpressionKind::Send(send) => {
                let (links, receiver) = send.receiver_chain();
                self.expression(receiver);
                for link in links.iter().rev() {
                    link.message
                        .arguments
                        .iter()
                        .for_each(|argument| self.expression(argument));
                }
            }
            ast::ExpressionKind::Cascade(cascade) => {
                self.expression(&cascade.receiver);
                for message in std::iter::once(&cascade.first).chain(&cascade.rest) {
                    message
                        .arguments
                        .iter()
                        .for_each(|argument| self.expression(argument));
                }
            }
            ast::ExpressionKind::Assign { value, .. } => self.expression(value),
            ast::ExpressionKind::Block(block) => {
                let brackets = self.brackets.block;
                let collapsed = if block.parameters.is_empty() {
                    format!("{}...{}", brackets.open_text, brackets.close_text)
                } else {
                    let parameters: Vec<String> = block
                        .parameters
                        .iter()
                        .map(|parameter| format!(":{}", parameter.name.name))
                        .collect();
                    format!(
                        "{}{} | ...{}",
                        brackets.open_text,
                        parameters.join(" "),
                        brackets.close_text
                    )
                };
                self.bracketed(block.delimiters, block.span.end, &collapsed);
                self.body(&block.body);
            }
            ast::ExpressionKind::DynamicArray { elements, .. } => {
                elements.iter().for_each(|element| self.expression(element));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::cast_possible_truncation,
        reason = "a test's values are small literals and lengths it built"
    )]

    use super::*;
    use indoc::indoc;

    /// Each fold as its first and last line, its collapsed text and whether
    /// it is a comment.
    fn lines_of(text: &str) -> Vec<(usize, usize, String, bool)> {
        let parsed = ns_syntax::parse_for_editor(text);
        folds(&parsed.module, &parsed.comments, text)
            .into_iter()
            .map(|fold| {
                let line_of = |offset: u32| text[..offset as usize].matches('\n').count();
                (
                    line_of(fold.span.start),
                    line_of(fold.span.end),
                    fold.collapsed_text,
                    fold.comment,
                )
            })
            .collect()
    }

    fn fold(first: usize, last: usize, collapsed: &str) -> (usize, usize, String, bool) {
        (first, last, collapsed.to_string(), false)
    }

    /// The members end on the line before `) : (`, so that line is the
    /// class side's alone: an editor shows one fold marker a line.
    #[test]
    fn a_class_its_instance_side_and_its_class_side_fold() {
        let text = indoc! {"
            class Module = (
                | first |
            ) (
                run = ( ^first )
            ) : (
                make = ( ^self new )
            )
        "};
        assert_eq!(
            lines_of(text),
            [fold(0, 6, "(...)"), fold(2, 3, "(..."), fold(4, 6, "(...)")]
        );
    }

    #[test]
    fn the_members_after_a_header_of_several_lines_fold_to_their_closer() {
        let text = indoc! {"
            class Module = (
                | first |
            ) (
                run = ( ^first )
            )
        "};
        assert_eq!(lines_of(text), [fold(0, 4, "(...)"), fold(2, 4, "(...)")]);
    }

    /// A header of one line leaves its line to the whole class, which
    /// takes the editor's one marker there.
    #[test]
    fn the_members_after_a_header_of_one_line_do_not_fold() {
        let without = indoc! {"
            class Module = () (
                run = ( ^1 )
            )
        "};
        assert_eq!(lines_of(without), [fold(0, 2, "(...)")]);
        let one_line = indoc! {"
            class Module = () (
                run = ( ^1 )
            ) : ( make = ( ^self new ) )
        "};
        assert_eq!(lines_of(one_line), [fold(0, 2, "(...)")]);
        let with = indoc! {"
            class Module = () (
                run = ( ^1 )
            ) : (
                make = ( ^self new )
            )
        "};
        assert_eq!(lines_of(with), [fold(0, 4, "(...)"), fold(2, 4, "(...)")]);
    }

    /// A member that ends on the `)`'s line would be cut by a fold that
    /// stops on the line before.
    #[test]
    fn members_closed_after_a_member_on_its_line_fold_to_their_closer() {
        let text = indoc! {"
            class Module = (
                | first |
            ) (
                run = ( ^1 ) ) : (
                make = ( ^self new )
            )
        "};
        assert_eq!(
            lines_of(text),
            [
                fold(0, 5, "(...)"),
                fold(2, 3, "(...)"),
                fold(3, 5, "(...)")
            ]
        );
    }

    #[test]
    fn a_method_its_temporaries_and_a_closure_fold() {
        let text = indoc! {"
            class Module = () (
                run = (
                    | first
                      second |
                    ^[:each |
                        each]
                )
            )
        "};
        assert_eq!(
            lines_of(text),
            [
                fold(0, 7, "(...)"),
                fold(1, 6, " (...)"),
                fold(2, 3, "|...|"),
                fold(4, 5, "[:each | ...]"),
            ]
        );
    }

    #[test]
    fn a_newspeaknext_module_folds_to_its_own_brackets() {
        let text = indoc! {"
            NewspeakNext
            class Module {} {
                method run {
                    return {:each |
                        each}
                }
            }
        "};
        assert_eq!(
            lines_of(text),
            [
                fold(1, 6, "{...}"),
                fold(2, 5, " {...}"),
                fold(3, 4, "{:each | ...}"),
            ]
        );
    }

    /// Every construct NewspeakNext writes in braces folds between them --
    /// the whole class, its instance side's members, its class side, a
    /// method's body, the header's slot section, a closure, a closure in a
    /// clause's parenthesized receiver -- and collapses to its own brackets.
    // spec: syntax.next.class-body
    // spec: syntax.next.method
    // spec: syntax.next.block
    // spec: syntax.next.inheritance-clause.parenthesized
    #[test]
    fn folding_ranges_follow_braces() {
        let text = indoc! {"
            NewspeakNext
            class Module {
              |
                first.
              |
            } {
              class Inner extends ({:unused |
                  Object} value: nil) Object {} {}
              method run {
                |
                  local
                |
                return local
              }
            } : {
              method make {
                return self new
              }
            }
        "};
        assert_eq!(
            lines_of(text),
            [
                fold(1, 18, "{...}"),
                fold(2, 4, "|...|"),
                fold(5, 13, "{..."),
                fold(6, 7, "{:unused | ...}"),
                fold(8, 13, " {...}"),
                fold(9, 11, "|...|"),
                fold(14, 18, "{...}"),
                fold(15, 17, " {...}"),
            ]
        );
    }

    /// An object literal's class body folds as a class's does: the
    /// whole, its members, its class side and its methods' bodies.
    // spec: syntax.next.object-literal
    // spec: syntax.gap.object-literal
    #[test]
    fn an_object_literals_body_folds_as_a_classs() {
        let text = indoc! {"
            NewspeakNext
            class Module {} {
              method make {
                return object extends Object {
                  |
                    first.
                  |
                } {
                  method run {
                    return first
                  }
                } : {
                  method build {
                    return self new
                  }
                }
              }
            }
        "};
        assert_eq!(
            lines_of(text),
            [
                fold(1, 17, "{...}"),
                fold(2, 16, " {...}"),
                fold(3, 15, "{...}"),
                fold(4, 6, "|...|"),
                fold(7, 10, "{..."),
                fold(8, 10, " {...}"),
                fold(11, 15, "{...}"),
                fold(12, 14, " {...}"),
            ]
        );
    }

    #[test]
    fn a_closure_without_parameters_collapses_to_brackets() {
        let text = indoc! {"
            class Module = () (
                run = ( ^[
                    1 ] )
            )
        "};
        assert_eq!(
            lines_of(text),
            [
                fold(0, 3, "(...)"),
                fold(1, 2, " (...)"),
                fold(1, 2, "[...]")
            ]
        );
    }

    #[test]
    fn a_class_header_slot_section_folds() {
        let text = indoc! {"
            class Module = (
                | first
                  second |
            ) () : ()
        "};
        assert_eq!(lines_of(text), [fold(0, 3, "(...)"), fold(1, 2, "|...|")]);
    }

    /// Without its closer a slot section folds to its last slot and a
    /// closure to its last token, never to the method's `)` after them.
    #[test]
    fn an_unclosed_slot_section_and_closure_fold_to_their_last_token() {
        let slots = indoc! {"
            class Module = () (
                run = (
                    | first
                      second
                )
            )
        "};
        assert_eq!(
            lines_of(slots),
            [
                fold(0, 5, "(...)"),
                fold(1, 4, " (...)"),
                fold(2, 3, "|...|")
            ]
        );
        let closure = indoc! {"
            class Module = () (
                run = (
                    ^[:each |
                        each
                )
            )
        "};
        assert_eq!(
            lines_of(closure),
            [
                fold(0, 5, "(...)"),
                fold(1, 4, " (...)"),
                fold(2, 3, "[:each | ...]")
            ]
        );
    }

    #[test]
    fn a_comment_is_encoded_with_the_comment_kind() {
        let text = indoc! {"
            (* A module
               with a header. *)
            class Module = () ()
        "};
        let parsed = ns_syntax::parse_for_editor(text);
        let line_index = crate::documents::LineIndex::new(text);
        let ranges = encode(
            &folds(&parsed.module, &parsed.comments, text),
            text,
            &line_index,
        );
        assert_eq!(ranges.len(), 1);
        assert_eq!(ranges[0].kind, Some(FoldingRangeKind::Comment));
    }

    #[test]
    fn a_comment_folds_to_its_first_line() {
        let text = indoc! {"
            (* A module
               with a header. *)
            class Module = () (
                (* one line *)
                run = ( ^1 )
            )
        "};
        assert_eq!(
            lines_of(text),
            [
                (0, 1, "(* A module ...*)".to_string(), true),
                fold(2, 5, "(...)"),
            ]
        );
    }

    #[test]
    fn a_line_comment_block_folds_as_one_comment() {
        let text = indoc! {"
            /// A module
            /// with a header.
            class Module = () (
                /// one line
                run = ( ^1 )
            )
        "};
        assert_eq!(
            lines_of(text),
            [
                (0, 1, "/// A module ...".to_string(), true),
                fold(2, 5, "(...)"),
            ]
        );
    }

    #[test]
    fn an_unterminated_comment_folds_to_the_end() {
        let text = "class Module = () ()\n(* open\nstill open";
        let folds = lines_of(text);
        assert_eq!(folds, [(1, 2, "(* open ...*)".to_string(), true)]);
    }

    #[test]
    fn single_line_constructs_do_not_fold() {
        assert!(lines_of("class Module = () ( run = ( ^[:x | x] ) ) : ()").is_empty());
        assert!(lines_of("").is_empty());
        assert!(lines_of("  \n  ").is_empty());
    }

    #[test]
    fn the_folds_after_a_half_typed_method_survive() {
        let text = indoc! {"
            class Module = () (
                broken = (
                    ^1
                second = (
                    ^2
                )
            ) : (
                make = (
                    ^self new
                )
            )
        "};
        assert_eq!(
            lines_of(text),
            [
                fold(0, 10, "(...)"),
                fold(1, 2, " (...)"),
                fold(3, 5, " (...)"),
                fold(6, 10, "(...)"),
                fold(7, 9, " (...)"),
            ]
        );
    }

    /// Positions are UTF-16 units on lines split at `\r\n` as at `\n`.
    #[test]
    fn a_fold_is_encoded_in_utf16_on_crlf_lines() {
        let text =
            "class Module = () (\r\n    (* Grüße 😀 *) run = (\r\n        ^1\r\n    )\r\n)\r\n";
        let parsed = ns_syntax::parse_for_editor(text);
        let line_index = crate::documents::LineIndex::new(text);
        let ranges = encode(
            &folds(&parsed.module, &parsed.comments, text),
            text,
            &line_index,
        );
        let method = &ranges[1];
        let open = text.find("= (\r\n        ^1").expect("the body") + 1;
        let line_start = text.find("    (* Grüße").expect("line 1");
        let character = text[line_start..open].encode_utf16().count() as u32;
        assert_eq!(
            (method.start_line, method.start_character),
            (1, Some(character))
        );
        assert_eq!((method.end_line, method.end_character), (3, Some(5)));
        assert_eq!(method.kind, None);
        assert_eq!(method.collapsed_text.as_deref(), Some(" (...)"));
    }

    /// A method's fold starts at the spaces before its `(` when the `(`
    /// follows its header on its line, and at the `(` otherwise.
    #[test]
    fn a_method_folds_from_the_spaces_before_its_body() {
        let text = indoc! {"
            class Module = () (
                run =  (
                    ^1
                )
                tight =(
                    ^2
                )
                apart =
                    (
                    ^3
                )
            )
        "};
        let parsed = ns_syntax::parse_for_editor(text);
        let starts: Vec<(String, String)> = folds(&parsed.module, &parsed.comments, text)
            .into_iter()
            .skip(1)
            .map(|fold| {
                let start = fold.span.start as usize;
                (text[start..start + 3].to_string(), fold.collapsed_text)
            })
            .collect();
        let expected = [("  (", " (...)"), ("(\n ", "(...)"), ("(\n ", "(...)")]
            .map(|(start, collapsed)| (start.to_string(), collapsed.to_string()));
        assert_eq!(starts, expected);
    }
}
