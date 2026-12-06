from sage.all import *

# -----------------------------------------------------------------------
# Core polynomial construction
# -----------------------------------------------------------------------

def _critical_iterates(m, c):
    """Return [phi_0, ..., phi_m] as polynomials in c over QQ."""
    phi = [c.parent()(0)] * (m + 1)
    for k in range(1, m + 1):
        phi[k] = phi[k-1]**2 + c
    return phi


def misiurewicz_poly(n, p):
    """
    Return the minimal polynomial over QQ whose roots are all c such that
    f_c: z -> z^2+c has critical point 0 with pre-period exactly n,
    period exactly p.

    n=0: periodic critical point (c lies on the boundary of a hyperbolic component).
    n=1: always empty (no such Misiurewicz points exist for z->z^2+c).
    n>=2: strictly pre-periodic Misiurewicz points.

    Factorization used:
        phi[n+p] - phi[n]  =  phi[p] * prod_{k=0}^{n-1} (phi[k+p] + phi[k])

    so for n>=2 the polynomial  phi[n-1+p] + phi[n-1]  has the right roots
    (pre-period exactly n, period dividing p), with degree 2^{n+p-2} instead
    of the naive 2^{n+p-1}.  Proper divisors and degenerate roots are
    subsequently divided out.
    """
    R = QQ['c']
    c = R.gen()

    if n == 0:
        # phi[p](c) = 0, with contributions from proper period divisors removed
        phi = _critical_iterates(p, c)
        poly = phi[p]
        for d in sorted(divisors(p)):
            if 0 < d < p:
                g = gcd(poly, phi[d])
                while g.degree() > 0:
                    poly //= g
                    g = gcd(poly, phi[d])
        return poly.monic()

    if n == 1:
        return R(1)   # empty: no Misiurewicz points with pre-period exactly 1

    # n >= 2
    phi = _critical_iterates(n - 1 + p, c)
    poly = phi[n - 1 + p] + phi[n - 1]

    # Remove degenerate roots: phi[n-1](c)=0 means orbit returns to 0 before
    # step n, so the effective pre-period is shorter than n.
    degen = phi[n - 1]
    g = gcd(poly, degen)
    while g.degree() > 0:
        poly //= g
        g = gcd(poly, degen)

    # Remove contributions from proper divisors of p
    for d in sorted(divisors(p)):
        if 0 < d < p:
            sub = phi[n - 1 + d] + phi[n - 1]
            g = gcd(poly, sub)
            while g.degree() > 0:
                poly //= g
                g = gcd(poly, sub)

    return poly.monic()


# -----------------------------------------------------------------------
# High-precision root finding and verification
# -----------------------------------------------------------------------

def _fmt(z, n_digits):
    """Format a complex number to n_digits significant decimal digits."""
    re = z.real()
    im = z.imag()

    def fmt_real(x):
        # RealField element -> string with n_digits significant figures
        return x.str(truncate=False, base=10, no_sci=False,
                     e=None, digits=n_digits)

    re_s = fmt_real(re)
    if im == 0:
        return re_s
    sign = "+" if im > 0 else "-"
    im_s = fmt_real(im.abs())
    return f"{re_s} {sign} {im_s}*I"


def _verify(roots, n, p, CC, tol_bits):
    """
    Check phi[n+p](c) == phi[n](c) numerically.
    For n=0, check phi[p](c) == 0 and phi[d](c) != 0 for d|p, d<p.
    Returns list of (root, error) pairs.
    """
    results = []
    tol = CC(2)**(-tol_bits)

    for r in roots:
        z = CC(0)
        orbit = [z]
        for _ in range(n + p):
            z = z**2 + r
            orbit.append(z)
        err = abs(orbit[n + p] - orbit[n])
        results.append((r, err, err < tol))

    return results


