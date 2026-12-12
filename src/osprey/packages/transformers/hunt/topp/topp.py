# osprey: flavor=python
"""Hunt driver: transformers' sort-and-cumsum warpers — top_p (with a symbolic
top_p), typical and eta — over a list mixing symbolic logits with the concrete
special values NaN, +inf, -inf, huge and subnormal."""
from testing import Check
from transformers.Math import neg_inf
from transformers.LogitsProcess import (
    EtaLogitsWarper, TopPLogitsWarper, TypicalLogitsWarper, apply,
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
    p = toFloat32(read_float(0.9))
    logits = mapList(listConcat([x0, x1], Check.specials()), toFloat32)
    b = apply(TopPLogitsWarper(p, neg_inf(), 1), [], logits)
    d = apply(TypicalLogitsWarper(0.9, neg_inf(), 1), [], logits)
    f = apply(EtaLogitsWarper(0.1, neg_inf(), 1), [], logits)
    return print(len(b) + len(d) + len(f))


def main():
    match attempt(run):
        case Success(_):
            pass
        case Failure(_):
            pass
