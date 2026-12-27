//! Breaks of an answer that is a record ([MATH-CODE-RECORD]): one field at a
//! time, as for an answer of several parts.

use super::{is_number, other};

/// A `structure` of the source.
pub(super) struct Record {
    /// Its name.
    pub(super) name: String,
    /// Each field and its type.
    fields: Vec<(String, String)>,
}

/// Every `structure Name where` in `lines`, with its fields.
pub(super) fn of(lines: &[&str]) -> Vec<Record> {
    let starts = lines.iter().enumerate();
    starts
        .filter_map(|(at, line)| {
            let name = line.strip_prefix("structure ")?.split_whitespace().next()?;
            let body = lines
                .iter()
                .skip(at.saturating_add(1))
                .take_while(|line| line.is_empty() || line.starts_with(char::is_whitespace));
            let fields = body.filter_map(|line| line.split_once(':')).flat_map(typed);
            Some(Record {
                name: name.to_owned(),
                fields: fields.collect(),
            })
        })
        .collect()
}

/// `a b : Int64` as each name with the type.
fn typed((names, kind): (&str, &str)) -> Vec<(String, String)> {
    let names = names.split_whitespace();
    names
        .map(|name| (name.to_owned(), kind.trim().to_owned()))
        .collect()
}

impl Record {
    /// Another answer for each field, and how that break is called.
    pub(super) fn changes(&self) -> Option<Vec<(String, String)>> {
        let change = |(field, kind): &(String, String)| {
            let value = other(kind, &format!("whole.{field}"))?;
            Some((
                format!("-{field}"),
                format!("{{ whole with {field} := {value} }}"),
            ))
        };
        self.fields.iter().map(change).collect()
    }
}

/// The first number inside a parameter that is a record: `s.shields` of `(s : State)`.
pub(super) fn first_number(parameters: &str, records: &[Record]) -> Option<String> {
    let groups = parameters.split('(').skip(1);
    groups
        .filter_map(|group| group.split(')').next()?.split_once(':'))
        .find_map(|(names, kind)| {
            let record = records.iter().find(|record| record.name == kind.trim())?;
            let (field, _) = record.fields.iter().find(|(_, kind)| is_number(kind))?;
            Some(format!("{}.{field}", names.split_whitespace().next()?))
        })
}
