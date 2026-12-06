//! Type/effect-name rewriting and alias expansion.

use crate::collect_support::Diagnostics;
use crate::contribution::Contribution;
use crate::model::{DeclKind, ProjectGraph, SymbolKey};
use crate::resolve::{AliasInfo, Context, Locals, Resolver};
use osprey_ast::{EffectRef, Stmt, TypeExpr};
use std::collections::BTreeMap;

impl Resolver<'_> {
    pub(crate) fn rewrite_type(
        &mut self,
        ty: &mut TypeExpr,
        context: &Context,
        locals: &mut Locals,
    ) {
        each_direct_child(ty, |child| self.rewrite_type(child, context, locals));
        if ty.name.is_empty() || locals.types.contains(&ty.name) {
            return;
        }
        let Some(key) = self.resolve_type_key(&ty.name, context, ty.position) else {
            return;
        };
        let Some(declaration) = self.graph.declarations.get(&key) else {
            return;
        };
        if declaration.kind != DeclKind::Type {
            self.error(
                context.source,
                ty.position,
                format!("`{}` does not name a type", key.source_name()),
            );
            return;
        }
        let alias = self.aliases.get(&key).cloned();
        if let Some(alias) = alias {
            if !alias.opaque || self.transparent {
                self.expand_alias(ty, &key, &alias, context);
                return;
            }
            // An opaque alias keeps its name everywhere, its owner included:
            // the checker reads through it where the representation is visible.
            if let Some(message) = self.alias_problem(ty, &key, &alias) {
                self.error(context.source, ty.position, message);
                return;
            }
        }
        ty.name = self.link_name(&key, false);
    }

    pub(crate) fn rewrite_effect_refs(
        &mut self,
        effects: &mut [EffectRef],
        context: &Context,
        locals: &mut Locals,
    ) {
        for effect in effects {
            for argument in &mut effect.type_args {
                self.rewrite_type(argument, context, locals);
            }
            let original = effect.name.clone();
            let key = if original.contains("::") {
                let path = original.split("::").map(str::to_string).collect::<Vec<_>>();
                self.resolve_path(&path, context, effect.position)
            } else {
                self.resolve_bare(&original, context, effect.position)
            };
            if let Some(key) = key {
                if self
                    .graph
                    .declarations
                    .get(&key)
                    .is_some_and(|declaration| declaration.kind == DeclKind::Effect)
                {
                    effect.name = self.link_name(&key, false);
                } else {
                    self.error(
                        context.source,
                        effect.position,
                        format!("`{}` does not name an effect", key.source_name()),
                    );
                }
            }
        }
    }

    pub(crate) fn rewrite_type_text(
        &mut self,
        text: &str,
        context: &Context,
        locals: &mut Locals,
    ) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut output = String::with_capacity(text.len());
        let mut idx = 0;
        while let Some(&ch) = chars.get(idx) {
            if is_type_ident_char(ch) {
                let start = idx;
                while chars.get(idx).is_some_and(|&c| is_type_ident_char(c)) {
                    idx += 1;
                }
                let token: String = chars.get(start..idx).unwrap_or_default().iter().collect();
                if chars.get(idx) == Some(&'<') {
                    if let Some((args, next_idx)) = split_angle_args(&chars, idx) {
                        output.push_str(
                            &self.rewrite_generic_type_token(&token, &args, context, locals),
                        );
                        idx = next_idx;
                        continue;
                    }
                }
                output.push_str(&self.rewrite_type_token(&token, context, locals));
            } else {
                output.push(ch);
                idx += 1;
            }
        }
        output
    }

    fn rewrite_generic_type_token(
        &mut self,
        token: &str,
        arg_texts: &[String],
        context: &Context,
        locals: &mut Locals,
    ) -> String {
        let mut ty = TypeExpr::named(token);
        ty.generic_params = arg_texts
            .iter()
            .map(|arg| parse_type_expr_text(arg.trim()))
            .collect();
        self.rewrite_type(&mut ty, context, locals);
        render_type(&ty)
    }

    fn rewrite_type_token(
        &mut self,
        token: &str,
        context: &Context,
        locals: &mut Locals,
    ) -> String {
        if token
            .chars()
            .next()
            .is_none_or(|first| first.is_ascii_digit())
        {
            return token.to_string();
        }
        let mut ty = TypeExpr::named(token);
        self.rewrite_type(&mut ty, context, locals);
        render_type(&ty)
    }

    fn resolve_type_key(
        &mut self,
        name: &str,
        context: &Context,
        position: Option<osprey_ast::Position>,
    ) -> Option<SymbolKey> {
        if name.contains("::") {
            let path = name.split("::").map(str::to_string).collect::<Vec<_>>();
            self.resolve_path(&path, context, position)
        } else {
            self.resolve_bare(name, context, position)
        }
    }

    /// Expands an alias and rejects a repeated alias on the active path.
    /// Implements the type-alias half of [MODULES-CYCLES].
    fn expand_alias(
        &mut self,
        target: &mut TypeExpr,
        key: &SymbolKey,
        alias: &AliasInfo,
        use_context: &Context,
    ) {
        if !self.begin_alias_expansion(target, key, alias, use_context) {
            return;
        }
        let mut representation = self.alias_representation(target, key, alias);
        // [TYPE-ANNOTATION-REDUNDANT]: expansion must retain the use site's
        // source identity, including the marker for compiler-inserted contracts.
        representation.position = target.position;
        let _ = self.alias_active.remove(key);
        *target = representation;
    }

    fn begin_alias_expansion(
        &mut self,
        target: &TypeExpr,
        key: &SymbolKey,
        alias: &AliasInfo,
        context: &Context,
    ) -> bool {
        if let Some(message) = self.alias_problem(target, key, alias) {
            self.error(context.source, target.position, message);
            return false;
        }
        self.alias_active.insert(key.clone())
    }

    fn alias_problem(
        &self,
        target: &TypeExpr,
        key: &SymbolKey,
        alias: &AliasInfo,
    ) -> Option<String> {
        let name = key.source_name();
        if self.alias_active.contains(key) {
            return Some(format!("type alias cycle involving `{name}`"));
        }
        let expected = alias.type_params.len();
        let actual = target.generic_params.len();
        (expected != actual).then(|| {
            format!("type alias `{name}` expects {expected} type argument(s), found {actual}")
        })
    }

    fn alias_representation(
        &mut self,
        target: &TypeExpr,
        key: &SymbolKey,
        alias: &AliasInfo,
    ) -> TypeExpr {
        let substitutions = alias
            .type_params
            .iter()
            .cloned()
            .zip(target.generic_params.iter().cloned())
            .collect::<BTreeMap<_, _>>();
        let mut representation = alias.value.clone();
        substitute(&mut representation, &substitutions);
        let context = Context {
            contribution: alias.contribution,
            source: alias.source,
            namespace: key.namespace.clone(),
            module: alias.owner.clone(),
        };
        self.rewrite_type(&mut representation, &context, &mut Locals::default());
        representation
    }
}

