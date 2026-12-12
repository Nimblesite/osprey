# osprey: flavor=python
# osprey: namespace=scipy
# osprey: module=Special
"""scipy.special's scalar functions under one module.

The algorithms live in Gamma, Zeta, Beta, Combinatorics, Logistic, Sigmoid,
Information and Boxcox. This facade exports their original callable values, preserving
signatures and call-time effects. Implements [PORT-TEST-ORACLE], [MODULES-INIT].
"""
from scipy import Boxcox, Beta, Combinatorics, Gamma, Information, Logistic, Sigmoid, Zeta

__all__ = ["gamma", "gammaln", "loggamma", "digamma", "polygamma", "rgamma",
           "psi", "zeta", "zeta_q", "zetac", "beta", "betaln", "lbeta",
           "factorial", "factorial_exact", "comb", "comb_exact", "perm",
           "perm_exact", "binom", "poch", "expit", "logit", "log_expit",
           "xlogy", "xlog1py", "entr", "rel_entr", "kl_div", "huber",
           "pseudo_huber", "logsumexp", "logsumexp_b", "softmax",
           "log_softmax", "boxcox", "inv_boxcox"]

gamma = Gamma.gamma
"""scipy.special.gamma(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.gamma(5.0)} {Special.gamma(0.5)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
24.0 1.7724538509055159
```
"""
gammaln = Gamma.gammaln
"""scipy.special.gammaln(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.gammaln(5.0)} {Special.gammaln(0.5)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
3.1780538303479458 0.5723649429247
```
"""
loggamma = Gamma.loggamma
"""scipy.special.loggamma(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.loggamma(5.0)} {Special.loggamma(-1.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
3.1780538303479458 nan
```
"""
digamma = Gamma.digamma
"""scipy.special.digamma(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.digamma(1.0)} {Special.digamma(0.5)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
-0.5772156649015329 -1.9635100260214235
```
"""
polygamma = Gamma.polygamma
"""scipy.special.polygamma(n, x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.polygamma(0, 1.0)} {Special.polygamma(1, 1.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
-0.5772156649015329 1.6449340668482264
```
"""
rgamma = Gamma.rgamma
"""scipy.special.rgamma(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.rgamma(5.0)} {Special.rgamma(0.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
0.041666666666666664 0.0
```
"""
psi = Gamma.psi
"""scipy.special.psi(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.psi(1.0)} {Special.psi(0.5)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
-0.5772156649015329 -1.9635100260214235
```
"""
zeta = Zeta.zeta
"""scipy.special.zeta(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.zeta(2.0)} {Special.zeta(-1.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
1.6449340668482264 nan
```
"""
zeta_q = Zeta.zeta_q
"""scipy.special.zeta_q(x, q).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.zeta_q(2.0, 1.0)} {Special.zeta_q(2.0, 2.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
1.6449340668482264 0.6449340668482265
```
"""
zetac = Zeta.zetac
"""scipy.special.zetac(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.zetac(2.0)} {Special.zetac(3.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
0.6449340668482264 0.2020569031595943
```
"""
beta = Beta.beta
"""scipy.special.beta(a, b).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.beta(2.0, 3.0)} {Special.beta(0.5, 0.5)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
0.08333333333333333 3.1415926535897927
```
"""
betaln = Beta.betaln
"""scipy.special.betaln(a, b).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.betaln(5.0, 2.0)} {Special.betaln(0.5, 0.5)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
-3.4011973816621555 1.1447298858494
```
"""
lbeta = Beta.lbeta
"""scipy.special.lbeta(a, b).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.lbeta(2.0, 3.0)} {Special.lbeta(0.5, 0.5)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
-2.4849066497880004 1.1447298858494
```
"""
factorial = Combinatorics.factorial
"""scipy.special.factorial(n).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.factorial(5.0)} {Special.factorial(0.5)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
120.0 0.8862269254527579
```
"""
factorial_exact = Combinatorics.factorial_exact
"""scipy.special.factorial_exact(n).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.factorial_exact(5)} {Special.factorial_exact(0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
120 1
```
"""
comb = Combinatorics.comb
"""scipy.special.comb(N, k).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.comb(5.0, 2.0)} {Special.comb(5.0, 7.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
10.0 0.0
```
"""
comb_exact = Combinatorics.comb_exact
"""scipy.special.comb_exact(N, k).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.comb_exact(5, 2)} {Special.comb_exact(5, 7)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
10 0
```
"""
perm = Combinatorics.perm
"""scipy.special.perm(N, k).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.perm(5.0, 2.0)} {Special.perm(2.0, 3.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
20.0 0.0
```
"""
perm_exact = Combinatorics.perm_exact
"""scipy.special.perm_exact(N, k).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.perm_exact(5, 2)} {Special.perm_exact(5, 6)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
20 0
```
"""
binom = Combinatorics.binom
"""scipy.special.binom(n, k).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.binom(5.0, 2.0)} {Special.binom(0.5, 2.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
10.0 -0.125
```
"""
poch = Combinatorics.poch
"""scipy.special.poch(a, m).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.poch(2.0, 3.0)} {Special.poch(5.0, 0.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
24.0 1.0
```
"""
expit = Sigmoid.expit
"""scipy.special.expit(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.expit(0.0)} {Special.expit(2.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
0.5 0.8807970779778823
```
"""
logit = Logistic.logit
"""scipy.special.logit(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.logit(0.5)} {Special.logit(0.25)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
0.0 -1.0986122886681098
```
"""
log_expit = Logistic.log_expit
"""scipy.special.log_expit(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.log_expit(0.0)} {Special.log_expit(-10.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
-0.6931471805599453 -10.000045398899218
```
"""
xlogy = Information.xlogy
"""scipy.special.xlogy(x, y).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.xlogy(2.0, 3.0)} {Special.xlogy(0.0, 0.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
2.1972245773362196 0.0
```
"""
xlog1py = Information.xlog1py
"""scipy.special.xlog1py(x, y).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.xlog1py(2.0, 0.5)} {Special.xlog1py(0.0, -1.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
0.8109302162163288 0.0
```
"""
entr = Information.entr
"""scipy.special.entr(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.entr(0.5)} {Special.entr(0.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
0.34657359027997264 0.0
```
"""
rel_entr = Information.rel_entr
"""scipy.special.rel_entr(x, y).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.rel_entr(2.0, 1.0)} {Special.rel_entr(0.0, 3.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
1.3862943611198906 0.0
```
"""
kl_div = Information.kl_div
"""scipy.special.kl_div(x, y).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.kl_div(2.0, 1.0)} {Special.kl_div(0.0, 3.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
0.3862943611198906 3.0
```
"""
huber = Information.huber
"""scipy.special.huber(delta, r).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.huber(1.0, 0.5)} {Special.huber(1.0, 2.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
0.125 1.5
```
"""
pseudo_huber = Information.pseudo_huber
"""scipy.special.pseudo_huber(delta, r).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.pseudo_huber(1.0, 1.0)} {Special.pseudo_huber(1.0, 0.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
0.41421356237309503 0.0
```
"""
logsumexp = Information.logsumexp
"""scipy.special.logsumexp(a).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.logsumexp([0.0, 0.0])} {Special.logsumexp([1000.0, 1000.0])}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
0.6931471805599453 1000.6931471805599
```
"""
logsumexp_b = Information.logsumexp_b
"""scipy.special.logsumexp_b(a, b).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.logsumexp_b([0.0, 0.0], [1.0, 1.0])} {Special.logsumexp_b([1.0, 2.0], [0.0, 3.0])}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
0.6931471805599453 3.09861228866811
```
"""
softmax = Information.softmax
"""scipy.special.softmax(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.softmax([0.0, 1.0, 2.0])} {Special.softmax([0.0, 0.0])}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
[0.09003057317038046, 0.24472847105479764, 0.6652409557748218] [0.5, 0.5]
```
"""
log_softmax = Information.log_softmax
"""scipy.special.log_softmax(x).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.log_softmax([0.0, 1.0, 2.0])} {Special.log_softmax([0.0, 0.0])}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
[-2.4076059644443806, -1.4076059644443804, -0.4076059644443804] [-0.6931471805599453, -0.6931471805599453]
```
"""
boxcox = Boxcox.boxcox
"""scipy.special.boxcox(x, lmbda).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.boxcox(4.0, 2.0)} {Special.boxcox(1.0, 0.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
7.499999999999999 0.0
```
"""
inv_boxcox = Boxcox.inv_boxcox
"""scipy.special.inv_boxcox(x, lmbda).

# Examples
```osprey
from scipy import Special

def show():
    print(f"{Special.inv_boxcox(7.5, 2.0)} {Special.inv_boxcox(0.0, 0.0)}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
4.0 1.0
```
"""
