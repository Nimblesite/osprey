# osprey: flavor=python
"""Hunt driver: transformers' cheap float warpers — temperature (with a
symbolic temperature, so 0.0 reaches the divide-by-zero policy), min_p and
epsilon — over a list mixing symbolic logits with the concrete special values
NaN, +inf, -inf, huge and subnormal."""
from testing import Check
from transformers.Math import neg_inf
from transformers.LogitsProcess import (
    EpsilonLogitsWarper, MinPLogitsWarper, TemperatureLogitsWarper, apply,
)



def read_float(fallback):
    match input():
        case Some(value=s):
            return unwrap_or(parseFloat(s), fallback)
        case None:
            return fallback


def run():
    x0 = read_float(0.0)
    x1 = read_float(0.0)
    t = toFloat32(read_float(1.0))
    logits = mapList(listConcat([x0, x1], Check.specials()), toFloat32)
    a = apply(TemperatureLogitsWarper(t), [], logits)
    c = apply(MinPLogitsWarper(0.1, neg_inf(), 1), [], logits)
    e = apply(EpsilonLogitsWarper(0.1, neg_inf(), 1), [], logits)
    return print(len(a) + len(c) + len(e))


def main():
    match attempt(run):
        case Success(_):
            pass
        case Failure(_):
            pass