/// Visit every type nested directly inside `ty` — generic arguments, an array
/// element, parameters and a result — in source order.
fn each_direct_child(ty: &mut TypeExpr, mut visit: impl FnMut(&mut TypeExpr)) {
    for parameter in &mut ty.generic_params {
        visit(parameter);
    }
    if let Some(element) = &mut ty.array_element {
        visit(element);
    }
    for parameter in &mut ty.parameter_types {
        visit(parameter);
    }
    if let Some(result) = &mut ty.return_type {
        visit(result);
    }
}

fn substitute(ty: &mut TypeExpr, substitutions: &BTreeMap<String, TypeExpr>) {
    if let Some(replacement) = substitutions.get(&ty.name) {
        *ty = replacement.clone();
        return;
    }
    each_direct_child(ty, |child| substitute(child, substitutions));
}

/// Render a comma-separated list of types — the shared shape of a function
/// type's parameter list and a generic type's argument list.
fn render_joined(types: &[TypeExpr]) -> String {
    types.iter().map(render_type).collect::<Vec<_>>().join(", ")
}

fn render_type(ty: &TypeExpr) -> String {
    if ty.is_array {
        return ty.array_element.as_deref().map_or_else(
            || "[]".to_string(),
            |element| format!("[{}]", render_type(element)),
        );
    }
    if ty.is_function {
        let parameters = render_joined(&ty.parameter_types);
        let result = ty
            .return_type
            .as_deref()
            .map_or_else(|| "unit".to_string(), render_type);
        return format!("fn({parameters}) -> {result}");
    }
    if ty.generic_params.is_empty() {
        ty.name.clone()
    } else {
        let parameters = render_joined(&ty.generic_params);
        format!("{}<{parameters}>", ty.name)
    }
}

pub(crate) fn collect_aliases(
    contributions: &[Contribution],
    graph: &ProjectGraph,
) -> BTreeMap<SymbolKey, AliasInfo> {
    let mut aliases = BTreeMap::new();
    for (index, contribution) in contributions.iter().enumerate() {
        collect_alias_statements(
            &contribution.statements,
            contribution.namespace.label(),
            &[],
            contribution.source,
            index,
            graph,
            &mut aliases,
        );
    }
    aliases
}

