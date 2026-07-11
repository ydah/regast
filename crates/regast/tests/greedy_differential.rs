use fancy_regex::Regex;
use regast::{Backend, Regast};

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
        ("(([ab]b)|[ab])(((?:[ab])?)+)", "bbb"),
    ];

    for (pattern, input) in cases {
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
        for backend in [Backend::Derivative, Backend::Antimirov, Backend::TaggedNfa] {
            let tree = Regast::builder(pattern)
                .greedy()
                .backend(backend)
                .build()
                .unwrap()
                .parse(input)
                .unwrap();
            assert_eq!(
                tree.captures_compat(),
                expected,
                "pattern {pattern}, backend {backend:?}"
            );
        }
    }
}
