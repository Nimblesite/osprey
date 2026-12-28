//! Clojure's concrete syntax tree → [`Form`]s, as Clojure's reader reads them:
//! literals, `'x`, `#(…)`, comments and discarded forms.
//! Implements [FLAVOR-CLOJURE-CST], [FLAVOR-CLOJURE-LITERALS].
use super::form::{Form, Shape};
use crate::SyntaxError;
use osprey_ast::Position;
use tree_sitter::Node;

/// Reads the forms of one source file.
pub(super) struct Reader<'a> {
    pub(super) source: &'a str,
    pub(super) errors: Vec<SyntaxError>,
}

fn position(node: Node<'_>) -> Position {
    crate::default::position_from_point(node.start_position())
}

impl Reader<'_> {
    /// The forms written directly inside `node`.
    pub(super) fn forms(&mut self, node: Node<'_>) -> Vec<Form> {
        let mut cursor = node.walk();
        let children: Vec<_> = node.children(&mut cursor).collect();
        let mut forms = Vec::new();
        for child in children {
            let metadata = matches!(
                child.kind(),
                "comment" | "dis_expr" | "meta_lit" | "old_meta_lit"
            );
            if child.is_error() || child.is_missing() {
                self.unreadable(child);
            } else if child.is_named() && !metadata {
                forms.push(self.form(child));
            }
        }
        forms
    }

    fn unreadable(&mut self, node: Node<'_>) {
        let message = if node.is_missing() {
            crate::missing_node(node.kind())
        } else {
            crate::unreadable_near(self.text(node))
        };
        self.errors.push(SyntaxError {
            message,
            position: position(node),
        });
    }

    fn text(&self, node: Node<'_>) -> &str {
        self.source.get(node.byte_range()).unwrap_or_default()
    }

    fn refuse(&mut self, node: Node<'_>, message: String) -> Shape {
        self.errors.push(SyntaxError {
            message,
            position: position(node),
        });
        Shape::Refused
    }

    fn form(&mut self, node: Node<'_>) -> Form {
        let pos = position(node);
        let shape = match node.kind() {
            "nil_lit" => Shape::Nil,
            "bool_lit" => Shape::Bool(self.text(node) == "true"),
            "num_lit" => self.number(node),
            "str_lit" => self.string(node),
            "char_lit" => self.character(node),
            "regex_lit" => {
                Shape::Regex(unquoted(self.text(node).trim_start_matches('#')).to_owned())
            }
            "kwd_lit" => self.keyword(node),
            "sym_lit" => Shape::Symbol(self.name(node)),
            "list_lit" => Shape::List(self.forms(node)),
            "vec_lit" => Shape::Vector(self.forms(node)),
            "set_lit" => Shape::Set(self.forms(node)),
            "map_lit" => self.map(node),
            "anon_fn_lit" => self.short_function(node),
            "quoting_lit" => Form::call("quote", self.forms(node), pos).shape,
            "sym_val_lit" => self.special_number(node),
            kind => {
                let construct = refused_syntax(kind);
                self.refuse(node, crate::unsupported("Clojure", construct))
            }
        };
        Form::new(shape, pos)
    }

    /// A symbol's own text, without the metadata written before it.
    fn name(&self, node: Node<'_>) -> String {
        let part = |field| node.child_by_field_name(field).map(|part| self.text(part));
        match (part("namespace"), part("name")) {
            (Some(space), Some(name)) => format!("{space}/{name}"),
            (_, name) => name.unwrap_or_else(|| self.text(node)).to_owned(),
        }
    }

    fn keyword(&mut self, node: Node<'_>) -> Shape {
        match self.text(node).strip_prefix("::") {
            Some(_) => self.refuse(node, crate::unsupported("Clojure", "`::` keywords")),
            None => Shape::Keyword(self.name(node)),
        }
    }

    fn map(&mut self, node: Node<'_>) -> Shape {
        let items = self.forms(node);
        if items.len() % 2 == 1 {
            return self.refuse(
                node,
                "This map has a key without a value. Write a value after each key.".into(),
            );
        }
        Shape::Map(items)
    }

    fn number(&mut self, node: Node<'_>) -> Shape {
        let text = self.text(node).to_owned();
        let unsigned = text.trim_start_matches(['+', '-']);
        let negative = text.starts_with('-');
        let radix = if unsigned.starts_with("0x") || unsigned.starts_with("0X") {
            Some((16, unsigned.get(2..).unwrap_or_default()))
        } else if unsigned.len() > 1
            && unsigned.bytes().all(|byte| byte.is_ascii_digit())
            && unsigned.starts_with('0')
        {
            Some((8, unsigned))
        } else {
            None
        };
        if let Some((radix, digits)) = radix {
            let signed = if negative {
                format!("-{digits}")
            } else {
                digits.to_owned()
            };
            return match i64::from_str_radix(&signed, radix) {
                Ok(value) => Shape::Int(value),
                Err(_) => self.refuse(node, crate::int_out_of_range(&text)),
            };
        }
        if unsigned.bytes().all(|byte| byte.is_ascii_digit()) {
            return match text.trim_start_matches('+').parse() {
                Ok(value) => Shape::Int(value),
                Err(_) => self.refuse(node, crate::int_out_of_range(&text)),
            };
        }
        match text.parse::<f64>() {
            Ok(value) if value.is_finite() => Shape::Float(value),
            Ok(_) => self.refuse(node, crate::float_out_of_range(&text)),
            Err(_) => self.refuse(
                node,
                crate::unsupported("Clojure", "ratios, `N` and `M` numbers and radix numbers"),
            ),
        }
    }

    fn special_number(&mut self, node: Node<'_>) -> Shape {
        match self.text(node) {
            "##Inf" => Shape::Float(f64::INFINITY),
            "##-Inf" => Shape::Float(f64::NEG_INFINITY),
            "##NaN" => Shape::Float(f64::NAN),
            _ => self.refuse(node, crate::unreadable_near(self.text(node))),
        }
    }

    fn string(&mut self, node: Node<'_>) -> Shape {
        let body = unquoted(self.text(node)).to_owned();
        match unescaped(&body) {
            Some(text) => Shape::Text(text),
            None => self.refuse(
                node,
                "This string has an escape Clojure does not know. Use `\\n`, `\\t`, `\\r`, `\\b`, `\\f`, `\\\"`, `\\\\` or `\\uXXXX`.".into(),
            ),
        }
    }

    fn character(&mut self, node: Node<'_>) -> Shape {
        let name = self.text(node).trim_start_matches('\\').to_owned();
        let text = match name.as_str() {
            "" => "\\".to_owned(),
            "newline" => "\n".to_owned(),
            "space" => " ".to_owned(),
            "tab" => "\t".to_owned(),
            "return" => "\r".to_owned(),
            "backspace" => "\u{8}".to_owned(),
            "formfeed" => "\u{c}".to_owned(),
            one if one.chars().count() == 1 => name,
            code => match code.strip_prefix('u').and_then(code_point) {
                Some(found) => found.to_string(),
                None => return self.refuse(node, crate::unreadable_near(self.text(node))),
            },
        };
        Shape::Char(text)
    }

    /// `#(f % %2 %&)` is `(fn [%1 %2 & %&] (f %1 %2 %&))`.
    fn short_function(&mut self, node: Node<'_>) -> Shape {
        let pos = position(node);
        let mut body = Form::list(self.forms(node), pos);
        let mut highest = 0;
        let mut rest = false;
        number_arguments(&mut body, &mut highest, &mut rest);
        let mut parameters: Vec<_> = (1..=highest)
            .map(|index| Form::symbol(&format!("%{index}"), pos))
            .collect();
        if rest {
            parameters.push(Form::symbol("&", pos));
            parameters.push(Form::symbol("%&", pos));
        }
        Form::call("fn", vec![Form::vector(parameters, pos), body], pos).shape
    }
}

