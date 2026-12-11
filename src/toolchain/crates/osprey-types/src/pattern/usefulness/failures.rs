//! Explicit failure coverage ([ERR-MATCH], [ERR-MODEL-GAPS-PATTERN]).

use super::{
    matrix::project_open_row, Checker, Erasure, MatchArm, ResultSlot, Row, Space, TypeError,
    OPEN_ROW, ROW,
};
use crate::ty::names;
use osprey_ast::Expr;
use std::collections::BTreeSet;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Slot {
    constructor: String,
    arity: usize,
    field: usize,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Required {
    Failure,
    NamedCases(Vec<(String, usize)>),
}

type Requirement = (Vec<Slot>, Required);

struct Candidate {
    space: Space,
    earlier_alternatives: Vec<Space>,
}

impl Checker {
    pub(in crate::pattern) fn check_failure_coverage(
        &mut self,
        arms: &[MatchArm],
        erasure: Erasure,
    ) {
        if self.result_patterns.is_empty() || arms.iter().any(generated_result_default) {
            return;
        }
        let rows: Vec<Row> = arms
            .iter()
            .map(|arm| vec![self.pattern_space(&arm.pattern, erasure)])
            .collect();
        let mut requirements = BTreeSet::new();
        for space in rows.iter().flatten() {
            self.failure_requirements(space, false, &mut Vec::new(), &mut requirements);
        }
        for (index, row) in rows.iter().enumerate() {
            if let Some(error) =
                self.failure_error(&arms[index], &rows[..index], row, &requirements, erasure)
            {
                self.errors.push(error);
            }
        }
    }

    fn failure_error(
        &self,
        arm: &MatchArm,
        earlier: &[Row],
        row: &Row,
        requirements: &BTreeSet<Requirement>,
        erasure: Erasure,
    ) -> Option<TypeError> {
        let space = row.first()?;
        let (required, witness) = requirements.iter().find_map(|(path, required)| {
            self.unacknowledged_witness(earlier, space, path, required, erasure)
                .map(|witness| (required, witness))
        })?;
        let remedy = match required {
            Required::Failure => "Match the failure explicitly, with a payload field.",
            Required::NamedCases(_) => "Name each reachable case of the inspected failure payload.",
        };
        let position = match &arm.body {
            Expr::Block { position, .. } => *position,
            _ => None,
        };
        Some(
            TypeError::new(format!(
                "This arm can catch `{}` without explicitly handling it. {remedy}",
                self.render_row(&witness)
            ))
            .with_pos(position),
        )
    }

    fn unacknowledged_witness(
        &self,
        earlier: &[Row],
        space: &Space,
        path: &[Slot],
        required: &Required,
        erasure: Erasure,
    ) -> Option<Row> {
        unacknowledged(space, path, required)
            .into_iter()
            .find_map(|candidate| {
                if candidate.earlier_alternatives.is_empty() {
                    return self.useful_in(earlier, &[candidate.space], erasure.whole);
                }
                let rows: Vec<_> = earlier
                    .iter()
                    .cloned()
                    .chain(
                        candidate
                            .earlier_alternatives
                            .into_iter()
                            .map(|space| vec![space]),
                    )
                    .collect();
                self.useful_in(&rows, &[candidate.space], erasure.whole)
            })
    }

    fn failure_requirements(
        &self,
        space: &Space,
        inside_failure: bool,
        path: &mut Vec<Slot>,
        required: &mut BTreeSet<Requirement>,
    ) {
        match space {
            Space::Or(alternatives) => {
                for alternative in alternatives {
                    self.failure_requirements(alternative, inside_failure, path, required);
                }
            }
            Space::Ctor(name, fields, slot) => {
                if *slot != ResultSlot::Other {
                    let _ = required.insert((path.clone(), Required::Failure));
                } else if inside_failure && let Some(cases) = self.named_cases(name) {
                    let _ = required.insert((path.clone(), Required::NamedCases(cases)));
                }
                let inside_failure =
                    inside_failure || (name == names::ERROR && *slot != ResultSlot::Other);
                for (field, space) in fields.iter().enumerate() {
                    path.push(Slot {
                        constructor: name.clone(),
                        arity: fields.len(),
                        field,
                    });
                    self.failure_requirements(space, inside_failure, path, required);
                    drop(path.pop());
                }
            }
            Space::Any | Space::Opaque(..) => {}
        }
    }

    fn named_cases(&self, constructor: &str) -> Option<Vec<(String, usize)>> {
        let info = self.ctors.get(constructor)?;
        if info.owner_is_record || info.owner == names::RESULT {
            return None;
        }
        let cases = self.union_variants.get(&info.owner)?;
        Some(
            cases
                .iter()
                .map(|case| (case.clone(), self.arity(case)))
                .collect(),
        )
    }
}

fn generated_result_default(arm: &MatchArm) -> bool {
    matches!(&arm.pattern, osprey_ast::Pattern::Constructor { name, fields, .. }
        if name == names::SUCCESS && fields.iter().any(|field| field == osprey_ast::RESULT_DEFAULT_PAYLOAD))
}

fn unacknowledged(space: &Space, path: &[Slot], required: &Required) -> Vec<Candidate> {
    match space {
        Space::Or(alternatives) => unacknowledged_alternatives(alternatives, path, required),
        Space::Any => vec![Candidate {
            space: restrict_missing(path, required),
            earlier_alternatives: Vec::new(),
        }],
        Space::Ctor(name, args, slot) if let Some((step, rest)) = path.split_first() => {
            unacknowledged_slot(name, args, *slot, step, rest, required).unwrap_or_default()
        }
        Space::Ctor(name, _, ResultSlot::Omitted)
            if matches!(required, Required::Failure) && name == names::ERROR =>
        {
            vec![Candidate {
                space: space.clone(),
                earlier_alternatives: Vec::new(),
            }]
        }
        Space::Ctor(..) | Space::Opaque(..) => Vec::new(),
    }
}

fn unacknowledged_alternatives(
    alternatives: &[Space],
    path: &[Slot],
    required: &Required,
) -> Vec<Candidate> {
    alternatives
        .iter()
        .enumerate()
        .flat_map(|(index, alternative)| {
            unacknowledged(alternative, path, required)
                .into_iter()
                .map(move |mut candidate| {
                    candidate
                        .earlier_alternatives
                        .extend_from_slice(&alternatives[..index]);
                    candidate
                })
        })
        .collect()
}

fn unacknowledged_slot(
    name: &str,
    args: &[Space],
    kind: ResultSlot,
    step: &Slot,
    rest: &[Slot],
    required: &Required,
) -> Option<Vec<Candidate>> {
    let (name, args, index) = align_slot(name, args, step)?;
    let slot = args.get(index)?;
    let enclosing = |value| {
        let mut fields = args.clone();
        fields[index] = value;
        Space::Ctor(name.clone(), fields, kind)
    };
    Some(
        unacknowledged(slot, rest, required)
            .into_iter()
            .map(|candidate| Candidate {
                space: enclosing(candidate.space),
                earlier_alternatives: candidate
                    .earlier_alternatives
                    .into_iter()
                    .map(enclosing)
                    .collect(),
            })
            .collect(),
    )
}

fn restrict_missing(path: &[Slot], required: &Required) -> Space {
    let leaf = match required {
        Required::Failure => Space::ctor(names::ERROR.to_owned(), vec![Space::Any]),
        Required::NamedCases(cases) => Space::Or(
            cases
                .iter()
                .map(|(case, arity)| Space::ctor(case.clone(), vec![Space::Any; *arity]))
                .collect(),
        ),
    };
    path.iter().rev().fold(leaf, |child, step| {
        let mut fields = vec![Space::Any; step.arity];
        fields[step.field] = child;
        Space::ctor(step.constructor.clone(), fields)
    })
}

fn align_slot(name: &str, args: &[Space], step: &Slot) -> Option<(String, Vec<Space>, usize)> {
    if name == step.constructor {
        return Some((name.to_owned(), args.to_vec(), step.field));
    }
    let field = row_fields(&step.constructor)?.split(',').nth(step.field)?;
    let own = row_fields(name)?;
    if let Some(index) = own.split(',').position(|name| name == field) {
        return Some((name.to_owned(), args.to_vec(), index));
    }
    if !name.starts_with(OPEN_ROW) {
        return None;
    }
    let mut fields: Vec<_> = own
        .split(',')
        .filter(|name| !name.is_empty())
        .chain([field])
        .collect();
    fields.sort_unstable();
    let index = fields.binary_search(&field).ok()?;
    let target = format!("{OPEN_ROW}{}", fields.join(","));
    let projected = project_open_row(name, args, &target)?;
    Some((target, projected, index))
}

fn row_fields(name: &str) -> Option<&str> {
    name.strip_prefix(OPEN_ROW)
        .or_else(|| name.strip_prefix(ROW))
}

#[cfg(test)]
mod tests {
    use crate::testutil::{bad_with, ok};

    #[test]
    fn wildcards_may_cover_only_values_left_by_explicit_failure_arms() {
        let error = crate::ty::names::ERROR;
        let field = if error == "Error" { "message" } else { "error" };
        let prefix = "type LoadError = NotFound | Corrupt\n";
        for arms in [
            format!("Success {{ value }} => value\n_ => 0"),
            format!("Success {{ value }} => value\n{error} => 0"),
            format!("Success {{ value }} => value\n{error} {{ {field}: NotFound }} => 1\n{error} {{ {field}: _ }} => 0"),
        ] {
            let source =
                format!("{prefix}fn read(r: Result<int, LoadError>) = match r {{ {arms} }}\n");
            bad_with(&source, "without explicitly handling it");
        }
        ok(&format!(
            "{prefix}fn read(r: Result<int, LoadError>) = match r {{ {error} {{ {field}: _ }} => 0\n_ => 1 }}\n"
        ));
        ok(&format!("{prefix}fn read(r: Result<int, LoadError>) = match r {{ {error} {{ {field}: _ }} | _ => 0 }}\n"));
        ok(&format!("{prefix}fn read(r: Result<int, LoadError>) = match r {{ {error} {{ {field}: NotFound }} => 0\n{error} {{ {field}: Corrupt }} => 1\n_ => 2 }}\n"));
    }

    #[test]
    fn open_structures_and_enclosing_cases_cannot_hide_nested_failures() {
        let success = "Success { value }";
        let diagnosis = "without explicitly handling it";
        bad_with(&format!("type Wrapper = Boxed {{ item: Result<int, string> }}\nfn read(r: Wrapper) = match r {{ Boxed {{ item: {success} }} => value\n_ => 0 }}\n"), diagnosis);
        bad_with(&format!("type Wrapper = {{ item: Result<int, string>, live: bool }}\nfn read(r: Wrapper) = match r {{ {{ item: {success}, live: true }} => value\n{{ live: false, .. }} => 1\n_ => 0 }}\n"), diagnosis);
        bad_with(&format!("fn read(r: List<Result<int, string>>) = match r {{ [{success}] => value\n[head, ...tail] => 1\n[] => 0 }}\n"), diagnosis);
    }
}
