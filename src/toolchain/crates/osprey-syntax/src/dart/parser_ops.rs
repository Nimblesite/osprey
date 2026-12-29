//! Dart's bitwise operators, symbol literals and typed collection literals
//! ([FLAVOR-DART-CST]). Bitwise operators sit between comparison and
//! additive, as in Dart's grammar.
use super::ast::{DartExpr, DartType};
use super::parser::Parser;
use super::parser_expr::binary_expr;
use super::token::TokenKind;

impl Parser {
    /// `a | b`, the loosest bitwise level.
    pub(super) fn parse_bitwise_or(&mut self) -> DartExpr {
        self.parse_bitwise_level(0)
    }

    /// One level of `|`, `^`, `&` (loosest first), each left-associative.
    fn parse_bitwise_level(&mut self, level: usize) -> DartExpr {
        let (token, op) = match level {
            0 => (TokenKind::Pipe, "|"),
            1 => (TokenKind::Caret, "^"),
            2 => (TokenKind::Amp, "&"),
            _ => return self.parse_shift(),
        };
        let mut left = self.parse_bitwise_level(level + 1);
        while self.peek() == &token {
            let pos = self.pos();
            self.bump();
            let right = self.parse_bitwise_level(level + 1);
            left = binary_expr(op, left, right, pos);
        }
        left
    }

    fn parse_shift(&mut self) -> DartExpr {
        let mut left = self.parse_additive();
        while let Some((operator, width)) = self.shift_operator() {
            let pos = self.pos();
            self.idx += width;
            left = binary_expr(operator, left, self.parse_additive(), pos);
        }
        left
    }

    // Keep individual angle tokens so the type parser can consume nested `>`s.
    fn shift_operator(&self) -> Option<(&'static str, usize)> {
        let first = self.current();
        if !matches!(first.kind, TokenKind::Lt | TokenKind::Gt) {
            return None;
        }
        let follows = |offset: usize| {
            self.tokens.get(self.idx + offset).is_some_and(|token| {
                token.kind == first.kind && token.start == first.start + offset
            })
        };
        if !follows(1) {
            return None;
        }
        Some(match first.kind {
            TokenKind::Lt => ("<<", 2),
            _ if follows(2) => (">>>", 3),
            _ => (">>", 2),
        })
    }

    /// `#name`, or `None` when no symbol literal is next.
    pub(super) fn try_parse_symbol(&mut self) -> Option<DartExpr> {
        let TokenKind::Symbol(name) = self.peek().clone() else {
            return None;
        };
        self.bump();
        Some(DartExpr::Str(name))
    }

    /// `<T>[…]`, `<K, V>{…}` or `<T>{…}` after the opening `<`, else `None`
    /// with the parser rewound.
    pub(super) fn try_parse_typed_collection(&mut self) -> Option<DartExpr> {
        let saved = self.idx;
        let saved_errs = self.errors.len();
        let pos = self.pos();
        self.bump();
        let mut args = vec![self.parse_type()];
        while self.eat(&TokenKind::Comma) {
            args.push(self.parse_type());
        }
        if !self.eat(&TokenKind::Gt) || self.errors.len() != saved_errs {
            self.idx = saved;
            self.errors.truncate(saved_errs);
            return None;
        }
        match (self.peek(), args.len()) {
            (TokenKind::LBracket, 1) => {
                let ty = DartType::Named {
                    name: "List".into(),
                    args,
                    pos,
                };
                Some(self.parse_list_literal(pos, Some(ty)))
            }
            (TokenKind::LBrace, 2) => {
                let ty = Some(DartType::Named {
                    name: "Map".into(),
                    args,
                    pos,
                });
                Some(match self.parse_map_literal() {
                    DartExpr::Map(entries, at, _) => DartExpr::Map(entries, at, ty),
                    DartExpr::MapElements(items, at, _) => DartExpr::MapElements(items, at, ty),
                    other => other,
                })
            }
            (TokenKind::LBrace, 1) => {
                let ty = super::collection_sets::set_of(args.into_iter().next(), pos);
                let items = self.parse_list_literal_in(&TokenKind::LBrace, &TokenKind::RBrace);
                Some(DartExpr::List(items, pos.into(), Some(ty)))
            }
            _ => {
                self.idx = saved;
                self.errors.truncate(saved_errs);
                None
            }
        }
    }