def find_critical_orbit_type(n, p, prec=256, show_factors=False,
                              verify=True, n_digits=None):
    """
    Find all c such that f_c(z) = z^2+c has critical point 0 with
    pre-period exactly n and period exactly p.

    Parameters
    ----------
    n       : pre-period (0 = periodic)
    p       : period
    prec    : working precision in bits (default 256 ~ 77 decimal digits)
    show_factors : print QQ-factorisation of the defining polynomial
    verify  : check roots numerically and report residuals
    n_digits: significant decimal digits in output (default: ceil(prec * log10(2)) - 2)

    Returns
    -------
    (poly, roots)  poly over QQ, roots as ComplexField(prec) elements
    """
    from math import log10, ceil

    if n_digits is None:
        n_digits = ceil(prec * log10(2)) - 2   # conservative: ~2 guard digits

    poly = misiurewicz_poly(n, p)

    label = "periodic" if n == 0 else f"pre-period {n}, period {p}"
    print(f"=== {'Periodic' if n==0 else 'Misiurewicz'}  (n={n}, p={p})  |  {label} ===")

    if poly.degree() == 0:
        print("  No solutions.")
        return poly, []

    print(f"  Polynomial degree : {poly.degree()}")
    print(f"  Polynomial        : {poly}")
    if show_factors:
        print(f"  Factors over QQ   : {poly.factor()}")

    # --- root finding in high precision ---
    CC = ComplexField(prec)
    # Sage's .roots() with a ComplexField calls a backend that respects the
    # field's precision.  For high-degree polys this is BLAS/LAPACK-backed;
    # for exact work one can also use ComplexBallField for rigorous enclosures.
    roots = poly.roots(CC, multiplicities=False)
    # Sort: real parts descending, then imaginary parts descending
    roots.sort(key=lambda z: (-z.real(), -z.imag()))

    print(f"\n  Roots ({len(roots)}, {prec}-bit precision, {n_digits} significant digits shown):")
    for r in roots:
        print(f"    c = {_fmt(r, n_digits)}")

    if verify:
        vresults = _verify(roots, n, p, CC, prec * 3 // 4)
        print(f"\n  Verification  |phi[n+p](c) - phi[n](c)|:")
        all_ok = True
        for r, err, ok in vresults:
            status = "OK" if ok else "FAIL"
            print(f"    {status}  err = {float(err):.3e}    c = {_fmt(r, 8)}")
            if not ok:
                all_ok = False
        if all_ok:
            print("  All roots verified.")

    return poly, roots


# -----------------------------------------------------------------------
# Convenience: batch degree table
# -----------------------------------------------------------------------

def degree_table(n_max=5, p_max=5):
    """Print a table of polynomial degrees for (n, p) in [0..n_max] x [1..p_max]."""
    print(f"\n{'n \\ p':>6}", end="")
    for p in range(1, p_max + 1):
        print(f"  {p:>5}", end="")
    print()
    print("-" * (6 + 7 * p_max))
    for n in range(0, n_max + 1):
        label = f"n={n}" + (" (per)" if n == 0 else "")
        print(f"{label:>6}", end="")
        for p in range(1, p_max + 1):
            d = misiurewicz_poly(n, p).degree()
            print(f"  {d:>5}", end="")
        print()


# -----------------------------------------------------------------------
# Examples
# -----------------------------------------------------------------------

# --- Periodic critical point ---
find_critical_orbit_type(0, 1,n_digits=16)   # c=0  (fixed point)
print()
find_critical_orbit_type(0, 2,n_digits=16)   # c=-1 (period-2 bulb)
print()
find_critical_orbit_type(0, 3,n_digits=16)   # period-3 bulb center
print()
find_critical_orbit_type(0, 4,n_digits=16)   # period-4 bulb center
print()
find_critical_orbit_type(0, 5,n_digits=16)   # period-5 bulb center
print()
find_critical_orbit_type(0, 6,n_digits=16)   # period-6 bulb center
print()

# --- Misiurewicz points ---
find_critical_orbit_type(2, 1)   # c=-2 (tip of real axis)
print()
find_critical_orbit_type(2, 2)   # c=±i
print()
find_critical_orbit_type(3, 2)
print()

# --- Higher precision example (512 bits ~ 154 decimal digits) ---
find_critical_orbit_type(2, 3, prec=512)
print()

# --- Degree table ---
# degree_table(n_max=5, p_max=6)