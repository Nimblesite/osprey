//! Scalar branches and kernel-local arithmetic recovery [ARITH-DEVICE-RECOVERY].

use super::dialect::{bool_arms, elvis_fallback, gpu_get};
use super::emit::{Emitted, Emitter, Local};
use super::Ty;
use osprey_ast::{Expr, MatchArm, Pattern};

type Arm = (Vec<String>, Ty, String);

struct TryArms<'a> {
    ok_bind: Option<String>,
    ok_body: &'a Expr,
    err_bind: Option<String>,
    err_body: &'a Expr,
}

impl Emitter<'_> {
    pub(super) fn matching(&mut self, value: &Expr, arms: &[MatchArm]) -> Emitted {
        if let Some(fallback) = elvis_fallback(arms) {
            if let Some((buffer, index)) = gpu_get(value) {
                return self.gather(buffer, index, fallback);
            }
            if let Some(body) = try_body(value) {
                return self.recover_arithmetic(body, fallback);
            }
        }
        if let Some(body) = try_body(value)
            && let Some(parsed) = try_result_arms(arms)
        {
            return self.match_try_result(body, &parsed);
        }
        if let Some(fault_var) = self.arith_kind_scrutinee(value) {
            return self.match_arith_kind(&fault_var, arms);
        }
        let Some((then, otherwise)) = bool_arms(arms) else {
            return Err("this match has no device form; use boolean arms or consume a checked result with `?:`".into());
        };
        let (ty, condition) = self.expression(value)?;
        if ty != Ty::Bool {
            return Err(format!(
                "a match over a {} scrutinee with boolean arms",
                ty.name()
            ));
        }
        self.branch(&condition, then, otherwise)
    }

    pub(super) fn branch(&mut self, condition: &str, then: &Expr, otherwise: &Expr) -> Emitted {
        let then = self.nested(|emitter| emitter.expression(then))?;
        let otherwise = self.nested(|emitter| emitter.expression(otherwise))?;
        let (ty, result) = self.arm_result(&then, &otherwise)?;
        self.line(format!("if ({condition}) {{"));
        self.assign_arm(&result, then);
        self.line("} else {".into());
        self.assign_arm(&result, otherwise);
        self.line("}".into());
        Ok((ty, result))
    }

    fn recover_arithmetic(&mut self, body: &Expr, fallback: &Expr) -> Emitted {
        let fault = self.temp();
        let success = self.emit_try_body(&fault, body)?;
        let failure = self.nested(|emitter| emitter.expression(fallback))?;
        let (ty, result) = self.arm_result(&success, &failure)?;
        self.emit_try_do(&fault, &result, success);
        self.line(format!("if ({fault}) {{"));
        self.assign_arm(&result, failure);
        self.line("}".into());
        Ok((ty, result))
    }

    fn match_try_result(&mut self, body: &Expr, arms: &TryArms<'_>) -> Emitted {
        let fault = self.temp();
        let tried = self.emit_try_body(&fault, body)?;
        let tried_ty = tried.1;
        let tried_val = self.temp();
        let ok = self.nested(|emitter| {
            if let Some(name) = &arms.ok_bind {
                emitter.bind(name, Local::Scalar(tried_ty, tried_val.clone()));
            }
            emitter.expression(arms.ok_body)
        })?;
        let err = self.nested(|emitter| {
            if let Some(name) = &arms.err_bind {
                emitter.bind(name, Local::ArithFault(fault.clone()));
            }
            emitter.expression(arms.err_body)
        })?;
        self.line(format!("{} {tried_val};", tried_ty.compute_spelling()));
        self.emit_try_do(&fault, &tried_val, tried);
        let (ty, result) = self.arm_result(&ok, &err)?;
        self.line(format!("if (!{fault}) {{"));
        self.assign_arm(&result, ok);
        self.line("} else {".into());
        self.assign_arm(&result, err);
        self.line("}".into());
        Ok((ty, result))
    }

    fn emit_try_body(&mut self, fault: &str, body: &Expr) -> Result<Arm, String> {
        let previous = self.local_fault.replace(fault.to_owned());
        let tried = self.nested(|emitter| emitter.expression(body));
        self.local_fault = previous;
        tried
    }

    fn emit_try_do(&mut self, fault: &str, target: &str, tried: Arm) {
        self.line(format!("ulong {fault} = 0;"));
        self.line("do {".into());
        self.line(format!("  GPU_PRIVATE ulong *fault = &{fault};"));
        self.assign_arm(target, tried);
        self.line("} while (false);".into());
    }

    fn arith_kind_scrutinee(&self, value: &Expr) -> Option<String> {
        let name = match value {
            Expr::FieldAccess { target, field } if field == "kind" => match target.as_ref() {
                Expr::Identifier(name) => name.as_str(),
                _ => return None,
            },
            Expr::Identifier(name) => name.as_str(),
            _ => return None,
        };
        match self.lookup(name) {
            Some(Local::ArithFault(fault)) => Some(fault),
            _ => None,
        }
    }

    fn match_arith_kind(&mut self, fault_var: &str, arms: &[MatchArm]) -> Emitted {
        let mut emitted = Vec::with_capacity(arms.len());
        for arm in arms {
            let code = arith_kind_pattern(&arm.pattern)?;
            let body = self.nested(|emitter| emitter.expression(&arm.body))?;
            emitted.push((code, body));
        }
        let Some((_, first)) = emitted.first() else {
            return Err("empty arithmetic fault match".into());
        };
        let ty = first.1;
        for (_, arm) in emitted.iter().skip(1) {
            if arm.1 != ty {
                return Err(format!("arms of a {} and a {}", ty.name(), arm.1.name()));
            }
        }
        let result = self.temp();
        self.line(format!("{} {result};", ty.compute_spelling()));
        let total = emitted.len();
        for (idx, (code, arm)) in emitted.into_iter().enumerate() {
            let prefix = if idx == 0 { "" } else { "} else " };
            match code {
                Some(c) if idx + 1 < total => {
                    self.line(format!("{prefix}if ({fault_var} == {c}ul) {{"));
                }
                _ => self.line(format!("{prefix}{{")),
            }
            self.assign_arm(&result, arm);
        }
        self.line("}".into());
        Ok((ty, result))
    }

    fn arm_result(&mut self, left: &Arm, right: &Arm) -> Emitted {
        let (a, b) = (left.1, right.1);
        if a != b {
            return Err(format!("arms of a {} and a {}", a.name(), b.name()));
        }
        let result = self.temp();
        self.line(format!("{} {result};", a.compute_spelling()));
        Ok((a, result))
    }

    fn assign_arm(&mut self, result: &str, (lines, _, value): Arm) {
        self.indented(lines);
        self.line(format!("  {result} = {value};"));
    }
}

