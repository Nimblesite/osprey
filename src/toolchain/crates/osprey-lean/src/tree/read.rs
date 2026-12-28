//! Reads a tree source: its inductive types and its definitions.

use super::terms::MAP;
use super::{Constructor, Def, Inductive, Module, Ty};
use crate::lex::{Tok, Token};
use crate::reader::Reader;
use crate::refusal::{Code, Refusal};

/// Put everything `tokens` defines into `module`, in order.
pub(super) fn module(tokens: &[Token], module: &mut Module) -> Result<(), Refusal> {
    let mut reader = Reader::new(tokens);
    let mut doc = None;
    while let Some(token) = reader.peek() {
        if let Tok::Doc(text) = &token.tok {
            reader.at += 1;
            doc = Some(text.clone());
            continue;
        }
        command(&mut reader, module, doc.take())?;
    }
    Ok(())
}

fn command(
    reader: &mut Reader<'_>,
    module: &mut Module,
    doc: Option<String>,
) -> Result<(), Refusal> {
    if word(reader, "inductive") {
        module.types.push(reader.inductive(doc)?);
    } else if word(reader, "def") {
        module.defs.push(reader.tree_def(doc)?);
    } else if reader.word("open") && opens_type(reader, module) {
        let fix = "an opened type's constructors look like new names here; write `.name` instead";
        return reader.refuse(Code::UnsupportedCommand, fix);
    } else if ["namespace", "end", "import", "open"]
        .iter()
        .any(|command| word(reader, command))
    {
        // The name that follows on the same line.
        if !reader.on_new_line() {
            reader.at += 1;
        }
    } else if !word(reader, "mutual") {
        let fix = "a tree source holds `inductive`, `def`, `mutual`, `namespace` and `end`";
        return reader.refuse(Code::UnexpectedToken, fix);
    }
    Ok(())
}

/// Whether the `open` that is next opens an inductive type.
fn opens_type(reader: &Reader<'_>, module: &Module) -> bool {
    let name = reader.tokens.get(reader.at + 1).map(|token| &token.tok);
    let Some(Tok::Ident(name)) = name else {
        return false;
    };
    let last = name.rsplit('.').next();
    last.is_some_and(|name| module.inductive(name).is_some())
}

/// Consume `wanted` if it is next.
pub(super) fn word(reader: &mut Reader<'_>, wanted: &str) -> bool {
    let found = reader.word(wanted);
    if found {
        reader.at += 1;
    }
    found
}

impl Reader<'_> {
    /// Any identifier with no dot in it.
    pub(super) fn plain(&mut self) -> Result<String, Refusal> {
        match self.ident().filter(|name| !name.contains('.')) {
            Some(name) => {
                self.at += 1;
                Ok(name.to_owned())
            }
            None => self.refuse(Code::UnexpectedToken, "a name is missing here"),
        }
    }

    fn inductive(&mut self, doc: Option<String>) -> Result<Inductive, Refusal> {
        let name = self.plain()?;
        if !word(self, "where") {
            return self.refuse(Code::UnexpectedToken, "write `where` after the type's name");
        }
        let mut constructors = Vec::new();
        loop {
            let before = self.at;
            let doc = match self.peek().map(|token| &token.tok) {
                Some(Tok::Doc(text)) => {
                    self.at += 1;
                    Some(text.clone())
                }
                _ => None,
            };
            if !self.eat("|") {
                self.at = before;
                break;
            }
            let name = self.plain()?;
            if MAP.contains(&name.as_str()) {
                let fix = format!("`{name}` is a constructor of `Map`; choose another name");
                return self.refuse(Code::ReservedName, fix);
            }
            let fields = self.binders()?;
            constructors.push(Constructor { name, doc, fields });
        }
        // What Lean derives, Rust derives for every type.
        if word(self, "deriving") {
            while !self.on_new_line() {
                self.at += 1;
            }
        }
        Ok(Inductive {
            name,
            doc,
            constructors,
        })
    }

    fn tree_def(&mut self, doc: Option<String>) -> Result<Def, Refusal> {
        let name = self.plain()?;
        let params = self.binders()?;
        self.expect(":", "a definition gives the type it answers")?;
        let result = self.tree_ty()?;
        self.expect(":=", "a definition's body follows `:=`")?;
        let body = self.term()?;
        if word(self, "termination_by") {
            while !self.at_command() && !self.on_new_line() {
                self.at += 1;
            }
        }
        // Why a recursion ends is Lean's business.
        if word(self, "decreasing_by") {
            while self.peek().is_some() && !(self.on_new_line() && self.place().1 == 0) {
                self.at += 1;
            }
        }
        Ok(Def {
            name,
            doc,
            params,
            result,
            body,
        })
    }

    /// `(a b : T) (c : U)`.
    fn binders(&mut self) -> Result<Vec<(String, Ty)>, Refusal> {
        let mut all = Vec::new();
        loop {
            if self.eat("{") {
                self.behind()?;
                continue;
            }
            if !self.eat("(") {
                break;
            }
            let mut names = Vec::new();
            while !self.eat(":") {
                names.push(self.plain()?);
            }
            let ty = self.tree_ty()?;
            self.expect(")", "close the parameter")?;
            all.extend(names.into_iter().map(|name| (name, ty.clone())));
        }
        Ok(all)
    }

    /// `before : Option String}`: the name that the entries of a map stand behind, which no Rust has.
    fn behind(&mut self) -> Result<(), Refusal> {
        let _before = self.plain()?;
        self.expect(":", "a parameter gives its type")?;
        if !word(self, "Option") || !word(self, "String") {
            let fix = "the only parameter in braces is the name that a map stands behind, an `Option String`";
            return self.refuse(Code::UnsupportedType, fix);
        }
        self.expect("}", "close the parameter")
    }

    /// `A → B`, `A × B`, `List A`, `Option A` or a name.
    fn tree_ty(&mut self) -> Result<Ty, Refusal> {
        let left = self.factor()?;
        if !self.eat("→") {
            return Ok(left);
        }
        Ok(match self.tree_ty()? {
            Ty::Function(mut params, result) => {
                params.insert(0, left);
                Ty::Function(params, result)
            }
            result => Ty::Function(vec![left], Box::new(result)),
        })
    }

    fn factor(&mut self) -> Result<Ty, Refusal> {
        let left = self.applied_ty()?;
        if self.eat("×") {
            return Ok(Ty::Pair(Box::new(left), Box::new(self.factor()?)));
        }
        Ok(left)
    }

    fn applied_ty(&mut self) -> Result<Ty, Refusal> {
        if word(self, "List") {
            return Ok(Ty::List(Box::new(self.atomic_ty()?)));
        }
        if word(self, "Option") {
            return Ok(Ty::Option(Box::new(self.atomic_ty()?)));
        }
        if word(self, "Map") {
            let value = self.atomic_ty()?;
            // The name that the entries stand behind, which only the proofs in the map read.
            let _before = self.plain()?;
            return Ok(Ty::Map(Box::new(value)));
        }
        self.atomic_ty()
    }

    fn atomic_ty(&mut self) -> Result<Ty, Refusal> {
        if self.eat("(") {
            let ty = self.tree_ty()?;
            self.expect(")", "close the type")?;
            return Ok(ty);
        }
        Ok(match self.plain()?.as_str() {
            "UInt32" => Ty::Word,
            "Int64" => Ty::Number,
            "Bool" => Ty::Bool,
            "String" => Ty::Text,
            name => Ty::Named(name.to_owned()),
        })
    }
}
