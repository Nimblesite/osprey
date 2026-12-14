//! Guarded effects ([VERIFY-EFFECTS-ANYWHERE]): a checker may tag an effect
//! of the module it erased with the discipline every handler of that effect
//! must be checked by. A handler in a module checked by anything else is
//! refused here, where the handled effect resolves to its declaration. The
//! tag is compared, never read: no discipline is known by name.

use crate::collect_support::Diagnostics as _;
use crate::discipline::HM;
use crate::resolve::{Context, Locals, Resolver};
use osprey_ast::Position;
use osprey_syntax::Flavor;

impl Resolver<'_> {
    /// Refuse a handler of `effect` when the effect is guarded by a
    /// discipline other than the one that checked the handler's module.
    pub(crate) fn guard_handler(
        &mut self,
        effect: &str,
        context: &Context,
        locals: &Locals,
        position: Option<Position>,
    ) {
        let base = osprey_ast::effect_name::base(effect);
        if locals.values.contains(base) {
            return;
        }
        let Some(required) = self.required_discipline(base, context) else {
            return;
        };
        let here = self.sources.get(context.source);
        let current = here
            .and_then(|source| source.discipline.as_deref())
            .unwrap_or(HM);
        if current == required {
            return;
        }
        let marker = match here.map(|source| source.flavor) {
            Some(Flavor::Python) => "#",
            _ => "//",
        };
        self.error(
            context.source,
            position,
            refusal(base, current, &required, marker),
        );
    }

    /// The discipline the declaration `effect` resolves to is guarded by.
    fn required_discipline(&mut self, effect: &str, context: &Context) -> Option<String> {
        let key = self.resolve_value_key(effect, context)?;
        let declared = self.graph.declarations.get(&key)?.source;
        let checked = self.sources.get(declared)?.discipline.as_ref()?;
        checked
            .effect_disciplines
            .get(&key.path.join("::"))
            .cloned()
    }
}

fn refusal(effect: &str, current: &str, required: &str, marker: &str) -> String {
    format!(
        "Cannot install a handler for effect '{effect}' in an '{current}' module because \
         '{effect}' requires discipline '{required}'. Add '{marker} osprey: types={required}' \
         to this module or move the handler into a '{required}' module."
    )
}
