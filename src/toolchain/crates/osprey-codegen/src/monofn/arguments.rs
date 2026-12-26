//! What a call hands to an instantiation: each argument in the representation and at
//! the type its parameter has there.

use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::Value;

/// Each argument as a value of its parameter's type, which this call settles: an
/// `Error` alone knows nothing of a success, so its empty slot is not of the type a
/// self-call puts there, and the body would not know its failure ([ERR-PAYLOAD]).
pub(super) fn at_declared(cg: &mut Codegen, name: &str, values: Vec<Value>) -> Result<Vec<Value>> {
    let types = cg.prog.param_types(name).unwrap_or(&[]).to_vec();
    let place = |(index, value)| {
        let ty = types.get(index);
        let mut value = crate::result::relaid_placeholder(cg, value, ty)?;
        let known = ty.filter(|ty| !matches!(ty, osprey_types::Type::Var(_)));
        value.inferred_type = value.inferred_type.or_else(|| known.cloned());
        Ok(value)
    };
    values.into_iter().enumerate().map(place).collect()
}

/// A function that owns a parameter keeps what it is given, so a list literal
/// reaches it in the runtime layout, as it does any emitted function
/// [`crate::listlit::escaping`].
pub(super) fn kept_values(cg: &mut Codegen, name: &str, values: Vec<Value>) -> Vec<Value> {
    if !crate::arc::owns_a_parameter(cg, name) {
        return values;
    }
    values
        .into_iter()
        .map(|value| crate::listlit::escaping(cg, value))
        .collect()
}
