//! Unbounded string growth and declarations exposing private heap operations [MEM-LINT-SELECTION].
use crate::TypeWarning;
use osprey_ast::{walk_program, AstVisitor, Program, Stmt};

/// A memory-safety lint and the runtimes in which its operation retains memory.
#[derive(Debug)]
pub(crate) struct MemoryLint {
    /// Stable lint identifier for diagnostics and manifest overrides.
    pub rule: &'static str,
    /// Memory strategies affected by this operation.
    pub strategies: &'static [&'static str],
    hooks: &'static [&'static str],
    risk: &'static str,
}

const GROWTH: MemoryLint = MemoryLint {
    rule: "memory-unbounded-growth",
    strategies: &["gc", "arc", "ownership"],
    hooks: &[],
    risk: "retains a longer string on every recursive call",
};

/// Each row describes the actual implementations in the runtime archives.
pub(crate) const MEMORY_SAFETY_LINTS: &[MemoryLint] = &[
    GROWTH,
    MemoryLint {
        rule: "memory-gc-scanned-root",
        strategies: &["gc"],
        hooks: &["osp_mem_scanned_alloc", "osp_mem_scanned_realloc"],
        risk: "can keep objects reachable through a scanned block until that block is explicitly freed",
    },
    MemoryLint {
        rule: "memory-manual-unique-release",
        strategies: &["arc"],
        hooks: &["osp_release_unique"],
        risk: "can free an allocation while a live reference still uses it",
    },
    MemoryLint {
        rule: "memory-permanent-root",
        strategies: &["gc", "arc", "ownership"],
        hooks: &["osp_mem_immortal"],
        risk: "can keep a managed allocation alive until the process exits",
    },
    MemoryLint {
        rule: "memory-manual-retain",
        strategies: &["arc", "ownership"],
        hooks: &["osp_retain", "osp_retain_body"],
        risk: "can add a reference or transfer ownership outside the compiler's accounting",
    },
    MemoryLint {
        rule: "memory-manual-share",
        strategies: &["ownership"],
        hooks: &["osp_ownership_share"],
        risk: "can keep an ordinary allocation permanently when used as a shared handle",
    },
];

struct Scan<'a> {
    strategy: &'a str,
    findings: Vec<TypeWarning>,
}

impl AstVisitor for Scan<'_> {
    fn statement(&mut self, stmt: &Stmt) {
        let Some((lint, message)) = finding(stmt) else {
            return;
        };
        if lint.strategies.contains(&self.strategy) {
            self.findings.push(TypeWarning {
                rule: lint.rule,
                message: format!("{message} [memory-safety, {}]", lint.strategies.join(", ")),
                position: osprey_ast::stmt_meta::statement_position(stmt),
            });
        }
    }
}

fn finding(stmt: &Stmt) -> Option<(&'static MemoryLint, String)> {
    match stmt {
        Stmt::Extern { name, .. } => {
            let lint = MEMORY_SAFETY_LINTS
                .iter()
                .find(|lint| lint.hooks.contains(&name.as_str()))?;
            Some((lint, format!("Calling the declared runtime hook `{name}` {}. Remove the extern and let the compiler manage the value.", lint.risk)))
        }
        Stmt::Function {
            name,
            parameters,
            body,
            ..
        } => {
            let argument = growing_argument(name, parameters, body)?;
            Some((&GROWTH, format!("The function `{name}` {} in `{argument}`. Add a stopping condition or bound the retained text.", GROWTH.risk)))
        }
        _ => None,
    }
}

/// Report source-level retention risks enabled for this compilation.
#[must_use]
pub fn memory_safety_warnings(program: &Program, strategy: &str) -> Vec<TypeWarning> {
    let mut scan = Scan {
        strategy,
        findings: Vec::new(),
    };
    walk_program(program, &mut scan);
    scan.findings
}

/// A direct self-call which unconditionally carries a longer string into its
/// next activation. A conditional, returned closure, or shadowing parameter
/// must not be mistaken for unconditional recursion. [MEM-LINT-GROWTH]
fn growing_argument<'a>(
    name: &str,
    parameters: &'a [osprey_ast::Parameter],
    body: &osprey_ast::Expr,
) -> Option<&'a str> {
    use osprey_ast::Expr;
    let mut tail = body;
    while let Expr::Block {
        statements,
        value: Some(value),
        ..
    } = tail
    {
        if !statements.is_empty() {
            return None;
        }
        tail = value;
    }
    let Expr::Call {
        function,
        arguments,
        named_arguments,
    } = tail
    else {
        return None;
    };
    if !matches!(function.as_ref(), Expr::Identifier(callee) if callee == name)
        || parameters.iter().any(|p| p.name == name)
        || arguments.len() + named_arguments.len() != parameters.len()
    {
        return None;
    }
    parameters.iter().enumerate().find_map(|(index, p)| {
        let arg = arguments.get(index).or_else(|| {
            named_arguments
                .iter()
                .find(|arg| arg.name == p.name)
                .map(|arg| &arg.value)
        })?;
        let Expr::Binary {
            op, left, right, ..
        } = arg
        else {
            return None;
        };
        let grows = |a: &Expr, b: &Expr| {
            matches!(a, Expr::Identifier(s) if s == &p.name)
                && matches!(b, Expr::Str(s) if !s.is_empty())
        };
        (op == "+" && (grows(left, right) || grows(right, left))).then_some(p.name.as_str())
    })
}
