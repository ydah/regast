use regast::{Regast, Span};

#[test]
fn earlier_subexpressions_are_longest() {
    for pattern in ["(a|aa)(a?)", "(a*)(a*)"] {
        let tree = Regast::new(pattern).unwrap().parse("aa").unwrap();
        assert_eq!(
            tree.captures_compat(),
            [
                Some(Span::new(0, 2)),
                Some(Span::new(0, 2)),
                Some(Span::new(2, 2)),
            ],
            "pattern {pattern}"
        );
    }
}

#[test]
fn repeated_alternation_prefers_one_long_iteration() {
    let tree = Regast::new("(a|aa)*").unwrap().parse("aa").unwrap();
    let groups = tree.group_all(1);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].span, Span::new(0, 2));
}