    /// Comma-separated collection elements between `open` and `close`.
    pub(super) fn parse_list_literal_in(
        &mut self,
        open: &TokenKind,
        close: &TokenKind,
    ) -> Vec<DartExpr> {
        self.expect(open, "collection opener");
        let items = self.with_map_elements(false, |parser| parser.parse_items(close));
        self.expect(close, "collection closer");
        items
    }

    /// Comma-separated collection elements up to (not including) `close`.
    pub(super) fn parse_items(&mut self, close: &TokenKind) -> Vec<DartExpr> {
        let mut items = Vec::new();
        while self.peek() != close && self.peek() != &TokenKind::Eof {
            items.push(self.parse_element());
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        items
    }

    /// A collection element can nest another collection element.
    fn parse_element(&mut self) -> DartExpr {
        if !self.enter() {
            return DartExpr::Null;
        }
        let element = self.parse_element_body();
        self.leave();
        element
    }

    fn parse_element_body(&mut self) -> DartExpr {
        let pos = self.pos();
        match self.peek() {
            TokenKind::DotDotDot => {
                self.bump();
                let null_aware = self.eat(&TokenKind::Question);
                DartExpr::Spread {
                    value: Box::new(self.parse_expr()),
                    null_aware,
                    pos,
                }
            }
            TokenKind::Question if self.map_elements => self.parse_map_leaf(),
            TokenKind::Question => {
                self.bump();
                drop(self.parse_expr());
                DartExpr::Unlowered {
                    construct: "null-aware collection elements",
                    pos,
                }
            }
            TokenKind::If => self.parse_collection_if(pos),
            TokenKind::For => self.parse_collection_for(pos),
            _ if self.map_elements => self.parse_map_leaf(),
            _ => self.parse_expr(),
        }
    }

    fn parse_collection_for(&mut self, pos: osprey_ast::Position) -> DartExpr {
        let head = self.parse_for_head();
        let item = self.parse_element();
        match head {
            super::parser_stmt::ForHead::ForIn(variable, iterable, true) => {
                DartExpr::CollectionFor {
                    variable: Box::new(variable),
                    iterable: Box::new(iterable),
                    item: Box::new(item),
                    pos,
                }
            }
            super::parser_stmt::ForHead::CStyle(parts) => DartExpr::CollectionForLoop {
                parts: Box::new(parts),
                item: Box::new(item),
                pos,
            },
            super::parser_stmt::ForHead::ForIn(_, _, false) => DartExpr::Unlowered {
                construct: "collection `for` without a `for`-`in` declaration",
                pos,
            },
            super::parser_stmt::ForHead::ForInIndexed(..) => DartExpr::Unlowered {
                construct: "collection `for` over `indexed`",
                pos,
            },
        }
    }

    fn parse_collection_if(&mut self, pos: osprey_ast::Position) -> DartExpr {
        self.bump();
        self.expect(&TokenKind::LParen, "`(`");
        let condition = Box::new(self.parse_expr());
        let if_case = self.parse_if_case().is_some();
        self.expect(&TokenKind::RParen, "`)`");
        let then_item = Box::new(self.parse_element());
        let else_item = self
            .eat(&TokenKind::Else)
            .then(|| Box::new(self.parse_element()));
        if if_case {
            return DartExpr::Unlowered {
                construct: "collection `if`-`case` elements",
                pos,
            };
        }
        DartExpr::CollectionIf {
            condition,
            then_item,
            else_item,
            pos,
        }
    }
}