fn collect_alias_statements(
    statements: &[Stmt],
    namespace: &str,
    module: &[String],
    source: usize,
    contribution: usize,
    graph: &ProjectGraph,
    aliases: &mut BTreeMap<SymbolKey, AliasInfo>,
) {
    for statement in statements {
        match statement {
            Stmt::Type {
                name,
                type_params,
                alias: Some(value),
                ..
            } => {
                let mut path = module.to_vec();
                path.push(name.clone());
                let key = SymbolKey::new(namespace, path);
                let opaque = graph
                    .declarations
                    .get(&key)
                    .is_some_and(|declaration| declaration.opaque);
                drop(
                    aliases.insert(
                        key,
                        AliasInfo {
                            type_params: type_params
                                .iter()
                                .map(|parameter| parameter.name.clone())
                                .collect(),
                            value: value.clone(),
                            opaque,
                            owner: module.to_vec(),
                            source,
                            contribution,
                        },
                    ),
                );
            }
            Stmt::Module { path, body, .. } => {
                let mut nested = module.to_vec();
                nested.extend_from_slice(&path.segments);
                let declarations = body
                    .iter()
                    .map(|item| item.declaration.as_ref().clone())
                    .collect::<Vec<_>>();
                collect_alias_statements(
                    &declarations,
                    namespace,
                    &nested,
                    source,
                    contribution,
                    graph,
                    aliases,
                );
            }
            _ => {}
        }
    }
}

fn is_type_ident_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == ':'
}

fn split_angle_args(chars: &[char], open_idx: usize) -> Option<(Vec<String>, usize)> {
    let mut depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut args = Vec::new();
    let mut start = open_idx + 1;
    let mut idx = open_idx;
    while let Some(&ch) = chars.get(idx) {
        match ch {
            '<' => depth += 1,
            // The `>` of a function type's `->` closes nothing.
            '>' if idx > 0 && chars.get(idx - 1) == Some(&'-') => {}
            '>' => {
                depth = depth.saturating_sub(1);
                if depth == 0 && paren_depth == 0 {
                    args.push(chars.get(start..idx).unwrap_or_default().iter().collect());
                    return Some((args, idx + 1));
                }
            }
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            ',' if depth == 1 && paren_depth == 0 => {
                args.push(chars.get(start..idx).unwrap_or_default().iter().collect());
                start = idx + 1;
            }
            _ => {}
        }
        idx += 1;
    }
    None
}

fn parse_type_expr_text(text: &str) -> TypeExpr {
    let trimmed = text.trim();
    if let Some(function) = parse_function_type_text(trimmed) {
        return function;
    }
    if let Some(open) = trimmed.find('<') {
        let chars: Vec<char> = trimmed.chars().collect();
        if let Some(open_char) = chars.iter().position(|&c| c == '<') {
            if let Some((args, end)) = split_angle_args(&chars, open_char) {
                if end == chars.len() {
                    let mut ty = TypeExpr::named(trimmed.get(..open).unwrap_or(trimmed).trim());
                    ty.generic_params = args.iter().map(|a| parse_type_expr_text(a)).collect();
                    return ty;
                }
            }
        }
    }
    TypeExpr::named(trimmed)
}

/// `fn(P, …) -> R` as a function type, so its parameter and result types
/// are rewritten too. A trailing effect row is left to the plain-name path.
fn parse_function_type_text(text: &str) -> Option<TypeExpr> {
    let chars: Vec<char> = text.strip_prefix("fn(")?.chars().collect();
    let (mut depth, mut start, mut params) = (0_usize, 0, Vec::new());
    let mut close = None;
    for (idx, &ch) in chars.iter().enumerate() {
        match ch {
            '(' | '<' => depth += 1,
            '>' if idx > 0 && chars.get(idx - 1) == Some(&'-') => {}
            ')' if depth == 0 => {
                close = Some(idx);
                break;
            }
            ')' | '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                params.push(chars.get(start..idx)?.iter().collect::<String>());
                start = idx + 1;
            }
            _ => {}
        }
    }
    let close = close?;
    let last: String = chars.get(start..close)?.iter().collect();
    if !last.trim().is_empty() {
        params.push(last);
    }
    let rest: String = chars.get(close + 1..)?.iter().collect();
    let result = rest.trim().strip_prefix("->")?.trim();
    if result.contains('!') {
        return None;
    }
    let mut ty = TypeExpr::named("fn");
    ty.is_function = true;
    ty.parameter_types = params
        .iter()
        .map(|param| parse_type_expr_text(param))
        .collect();
    ty.return_type = Some(Box::new(parse_type_expr_text(result)));
    Some(ty)
}
