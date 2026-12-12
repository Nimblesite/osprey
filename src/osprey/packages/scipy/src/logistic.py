# osprey: flavor=python
# Adapted Cephes/xsf numerical code; Osprey changes and required terms: ../NOTICE.md.
# osprey: namespace=scipy
# osprey: module=Logistic
"""scipy.special's logit and log_expit, the xsf log_exp.h formulas.

logit uses the two-sided log1p form near 0.5 for accuracy; log_expit is
x - log1p(exp(x)) below zero and -log1p(exp(-x)) above. Poles and edges
reproduce scipy: logit(1)=inf, logit outside (0,1) is NaN. expit itself is
mathematics and lives in Sigmoid.lean. Values match scipy to ~1e-16 relative.
Implements [PORT-TEST-ORACLE].
"""
from scipy.Support import pos_inf, neg_inf, exp_s, log_s, log1p

__all__ = ["logit", "log_expit"]


def logit(x: float) -> float:
    """scipy.special.logit(x): ln(x/(1-x)), the two-sided log1p form near 0.5.

    # Examples
    ```osprey
    def show():
        print(f"{logit(0.5)} {logit(0.25)} {logit(1.0)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    0.0 -1.0986122886681098 inf
    ```
    """
    if x < 0.3 or x > 0.65:
        if x == 1.0:
            return pos_inf()
        else:
            return log_s(x / (1.0 - x))
    else:
        s = 2.0 * (x - 0.5)
        return log1p(s) - log1p(0.0 - s)


def log_expit(x: float) -> float:
    """scipy.special.log_expit(x): ln(expit(x)), the xsf log_exp.h formula.

    # Examples
    ```osprey
    def show():
        print(f"{log_expit(0.0)} {log_expit(-10.0)} {log_expit(10.0)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    -0.6931471805599453 -10.000045398899218 -4.5398899216864653e-05
    ```
    """
    if x < 0.0:
        return x - log1p(exp_s(x))
    else:
        return 0.0 - log1p(exp_s(0.0 - x))
