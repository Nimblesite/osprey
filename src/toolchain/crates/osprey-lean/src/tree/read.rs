//! Reads a tree source: its inductive types and its definitions.

use super::{Constructor, Def, Inductive, Module, Ty};
use crate::lex::{Tok, Token};
use crate::reader::Reader;
use crate::refusal::{Code, Refusal};

/// Everything `tokens` defines, in order.
pub(super) fn module(tokens: &[Token]) -> Result<Module, Refusal> {
    let mut reader = Reader::new(tokens);
    let mut module = Module::default();
    let mut doc = None;
    while let Some(token) = reader.peek() {
        if let Tok::Doc(text) = &token.tok {
            reader.at += 1;
            doc = Some(text.clone());
            continue;
        }
        command(&mut reader, &mut module, doc.take())?;
    }
    Ok(module)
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
    } else if word(reader, "namespace") || word(reader, "end") {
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
            let fields = self.binders()?;
            constructors.push(Constructor { name, doc, fields });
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
        while self.eat("(") {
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
            "Bool" => Ty::Bool,
            "String" => Ty::Text,
            name => Ty::Named(name.to_owned()),
        })
    }
}
