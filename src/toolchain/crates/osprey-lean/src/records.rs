//! Records of the fragment [MATH-CODE-RECORD]: `structure Name where`, a field
//! `s.f`, `{ f := v, … }` for a whole value and `{ s with f := v }` for a value
//! that keeps every other field of `s`. A value is always read as all its
//! fields in declared order, so no target has to know what `with` leaves alone.

use crate::lex::Tok;
use crate::model::{Expr, Module, Record, Ty};
use crate::names::{method_of, Head};
use crate::reader::Reader;
use crate::refusal::{Code, Refusal};
use crate::term::require;

/// A field and the value the source gives it.
type Given = (String, Expr);

impl Module {
    /// The type of the field `name` of record `index`.
    pub(crate) fn field(&self, index: usize, name: &str) -> Option<Ty> {
        self.records.get(index)?.field(name)
    }

    /// Refuses a module with a record, for a target that writes none.
    pub(crate) fn without_records(&self, target: &str) -> Result<(), Refusal> {
        let Some(record) = self.records.first() else {
            return Ok(());
        };
        let message = format!(
            "`{}` cannot be {target}: only the C target writes a `structure`. Pass its fields one by one.",
            record.name
        );
        Err(Refusal::at(Code::UnsupportedType, (1, 0), message))
    }
}

impl Record {
    fn field(&self, name: &str) -> Option<Ty> {
        let mut fields = self.fields.iter();
        fields.find(|(field, _)| field == name).map(|(_, ty)| *ty)
    }
}

