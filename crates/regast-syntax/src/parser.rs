use std::{collections::HashSet, sync::Arc};

use crate::{
    AstKind, ClassItem, ClassRange, ClassSet, GroupInfo, GroupKind, Node, NodeId, ParseError,
    ParseErrorKind, Pattern, PerlClass, RepKind, Span,
};

const MAX_REPEAT: u32 = 1_000;

/// Parse a regular-expression pattern.
///
/// # Errors
///
/// Returns [`ParseError`] for malformed syntax and deliberately unsupported features.
pub fn parse(src: &str) -> Result<Pattern, ParseError> {
    Parser::new(src).parse()
}

struct Parser {
    src: Arc<str>,
    pos: usize,
    nodes: Vec<Node>,
    groups: Vec<GroupInfo>,
    names: HashSet<Box<str>>,
}

type ParsedClassAtom = (char, bool, Option<(PerlClass, bool)>);

impl Parser {
    fn new(src: &str) -> Self {
        Self {
            src: Arc::from(src),
            pos: 0,
            nodes: Vec::new(),
            groups: Vec::new(),
            names: HashSet::new(),
        }
    }

    fn parse(mut self) -> Result<Pattern, ParseError> {
        let root = self.alternation(None)?;
        if self.peek() == Some(')') {
            return Err(self.error(ParseErrorKind::UnbalancedParen, self.pos, self.pos + 1));
        }
        debug_assert_eq!(self.pos, self.src.len());
        Ok(Pattern {
            src: self.src,
            nodes: self.nodes,
            groups: self.groups,
            root,
        })
    }

    fn alternation(&mut self, terminator: Option<char>) -> Result<NodeId, ParseError> {
        let start = self.pos;
        let mut arms = vec![self.concat(terminator)?];
        while self.peek() == Some('|') {
            self.bump();
            arms.push(self.concat(terminator)?);
        }
        if arms.len() == 1 {
            return Ok(arms[0]);
        }
        Ok(self.add_parent(AstKind::Alt { arms }, Span::new(start, self.pos)))
    }

    fn concat(&mut self, terminator: Option<char>) -> Result<NodeId, ParseError> {
        let start = self.pos;
        let mut parts = Vec::new();
        while let Some(c) = self.peek() {
            if Some(c) == terminator || c == '|' {
                break;
            }
            if matches!(c, '*' | '+' | '?') {
                return Err(self.error(ParseErrorKind::DanglingQuantifier, self.pos, self.pos + 1));
            }
            parts.push(self.repeat()?);
        }
        match parts.len() {
            0 => Ok(self.add(AstKind::Empty, Span::new(start, start))),
            1 => Ok(parts[0]),
            _ => Ok(self.add_parent(AstKind::Concat { parts }, Span::new(start, self.pos))),
        }
    }

    fn repeat(&mut self) -> Result<NodeId, ParseError> {
        let start = self.pos;
        let inner = self.atom()?;
        let kind = match self.peek() {
            Some('?') => {
                self.bump();
                Some(RepKind::ZeroOrOne)
            }
            Some('*') => {
                self.bump();
                Some(RepKind::ZeroOrMore)
            }
            Some('+') => {
                self.bump();
                Some(RepKind::OneOrMore)
            }
            Some('{') => self.counted()?,
            _ => None,
        };
        let Some(kind) = kind else { return Ok(inner) };
        let greedy = if self.peek() == Some('?') {
            self.bump();
            false
        } else {
            true
        };
        if matches!(self.peek(), Some('*' | '+' | '?')) {
            return Err(self.error(ParseErrorKind::DanglingQuantifier, self.pos, self.pos + 1));
        }
        Ok(self.add_parent(
            AstKind::Repeat {
                inner,
                kind,
                greedy,
            },
            Span::new(start, self.pos),
        ))
    }

    fn counted(&mut self) -> Result<Option<RepKind>, ParseError> {
        let start = self.pos;
        let after_brace = start + 1;
        if !self.src[after_brace..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit())
        {
            return Ok(None);
        }
        self.bump();
        let min = self.number()?;
        let (max, had_comma) = if self.peek() == Some(',') {
            self.bump();
            let max = self
                .peek()
                .is_some_and(|c| c.is_ascii_digit())
                .then(|| self.number())
                .transpose()?;
            (max, true)
        } else {
            (Some(min), false)
        };
        if self.peek() != Some('}') {
            return Err(self.error(
                ParseErrorKind::InvalidCounted,
                start,
                self.pos.max(start + 1),
            ));
        }
        self.bump();
        if min > MAX_REPEAT || max.is_some_and(|max| min > max || max > MAX_REPEAT) {
            return Err(self.error(ParseErrorKind::InvalidCounted, start, self.pos));
        }
        Ok(Some(RepKind::Range {
            min,
            max: if had_comma { max } else { Some(min) },
        }))
    }

