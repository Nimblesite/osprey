//! Breaks of an answer that is a record ([MATH-CODE-RECORD]): one field at a
//! time, as for an answer of several parts.

use super::useless::{reads_any, Constant};
use super::{is_number, other, CELLS};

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
    /// Another answer for each field, and how that break is called. The cells that the definition `body` was `given` and only
    /// hands on are no answer of its own: they are the memory that its caller allocated.
    pub(super) fn changes(&self, given: &str, body: &str) -> Option<Vec<(String, String)>> {
        let change = |(field, kind): &(String, String)| {
            let value = other(kind, &format!("whole.{field}"))?;
            Some((
                format!("-{field}"),
                format!("{{ whole with {field} := {value} }}"),
            ))
        };
        let handed_on =
            |(field, kind): &(String, String)| kind == CELLS && handed_on(field, given, body);
        let own = self.fields.iter().filter(|field| !handed_on(field));
        own.map(change).collect()
    }

    /// The record with one field at a time that is always the same, for each of the `constants` of its type. A field that
    /// `body` sets without one of `given`, its parameters, is so in the code that ships.
    pub(super) fn useless(
        &self,
        given: &[(&str, &str)],
        body: &str,
        constants: fn(&str) -> &'static [Constant],
    ) -> Vec<(String, String)> {
        let of_field = |(field, kind): &(String, String)| {
            let field = field.clone();
            let is_fixed = set_to(&field, body).is_some_and(|value| !reads_any(value, given));
            let others = constants(kind).iter().filter(move |_| !is_fixed);
            others.map(move |(name, value)| {
                (
                    format!("{}-{field}", super::useless::always(name)),
                    format!("{{ whole with {field} := {value} }}"),
                )
            })
        };
        self.fields.iter().flat_map(of_field).collect()
    }
}

/// Whether `body` sets `field` to a parameter of its own that is memory, unchanged.
fn handed_on(field: &str, given: &str, body: &str) -> bool {
    let memory: Vec<&str> = groups(given)
        .filter(|(_, kind)| kind.trim() == CELLS)
        .flat_map(|(names, _)| names.split_whitespace())
        .collect();
    set_to(field, body).is_some_and(|value| memory.contains(&value))
}

/// What `body` sets `field` to, when it does so once.
fn set_to<'a>(field: &str, body: &'a str) -> Option<&'a str> {
    let set = format!("{field} := ");
    let values = body.split(&set).skip(1);
    let mut values = values.map(|rest| rest.split([',', '}', '\n']).next().unwrap_or_default());
    let only = values.next().map(str::trim)?;
    values.next().is_none().then_some(only)
}

/// The names and the type of each `(a b : Int64)` of `parameters`.
pub(super) fn groups(parameters: &str) -> impl Iterator<Item = (&str, &str)> {
    let groups = parameters.split('(').skip(1);
    groups.filter_map(|group| group.split(')').next()?.split_once(':'))
}

/// The first number inside a parameter that is a record: `s.shields` of `(s : State)`.
pub(super) fn first_number(parameters: &str, records: &[Record]) -> Option<String> {
    groups(parameters).find_map(|(names, kind)| {
        let record = records.iter().find(|record| record.name == kind.trim())?;
        let (field, _) = record.fields.iter().find(|(_, kind)| is_number(kind))?;
        Some(format!("{}.{field}", names.split_whitespace().next()?))
    })
}