enum ResultBind {
    Named(String),
    Ignored,
}

impl ResultBind {
    fn into_option(self) -> Option<String> {
        match self {
            Self::Named(name) => Some(name),
            Self::Ignored => None,
        }
    }
}

fn try_result_arms(arms: &[MatchArm]) -> Option<TryArms<'_>> {
    let [first, second] = arms else {
        return None;
    };
    let (ok, err) = match (
        result_ctor(&first.pattern, "Success"),
        result_ctor(&second.pattern, "Failure"),
    ) {
        (Some(ok_bind), Some(err_bind)) => ((ok_bind, &first.body), (err_bind, &second.body)),
        _ => match (
            result_ctor(&first.pattern, "Failure"),
            result_ctor(&second.pattern, "Success"),
        ) {
            (Some(err_bind), Some(ok_bind)) => ((ok_bind, &second.body), (err_bind, &first.body)),
            _ => return None,
        },
    };
    Some(TryArms {
        ok_bind: ok.0.into_option(),
        ok_body: ok.1,
        err_bind: err.0.into_option(),
        err_body: err.1,
    })
}

fn result_ctor(pattern: &Pattern, expected: &str) -> Option<ResultBind> {
    let Pattern::Constructor {
        name,
        fields,
        sub_patterns,
    } = pattern
    else {
        return None;
    };
    if name != expected {
        return None;
    }
    let from_opt =
        |opt: Option<&String>| opt.cloned().map_or(ResultBind::Ignored, ResultBind::Named);
    if sub_patterns.is_empty() {
        return Some(from_opt(fields.first()));
    }
    match sub_patterns.as_slice() {
        [Pattern::Wildcard] => Some(ResultBind::Ignored),
        [Pattern::Binding(bind)] => Some(ResultBind::Named(bind.clone())),
        [Pattern::Constructor {
            name,
            fields,
            sub_patterns,
        }] if name == osprey_types::names::ARITH_FAULT => {
            if sub_patterns.is_empty() {
                Some(from_opt(fields.first()))
            } else if let [Pattern::Binding(bind)] = sub_patterns.as_slice() {
                Some(ResultBind::Named(bind.clone()))
            } else {
                Some(ResultBind::Ignored)
            }
        }
        _ => None,
    }
}

fn arith_kind_pattern(pattern: &Pattern) -> Result<Option<u64>, String> {
    let name = match pattern {
        Pattern::Constructor { name, .. } | Pattern::Binding(name) => Some(name.as_str()),
        Pattern::Wildcard => None,
        _ => return Err("this ArithKind pattern has no device form".into()),
    };
    match name {
        Some(osprey_types::names::ARITH_OVERFLOW) => Ok(Some(1)),
        Some(osprey_types::names::ARITH_DIVIDE_BY_ZERO) => Ok(Some(2)),
        Some(osprey_types::names::ARITH_REMAINDER_BY_ZERO) => Ok(Some(3)),
        Some(other) if matches!(pattern, Pattern::Constructor { .. }) => {
            Err(format!("`{other}` is not an ArithKind case on device"))
        }
        _ => Ok(None),
    }
}

fn try_body(value: &Expr) -> Option<&Expr> {
    let Expr::Handler {
        stage,
        effect,
        arms,
        return_clause,
        finally: None,
        body,
        ..
    } = value
    else {
        return None;
    };
    osprey_ast::is_sealed_arith_try(*stage, effect, arms, return_clause.as_deref()).then_some(body)
}