    fn number(&mut self) -> Result<u32, ParseError> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.bump();
        }
        self.src[start..self.pos]
            .parse()
            .map_err(|_| self.error(ParseErrorKind::InvalidCounted, start, self.pos))
    }

    fn atom(&mut self) -> Result<NodeId, ParseError> {
        let start = self.pos;
        let Some(c) = self.bump() else {
            return Ok(self.add(AstKind::Empty, Span::new(start, start)));
        };
        match c {
            '(' => self.group(start),
            '[' => self.class(start),
            '.' => Ok(self.add(AstKind::Dot, Span::new(start, self.pos))),
            '\\' => self.escaped_atom(start),
            '^' | '$' => Err(self.error(
                ParseErrorKind::UnsupportedFeature("anchors"),
                start,
                self.pos,
            )),
            ')' => Err(self.error(ParseErrorKind::UnbalancedParen, start, self.pos)),
            literal => Ok(self.add(
                AstKind::Literal {
                    c: literal,
                    escaped: false,
                },
                Span::new(start, self.pos),
            )),
        }
    }

    fn group(&mut self, start: usize) -> Result<NodeId, ParseError> {
        let kind = if self.peek() == Some('?') {
            self.bump();
            match self.bump() {
                Some(':') => GroupKind::NonCapture,
                Some('<') => {
                    let name_start = self.pos;
                    while self.peek().is_some_and(|c| c != '>') {
                        self.bump();
                    }
                    if self.peek() != Some('>') || self.pos == name_start {
                        return Err(self.error(
                            ParseErrorKind::UnsupportedFeature("invalid named group"),
                            start,
                            self.pos,
                        ));
                    }
                    let name: Box<str> = self.src[name_start..self.pos].into();
                    self.bump();
                    if !self.names.insert(name.clone()) {
                        return Err(self.error(
                            ParseErrorKind::DuplicateGroupName(name),
                            name_start,
                            self.pos - 1,
                        ));
                    }
                    GroupKind::Capture {
                        index: u32::try_from(self.groups.len()).expect("group arena exceeds u32")
                            + 1,
                        name: Some(name),
                    }
                }
                _ => {
                    return Err(self.error(
                        ParseErrorKind::UnsupportedFeature("lookaround or inline flags"),
                        start,
                        self.pos,
                    ));
                }
            }
        } else {
            GroupKind::Capture {
                index: u32::try_from(self.groups.len()).expect("group arena exceeds u32") + 1,
                name: None,
            }
        };

        let capture = match &kind {
            GroupKind::Capture { index, name } => Some((*index, name.clone())),
            GroupKind::NonCapture => None,
        };
        if let Some((index, name)) = &capture {
            self.groups.push(GroupInfo {
                index: *index,
                name: name.clone(),
                node: NodeId(u32::MAX),
            });
        }
        let inner = self.alternation(Some(')'))?;
        if self.peek() != Some(')') {
            return Err(self.error(ParseErrorKind::UnbalancedParen, start, self.pos));
        }
        self.bump();
        let node = self.add_parent(AstKind::Group { kind, inner }, Span::new(start, self.pos));
        if let Some((index, _)) = capture {
            self.groups[index as usize - 1].node = node;
        }
        Ok(node)
    }

    fn escaped_atom(&mut self, start: usize) -> Result<NodeId, ParseError> {
        let Some(escaped) = self.bump() else {
            return Err(self.error(ParseErrorKind::InvalidEscape('\\'), start, self.pos));
        };
        if escaped.is_ascii_digit() {
            return Err(self.error(
                ParseErrorKind::UnsupportedFeature("backreferences"),
                start,
                self.pos,
            ));
        }
        if let Some((class, negated)) = perl_class(escaped) {
            let mut set = class.set();
            if negated {
                set = set.negate();
            }
            return Ok(self.add(
                AstKind::Class {
                    negated: false,
                    items: vec![ClassItem::Perl { class, negated }],
                    set,
                },
                Span::new(start, self.pos),
            ));
        }
        let c = escape_char(escaped)
            .ok_or_else(|| self.error(ParseErrorKind::InvalidEscape(escaped), start, self.pos))?;
        Ok(self.add(
            AstKind::Literal { c, escaped: true },
            Span::new(start, self.pos),
        ))
    }

    fn class(&mut self, start: usize) -> Result<NodeId, ParseError> {
        let negated = if self.peek() == Some('^') {
            self.bump();
            true
        } else {
            false
        };
        let mut items = Vec::new();
        let mut set = ClassSet::empty();
        while let Some(c) = self.peek() {
            if c == ']' && !items.is_empty() {
                self.bump();
                if negated {
                    set = set.negate();
                }
                return Ok(self.add(
                    AstKind::Class {
                        negated,
                        items,
                        set,
                    },
                    Span::new(start, self.pos),
                ));
            }
            let (left, escaped, perl) = self.class_atom(start)?;
            if let Some((class, class_negated)) = perl {
                let item_set = if class_negated {
                    class.set().negate()
                } else {
                    class.set()
                };
                set = set.union(&item_set);
                items.push(ClassItem::Perl {
                    class,
                    negated: class_negated,
                });
                continue;
            }
            if self.peek() == Some('-')
                && self.src[self.pos + 1..]
                    .chars()
                    .next()
                    .is_some_and(|c| c != ']')
            {
                self.bump();
                let (right, _, right_perl) = self.class_atom(start)?;
                if right_perl.is_some() || left > right {
                    return Err(self.error(
                        ParseErrorKind::InvalidRange {
                            lo: left,
                            hi: right,
                        },
                        start,
                        self.pos,
                    ));
                }
                set = set.union(&ClassSet::from_ranges([ClassRange {
                    start: left,
                    end: right,
                }]));
                items.push(ClassItem::Range {
                    lo: left,
                    hi: right,
                });
            } else {
                set = set.union(&ClassSet::singleton(left));
                items.push(ClassItem::Single { c: left, escaped });
            }
        }
        Err(self.error(ParseErrorKind::UnclosedClass, start, self.pos))
    }

    fn class_atom(&mut self, class_start: usize) -> Result<ParsedClassAtom, ParseError> {
        let start = self.pos;
        let Some(c) = self.bump() else {
            return Err(self.error(ParseErrorKind::UnclosedClass, class_start, self.pos));
        };
        if c != '\\' {
            return Ok((c, false, None));
        }
        let Some(escaped) = self.bump() else {
            return Err(self.error(ParseErrorKind::InvalidEscape('\\'), start, self.pos));
        };
        if let Some(perl) = perl_class(escaped) {
            return Ok(('\0', true, Some(perl)));
        }
        let value = escape_char(escaped)
            .ok_or_else(|| self.error(ParseErrorKind::InvalidEscape(escaped), start, self.pos))?;
        Ok((value, true, None))
    }

    fn add(&mut self, kind: AstKind, span: Span) -> NodeId {
        let id = NodeId(u32::try_from(self.nodes.len()).expect("node arena exceeds u32"));
        self.nodes.push(Node {
            kind,
            span,
            parent: None,
        });
        id
    }

    fn add_parent(&mut self, kind: AstKind, span: Span) -> NodeId {
        let children = kind.children().to_vec();
        let id = self.add(kind, span);
        for child in children {
            self.nodes[child.0 as usize].parent = Some(id);
        }
        id
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn error(&self, kind: ParseErrorKind, start: usize, end: usize) -> ParseError {
        ParseError::new(kind, Span::new(start, end), &self.src)
    }
}