impl Reader<'_> {
    /// `structure Name where`, then each field as `name : Type` on its own line.
    pub(crate) fn structure(&mut self, doc: Option<String>) -> Result<(), Refusal> {
        self.at += 1;
        let name = self.record_name()?;
        if !self.word("where") {
            let fix = "a record reads `structure Name where`, then its fields";
            return self.refuse(Code::UnexpectedToken, fix);
        }
        self.at += 1;
        let mut fields = Vec::new();
        while self.at_field() {
            self.fields_of_one_type(&mut fields)?;
        }
        if fields.is_empty() {
            return self.refuse(
                Code::UnexpectedToken,
                format!("`{name}` has no field: write `name : Type` under it"),
            );
        }
        self.records.push(Record { name, doc, fields });
        Ok(())
    }

    fn record_name(&mut self) -> Result<String, Refusal> {
        let capital = |name: &&str| {
            name.starts_with(|first: char| first.is_ascii_uppercase())
                && name.chars().all(|c| c.is_ascii_alphanumeric())
        };
        let Some(name) = self.ident().filter(capital) else {
            let fix = "a record's name is a capital ASCII letter, then letters and digits";
            return self.refuse(Code::UnsupportedName, fix);
        };
        let builtin = ["Float", "Bool", "Int64", "UInt64"].contains(&name);
        if builtin || self.record(name).is_some() {
            return self.refuse(Code::DuplicateName, format!("`{name}` is already a type"));
        }
        self.at += 1;
        Ok(name.to_owned())
    }

    /// Whether an indented field comes next, passing its documentation.
    fn at_field(&mut self) -> bool {
        let mut rest = self.tokens.iter().skip(self.at);
        let documented = matches!(
            rest.clone().next().map(|token| &token.tok),
            Some(Tok::Doc(_))
        );
        let found = rest
            .nth(usize::from(documented))
            .is_some_and(|token| token.column > 0 && matches!(token.tok, Tok::Ident(_)));
        self.at += usize::from(found && documented);
        found
    }

    fn fields_of_one_type(&mut self, fields: &mut Vec<(String, Ty)>) -> Result<(), Refusal> {
        let first = fields.len();
        while !self.sym(":") {
            if let Some(name) = self.ident().filter(|name| given(fields, name).is_some()) {
                let fix = format!("`{name}` is already a field of this record");
                return self.refuse(Code::DuplicateName, fix);
            }
            let name = self.fresh_name(crate::model::reserved)?;
            fields.push((name, Ty::Bool));
        }
        self.at += 1;
        let place = self.place();
        let ty = self.ty()?;
        if matches!(ty, Ty::Record(_)) {
            let fix = "a record holds numbers and `Bool`, not another record";
            return Err(Refusal::at(Code::UnsupportedType, place, fix));
        }
        let new = fields.iter_mut().skip(first);
        new.for_each(|(_, declared)| *declared = ty);
        Ok(())
    }

    /// The record type `name`, plain or qualified by the namespace.
    pub(crate) fn record(&self, name: &str) -> Option<Ty> {
        let space = self.namespace.as_deref();
        let local = space
            .and_then(|space| name.strip_prefix(space)?.strip_prefix('.'))
            .unwrap_or(name);
        let index = self.records.iter().position(|record| record.name == local);
        index.map(Ty::Record)
    }

    /// `receiver.name`: a field of a record, or a function of `Float` or `Int64`.
    pub(crate) fn member(
        &mut self,
        place: (usize, usize),
        name: &str,
        receiver: Expr,
        ty: Ty,
    ) -> Result<Head, Refusal> {
        let Ty::Record(index) = ty else {
            let function = method_of(place, name, receiver, ty)?;
            return self.called(place, function);
        };
        let field = self
            .records
            .get(index)
            .and_then(|record| record.field(name));
        let Some(found) = field else {
            let message = format!("this record has no field `{name}`");
            return Err(Refusal::at(Code::UnknownName, place, message));
        };
        let value = Expr::Field(Box::new(receiver), name.to_owned());
        Ok(Head::Value(value, found, None))
    }

    /// `{ f := v, … }` where a record is expected, or `{ s with f := v, … }`.
    pub(crate) fn braces(&mut self, expected: Option<Ty>) -> Result<Head, Refusal> {
        let place = self.place();
        self.at += 1;
        let base = self.base()?;
        let ty = base.as_ref().map(|(_, ty)| *ty).or(expected);
        let Some(Ty::Record(index)) = ty else {
            let fix =
                "nothing here says which record this is; give the `let` or the definition its type";
            return Err(Refusal::at(Code::UnsupportedType, place, fix));
        };
        let fields = self.records.get(index).map(|record| record.fields.clone());
        let fields = fields.unwrap_or_default();
        let mut values = self.given_fields(&fields)?;
        let whole: Result<Vec<Given>, Refusal> = fields
            .iter()
            .map(|(field, _)| {
                let at = values.iter().position(|(name, _)| name == field);
                match (at, &base) {
                    (Some(at), _) => Ok(values.swap_remove(at)),
                    (None, Some((base, _))) => {
                        let kept = Expr::Field(Box::new(base.clone()), field.clone());
                        Ok((field.clone(), kept))
                    }
                    (None, None) => {
                        let message = format!("the field `{field}` has no value here");
                        Err(Refusal::at(Code::ArityMismatch, place, message))
                    }
                }
            })
            .collect();
        Ok(Head::Value(
            Expr::Record(index, whole?),
            Ty::Record(index),
            None,
        ))
    }

    /// The `s` of `{ s with`: a name, so keeping its fields computes nothing twice.
    fn base(&mut self) -> Result<Option<(Expr, Ty)>, Refusal> {
        let with = self.tokens.get(self.at + 1);
        if !with.is_some_and(|token| token.tok == Tok::Ident("with".to_owned())) {
            return Ok(None);
        }
        let place = self.place();
        let local = self.ident().and_then(|name| {
            let mut locals = self.locals.iter();
            locals.find(|(local, _)| local == name)
        });
        let Some((name, ty @ Ty::Record(_))) = local.cloned() else {
            let fix = "`with` changes a record that a parameter or a `let` names";
            return Err(Refusal::at(Code::TypeMismatch, place, fix));
        };
        self.at += 2;
        Ok(Some((Expr::Name(name), ty)))
    }

    /// `f := v, …` up to the closing brace, each field once and of its type.
    fn given_fields(&mut self, fields: &[(String, Ty)]) -> Result<Vec<Given>, Refusal> {
        let mut values: Vec<Given> = Vec::new();
        loop {
            let place = self.place();
            let name = self.ident().unwrap_or_default().to_owned();
            let Some(want) = given(fields, &name) else {
                let fix = format!("`{name}` is not a field of this record; write `field := value`");
                return self.refuse(Code::UnknownName, fix);
            };
            if given(&values, &name).is_some() {
                let message = format!("`{name}` has two values here");
                return Err(Refusal::at(Code::DuplicateName, place, message));
            }
            self.at += 1;
            self.expect(":=", "a field takes its value with `:=`")?;
            let at = self.place();
            let (value, ty, _) = self.expr(0, Some(*want))?;
            require(at, ty, *want, "this field")?;
            values.push((name, value));
            if !self.eat(",") {
                self.expect("}", "close the record")?;
                return Ok(values);
            }
        }
    }
}

fn given<'a, T>(pairs: &'a [(String, T)], name: &str) -> Option<&'a T> {
    let mut pairs = pairs.iter();
    pairs.find(|(key, _)| key == name).map(|(_, value)| value)
}