/// Renames `%` to `%1`, and finds the highest argument and `%&`.
fn number_arguments(form: &mut Form, highest: &mut usize, rest: &mut bool) {
    match &mut form.shape {
        Shape::Symbol(name) if name == "%" => {
            "%1".clone_into(name);
            *highest = (*highest).max(1);
        }
        Shape::Symbol(name) if name == "%&" => *rest = true,
        Shape::Symbol(name) => {
            if let Some(index) = name.strip_prefix('%').and_then(|text| text.parse().ok()) {
                *highest = (*highest).max(index);
            }
        }
        Shape::List(items) | Shape::Vector(items) | Shape::Map(items) | Shape::Set(items) => {
            for item in items {
                number_arguments(item, highest, rest);
            }
        }
        _ => {}
    }
}

fn unquoted(text: &str) -> &str {
    let open = text.strip_prefix('"').unwrap_or(text);
    open.strip_suffix('"').unwrap_or(open)
}

fn code_point(digits: &str) -> Option<char> {
    (digits.len() == 4)
        .then(|| u32::from_str_radix(digits, 16).ok())
        .flatten()
        .and_then(char::from_u32)
}

fn unescaped(body: &str) -> Option<String> {
    let mut out = String::with_capacity(body.len());
    let mut rest = body.chars();
    while let Some(next) = rest.next() {
        if next != '\\' {
            out.push(next);
            continue;
        }
        out.push(match rest.next()? {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'b' => '\u{8}',
            'f' => '\u{c}',
            '"' => '"',
            '\\' => '\\',
            'u' => {
                let digits: String = rest.by_ref().take(4).collect();
                code_point(&digits)?
            }
            _ => return None,
        });
    }
    Some(out)
}

fn refused_syntax(kind: &str) -> &'static str {
    match kind {
        "derefing_lit" => "`@`, because it has no atoms or other mutable references",
        "var_quoting_lit" => "`#'`, because it has no vars at run time",
        "syn_quoting_lit" | "unquoting_lit" | "unquote_splicing_lit" => {
            "syntax quotes, because it has no macros of your own"
        }
        "read_cond_lit" | "splicing_read_cond_lit" => "reader conditionals",
        "tagged_or_ctor_lit" => "tagged literals",
        "ns_map_lit" => "namespaced maps",
        _ => "this reader syntax",
    }
}
