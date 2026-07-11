use fancy_regex::Regex;
use regast::Regast;

#[test]
fn capture_spans_agree_with_greedy_reference() {
    let cases = [
        ("(a*?)(a*)", "aa"),
        ("(a+?)(a*)", "aaa"),
        ("(a{1,3}?)(a*)", "aaaa"),
        ("((a|aa)*?)(a*)", "aaaa"),
        ("(a??)(a?)", "a"),
        ("((?:a?)*)b", "aab"),
        ("((?:|a))(a*)", "a"),
        ("(a?|b)(a*)", "aa"),
    ];

    for (pattern, input) in cases {
        let tree = Regast::builder(pattern)
            .greedy()
            .build()
            .unwrap()
            .parse(input)
            .unwrap();
        let actual = tree.captures_compat();
        let reference = Regex::new(&format!(r"\A(?:{pattern})\z"))
            .unwrap()
            .captures(input)
            .unwrap()
            .expect("test case matches");
        let expected: Vec<_> = (0..reference.len())
            .map(|index| {
                reference
                    .get(index)
                    .map(|m| regast::Span::new(m.start(), m.end()))
            })
            .collect();
        assert_eq!(actual, expected, "pattern {pattern}");
    }
}
