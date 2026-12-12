//! An asynchronous keyword send to the implicit receiver, `<-: at: 1`, as
//! Bracha's canonical grammar derives it (`keywordHereSend = keywordMsg`,
//! `keywordMsg = eventualSendOperator opt , (keyword , binaryExpression)
//! plus`; `r[syntax.eventual-send]`, `r[syntax.implicit-keyword-send]`).

use indoc::indoc;
use ns_syntax::ast::{ExpressionKind, Selector, StatementKind};

// spec: syntax.eventual-send
// spec: syntax.implicit-keyword-send
#[test]
fn an_eventual_keyword_send_to_the_implicit_receiver_is_accepted() {
    let source = indoc! {"
        class A = () (
          m = (
            <-: at: 1 put: 2.
          )
        )
    "};
    let module = match ns_syntax::parse(source) {
        Ok(module) => module,
        Err(diagnostics) => panic!("{diagnostics:?}"),
    };
    let method = module
        .root_class
        .instance_side
        .methods()
        .next()
        .expect("a method");
    let StatementKind::Expression(expression) = &method.body.statements[0].kind else {
        panic!("an expression statement");
    };
    let ExpressionKind::Send(send) = &expression.kind else {
        panic!("a send");
    };
    assert!(send.receiver.synthesized, "the implicit receiver");
    assert!(send.message.eventual);
    assert_eq!(
        send.message.selector,
        Selector::Keyword("at:put:".to_string())
    );
    assert_eq!(ns_syntax::format(source).as_deref().ok(), Some(source));
}

// spec: syntax.eventual-send
// spec: syntax.implicit-keyword-send
#[test]
fn an_eventual_keyword_send_to_the_implicit_receiver_cannot_be_cascaded() {
    let source = "class A = () ( m = ( <-: at: 1; foo ) )";
    let Err(diagnostics) = ns_syntax::parse(source) else {
        panic!("a cascade after an implicit-receiver send is refused");
    };
    assert_eq!(diagnostics[0].rule, Some("syntax.implicit-keyword-send"));
}