fn perl_class(c: char) -> Option<(PerlClass, bool)> {
    Some(match c {
        'd' => (PerlClass::Digit, false),
        'D' => (PerlClass::Digit, true),
        'w' => (PerlClass::Word, false),
        'W' => (PerlClass::Word, true),
        's' => (PerlClass::Space, false),
        'S' => (PerlClass::Space, true),
        _ => return None,
    })
}

fn escape_char(c: char) -> Option<char> {
    Some(match c {
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '^' | '$'
        | '-' => c,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_complete_grammar_and_parent_links() {
        let pattern = parse(r"(?<word>[a-z]+)(?:\s|_){1,3}?").unwrap();
        assert_eq!(pattern.groups().len(), 1);
        assert_eq!(pattern.root().text(), pattern.source());
        for cursor in pattern.root().walk().skip(1) {
            assert!(cursor.parent().is_some());
        }
    }

    #[test]
    fn is_lossless_for_escapes() {
        let pattern = parse(r"\n[\dA-Z]").unwrap();
        assert_eq!(pattern.root().text(), r"\n[\dA-Z]");
    }

    #[test]
    fn reports_unsupported_features() {
        assert!(matches!(
            parse(r"(a)\1").unwrap_err().kind,
            ParseErrorKind::UnsupportedFeature("backreferences")
        ));
    }

    #[test]
    fn reports_each_structural_error() {
        assert!(matches!(
            parse("a**").unwrap_err().kind,
            ParseErrorKind::DanglingQuantifier
        ));
        assert!(matches!(
            parse("[z-a]").unwrap_err().kind,
            ParseErrorKind::InvalidRange { .. }
        ));
        assert!(matches!(
            parse("[abc").unwrap_err().kind,
            ParseErrorKind::UnclosedClass
        ));
        assert!(matches!(
            parse("a{3,1}").unwrap_err().kind,
            ParseErrorKind::InvalidCounted
        ));
        assert!(matches!(
            parse("a{1001}").unwrap_err().kind,
            ParseErrorKind::InvalidCounted
        ));
        assert!(matches!(
            parse("(?<x>a)(?<x>b)").unwrap_err().kind,
            ParseErrorKind::DuplicateGroupName(_)
        ));
        assert!(matches!(
            parse("(abc").unwrap_err().kind,
            ParseErrorKind::UnbalancedParen
        ));
    }

    #[test]
    fn raw_brace_is_a_literal_when_not_a_count() {
        let pattern = parse("a{x}").unwrap();
        assert_eq!(pattern.root().text(), "a{x}");
    }
}
