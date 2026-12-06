from sage.all import *

# =======================================================================
# Phase 1: Enumerate orbit portraits for period-p hyperbolic components
# Phase 2: Compute center polynomial roots and match to portraits
#
# All angle arithmetic uses exact rationals (QQ).
# Numerical root-finding uses multi-precision complex arithmetic.
# =======================================================================


# -----------------------------------------------------------------------
# Angle arithmetic — all exact rationals, no floating point
# -----------------------------------------------------------------------

def sigma2(theta):
    """Angle doubling mod 1."""
    r = 2 * theta
    return r - floor(r)


def sigma2_orbit(theta, max_p=64):
    """
    Return the full forward orbit [theta, sigma2(theta), ..., sigma2^{p-1}(theta)]
    where p is the exact period. Raises ValueError if period exceeds max_p.
    """
    orb = [theta]
    curr = sigma2(theta)
    while curr != theta:
        if len(orb) > max_p:
            raise ValueError(f"Period of {theta} exceeds {max_p}")
        orb.append(curr)
        curr = sigma2(curr)
    return orb


def exact_period(theta, max_p=64):
    return len(sigma2_orbit(theta, max_p))


def period_p_angles(p):
    """
    All rationals k/(2^p - 1) with exact period p under sigma2.
    These are the only possible angles of external rays landing at
    period-p orbit points on J_c (Milnor, §2).
    """
    denom = 2**p - 1
    result = []
    for k in range(1, denom):
        theta = QQ(k) / QQ(denom)
        if exact_period(theta, p) == p:
            result.append(theta)
    return sorted(result)


# -----------------------------------------------------------------------
# Kneading sequences (standard, relative to the fixed partition at 1/2)
# -----------------------------------------------------------------------

def kneading_sequence(theta, p):
    """
    Standard kneading sequence of theta: tuple (ε₁, ..., ε_{p-1}).

    ε_k = 0 if σ^k(theta) ∈ (0, 1/2)
    ε_k = 1 if σ^k(theta) ∈ (1/2, 1)

    For period-p angles with odd denominator 2^p-1 the value 1/2
    never occurs, so the sequence is always a binary tuple.

    Note: this is the kneading of the individual angle relative to the
    standard critical partition.  Both boundary angles of a characteristic
    pair are stored because they agree in all but at most one position,
    and both are needed for unambiguous matching in Phase 2.
    """
    half = QQ(1) / QQ(2)
    curr = theta
    seq = []
    for _ in range(1, p):
        curr = sigma2(curr)
        if curr < half:
            seq.append(0)
        elif curr > half:
            seq.append(1)
        else:
            seq.append('*')   # cannot happen for odd-denominator angles
    return tuple(seq)


# -----------------------------------------------------------------------
# Chord geometry on the circle (pure combinatorics)
# -----------------------------------------------------------------------

def chords_cross(a, b, c, d):
    """
    Do chords [a,b] and [c,d] on the unit circle cross?
    Precondition: a <= b, c <= d, all in [0,1).
    Shared endpoints are not crossings.
    Two chords cross iff exactly one of {c,d} lies in the open arc (a,b).
    """
    if a == c or a == d or b == c or b == d:
        return False
    c_in = a < c < b
    d_in = a < d < b
    return c_in != d_in


def orbit_chord_system(theta_minus, theta_plus, p):
    """
    Return the p chords [σ^k(θ⁻), σ^k(θ⁺)] for k = 0, ..., p-1,
    each normalised as (min, max).
    """
    a, b = theta_minus, theta_plus
    chords = []
    for _ in range(p):
        chords.append((min(a, b), max(a, b)))
        a = sigma2(a)
        b = sigma2(b)
    return chords


# -----------------------------------------------------------------------
# Characteristic pair validation
# -----------------------------------------------------------------------

def is_valid_characteristic_pair(theta_minus, theta_plus, p):
    """
    A pair {θ⁻, θ⁺} of period-p angles is a valid characteristic pair
    for a period-p hyperbolic component iff:

    (1) Short arc:  θ⁺ - θ⁻ < 1/2  (bounds the wake, not its complement)
    (2) Non-crossing: the p orbit chords [σ^k(θ⁻), σ^k(θ⁺)] are
        pairwise non-crossing
    (3) Minimality: the arc (θ⁻, θ⁺) is the SHORTEST among all p
        orbit arcs. The characteristic pair is the one bounding the
        wake in parameter space — it has the smallest arc length.

    Conditions (1)-(3) together select exactly the characteristic pair
    from each orbit of arc-pairs, avoiding over-counting.
    """
    if theta_minus >= theta_plus:
        theta_minus, theta_plus = theta_plus, theta_minus

    if theta_plus - theta_minus >= QQ(1) / QQ(2):
        return False

    chords = orbit_chord_system(theta_minus, theta_plus, p)

    # Non-crossing check
    for i in range(len(chords)):
        for j in range(i + 1, len(chords)):
            if chords_cross(*chords[i], *chords[j]):
                return False

    # Minimality: the candidate arc must be the shortest orbit arc.
    candidate_length = theta_plus - theta_minus
    for a, b in chords:
        if b - a < candidate_length:
            return False

    return True


# -----------------------------------------------------------------------
# Satellite vs primitive classification
# -----------------------------------------------------------------------

def classify_pair(theta_minus, theta_plus, p):
    """
    A valid characteristic pair is:

    'satellite' if θ⁻ and θ⁺ lie in the SAME σ₂-orbit.
        The component is a satellite of some lower-period component.
        The lamination seed is the full angle orbit.

    'primitive' if θ⁻ and θ⁺ lie in DIFFERENT σ₂-orbits.
        Two rays land at each of the p characteristic orbit points.
        The lamination seed is the p pairs taken as separate 2-gons.
    """
    orb = set(sigma2_orbit(theta_minus, p))
    return 'satellite' if theta_plus in orb else 'primitive'


# -----------------------------------------------------------------------
# Orbit portrait construction
# -----------------------------------------------------------------------

def satellite_alpha_orbit(theta_minus, theta_plus, p):
    """
    For a satellite-type pair: return the full α-orbit as a sorted list.
    """
    return sorted(sigma2_orbit(theta_minus, p))


def satellite_rotation_number(theta_minus, theta_plus, p):
    """
    For a satellite-type pair, compute the rotation number r/q of the
    α-fixed point portrait.

    The q angles are sorted on the circle. σ₂ advances each angle by
    r positions in the sorted cyclic order. Returns (r, q) if the
    advance is uniform (= main cardioid satellite), or None if the
    advance is non-uniform (= tuned satellite of a higher-period
    component, which shares a σ₂-orbit but lacks a clean rotation).

    BUG FIX: the original version only checked the advance of the first
    angle. For orbits like {1/5, 2/5, 3/5, 4/5} where σ₂ induces the
    permutation (0 1 3 2) on sorted positions, the first advance is 1
    but the second is 2 — the rotation is non-uniform. This orbit is
    the tuned basilica (period-doubling of the period-2 bulb), not the
    1/4-satellite of the main cardioid.
    """
    alpha_orb = sorted(sigma2_orbit(theta_minus, p))
    q = len(alpha_orb)
    angle_to_idx = {a: i for i, a in enumerate(alpha_orb)}

    # Check ALL advances, not just the first
    advances = set()
    for i, a in enumerate(alpha_orb):
        img = sigma2(a)
        j = angle_to_idx[img]
        advances.add((j - i) % q)

    if len(advances) == 1:
        r = advances.pop()
        return (r, q)
    else:
        return None  # non-uniform: tuned satellite, not main cardioid


def primitive_orbit_portrait(theta_minus, theta_plus, p):
    """
    For a primitive-type pair: return the p pairs
        [(σ^k(θ⁻), σ^k(θ⁺)) for k=0,...,p-1]
    each normalised (min, max), representing the two rays landing at
    the k-th point on the characteristic periodic orbit.
    """
    a, b = theta_minus, theta_plus
    pairs = []
    for _ in range(p):
        pairs.append((min(a, b), max(a, b)))
        a = sigma2(a)
        b = sigma2(b)
    return pairs


# -----------------------------------------------------------------------
# Main enumeration (Phase 1)
# -----------------------------------------------------------------------

def enumerate_orbit_portraits(p, verbose=False):
    """
    Enumerate all valid orbit portraits for period-p hyperbolic components.

    Returns a list of dicts, one per component, with keys:

        type              : 'satellite' or 'primitive'
        char_pair         : (θ⁻, θ⁺) as QQ rationals, θ⁻ < θ⁺

        For satellite:
          alpha_orbit     : sorted list of q angles
          rotation_number : (r, q) if main-cardioid satellite, else None

        For primitive:
          orbit_portrait  : list of p pairs (αₖ, βₖ), one per orbit point

        kneading_minus    : kneading_sequence(θ⁻, p)
        kneading_plus     : kneading_sequence(θ⁺, p)
    """
    angles = period_p_angles(p)

    if verbose:
        print(f"Period-{p} angles: {len(angles)} total")
        for a in angles:
            print(f"  {a}  ({float(a):.6f})  ν = {kneading_sequence(a, p)}")
        print()

    portraits = []

    for i in range(len(angles)):
        for j in range(i + 1, len(angles)):
            tm, tp = angles[i], angles[j]
            if tp - tm >= QQ(1) / QQ(2):
                break
            if not is_valid_characteristic_pair(tm, tp, p):
                continue

            kind = classify_pair(tm, tp, p)

            entry = {
                'type'           : kind,
                'char_pair'      : (tm, tp),
                'kneading_minus' : kneading_sequence(tm, p),
                'kneading_plus'  : kneading_sequence(tp, p),
            }

            if kind == 'satellite':
                entry['alpha_orbit'] = satellite_alpha_orbit(tm, tp, p)
                entry['rotation_number'] = satellite_rotation_number(tm, tp, p)
            else:
                entry['orbit_portrait'] = primitive_orbit_portrait(tm, tp, p)

            portraits.append(entry)

    return portraits


# -----------------------------------------------------------------------
# Validation against the center polynomial
# -----------------------------------------------------------------------

def center_polynomial(p):
    """
    Compute the center polynomial for period p: the polynomial in c
    whose roots are the centers of all period-p hyperbolic components.

    This is the dynatomic polynomial Φ*_p(c), obtained from f^p(0) = 0
    by dividing out all φ_d for proper divisors d | p.
    """
    R = QQ['c']; c = R.gen()
    phi = [R(0)] * (p + 1)
    for k in range(1, p + 1):
        phi[k] = phi[k-1]**2 + c
    poly = phi[p]
    for d in sorted(divisors(p)):
        if 0 < d < p:
            g = gcd(poly, phi[d])
            while g.degree() > 0:
                poly //= g
                g = gcd(poly, phi[d])
    return poly.monic()


def validate_portrait_count(p, portraits):
    """
    The number of orbit portraits must equal the degree of the
    period-p center polynomial.
    """
    poly = center_polynomial(p)
    expected = poly.degree()
    found    = len(portraits)

    status = "OK" if found == expected else "MISMATCH"
    print(f"  Period-{p}: {found} orbit portraits found, "
          f"degree of center polynomial = {expected}  [{status}]")
    if found != expected:
        print(f"  WARNING: count mismatch for period {p}")
    return found == expected


# -----------------------------------------------------------------------
# Phase 2: Numerical root-finding and matching
# -----------------------------------------------------------------------

def find_center_roots(p, prec=256):
    """
    Find all roots of the period-p center polynomial.
    Returns roots with Im(c) >= 0 (conjugate deduplication).
    """
    poly = center_polynomial(p)
    CC = ComplexField(prec)
    roots_all = poly.roots(ring=CC, multiplicities=False)

    eps = RealField(prec)(2) ** (-(prec * 3 // 4))
    roots = []
    for c in roots_all:
        if c.imag().abs() < eps:
            roots.append(CC(c.real(), 0))
        elif c.imag() > 0:
            roots.append(c)

    return roots


def critical_orbit(c, p):
    """
    Compute the critical orbit z_0=0, z_1=c, z_2=c^2+c, ..., z_{p-1}.
    """
    orb = [c.parent()(0)]
    z = c.parent()(0)
    for _ in range(p - 1):
        z = z * z + c
        orb.append(z)
    return orb


def dedup_portraits(portraits):
    """
    Conjugate-dedup portraits to match the Im≥0 root deduplication.

    The map θ ↦ 1-θ sends char pair (θ⁻, θ⁺) to (1-θ⁺, 1-θ⁻).
    On the parameter side, this corresponds to c ↦ c̄.

    Keep the portrait whose char-pair midpoint ≤ 1/2:
      - midpoint < 1/2  ↔  root with Im(c) > 0
      - midpoint = 1/2  ↔  self-conjugate, real root
      - midpoint > 1/2  ↔  root with Im(c) < 0 (dropped)

    This works because external angles θ < 1/2 on the Mandelbrot set
    correspond to the upper half-plane (Im > 0), since the Böttcher
    map Φ_M(c) ~ c as c→∞ sends angle θ to argument 2πθ.
    """
    result = []
    for p in portraits:
        tm, tp = p['char_pair']
        midpoint = (tm + tp) / 2
        if midpoint <= QQ(1) / QQ(2):
            result.append(p)
    return result


def compute_rotation_number(c, p, prec=256):
    """
    For a center c of a period-p component, determine the rotation number
    of the critical orbit around the α-fixed point.

    Returns (r, q) for a main-cardioid satellite, or None otherwise.

    BUG FIX: the original version returned spurious uniform rotation for
    real roots where the orbit is collinear with α. For c ≈ -1.755
    (primitive period 3), the three orbit points relative to α ≈ -0.916
    are at angles 0, π, 0 — two points share the same angle, and the
    advance computation produces a spurious (2, 3). The fix detects
    angular degeneracy (any two orbit points within tolerance of the
    same angle) and returns None.
    """
    CC = c.parent()

    # Compute α = (1 - √(1-4c))/2
    w = CC(1) - 4*c
    sqrt_w = w.sqrt()
    alpha = (CC(1) - sqrt_w) / 2

    orb = critical_orbit(c, p)

    # Angular positions relative to α
    diffs = [orb[k] - alpha for k in range(p)]
    angles = [float(d.argument()) for d in diffs]

    # Degeneracy check: if any two orbit points share the same angle
    # (within tolerance), the orbit is collinear with α and the rotation
    # number is meaningless.  This catches all real orbits with p ≥ 3.
    angle_tol = 1e-6
    for i in range(p):
        for j in range(i + 1, p):
            diff = abs(angles[i] - angles[j])
            # Also handle wrap-around near ±π
            from math import pi
            diff = min(diff, 2 * pi - diff)
            if diff < angle_tol:
                return None

    # Sort orbit indices by angle
    idx_sorted = sorted(range(p), key=lambda k: angles[k])

    # Build inverse map
    position_of = [0] * p
    for pos, k in enumerate(idx_sorted):
        position_of[k] = pos

    # Check if the advance f: z_k → z_{k+1 mod p} is uniform
    advances = set()
    for k in range(p):
        k_next = (k + 1) % p
        advance = (position_of[k_next] - position_of[k]) % p
        advances.add(advance)

    if len(advances) == 1:
        r = advances.pop()
        g = gcd(r, p)
        return (r // g, p // g)
    else:
        return None


def match_portraits_to_roots(p, portraits, roots, prec=256, verbose=False):
    """
    Phase 2: Match each numerical center root to its orbit portrait.

    Strategy:
      1. Dedup portraits (keep midpoint ≤ 1/2) to match Im≥0 root dedup.
      2. Match main-cardioid satellites by rotation number (discrete,
         exact invariant).
      3. Match remaining real roots to self-conjugate portraits
         (midpoint = 1/2) by wake nesting: narrower characteristic arc
         ↔ more negative c.  This is purely geometric — no kneading
         computation needed.
      4. Match remaining complex roots to non-self-conjugate portraits
         by exclusion (trivial when only one remains), with angular
         ordering as tiebreaker for multiple.

    Why NOT kneading: at a center (superattracting parameter), the
    critical orbit points lie in the interior of Fatou components, not
    on the Julia set.  The center of a Fatou component can be on the
    opposite side of the real-axis partition from where the boundary
    rays land (the component wraps around the critical point).  This
    makes sign-based kneading computations unreliable for centers.

    Returns a list of dicts, one per root (Im≥0), with matched portrait.
    """
    CC = ComplexField(prec)
    eps = RealField(prec)(2) ** (-(prec * 3 // 4))

    # Step 1: Dedup portraits to match Im≥0 root dedup
    dp = dedup_portraits(portraits)

    # Separate main-cardioid satellites (uniform rotation) from the rest
    sat_by_rot = {}
    non_sat = []
    for port in dp:
        if port['type'] == 'satellite' and port.get('rotation_number') is not None:
            rot = port['rotation_number']
            sat_by_rot[rot] = port
        else:
            non_sat.append(port)

    # Step 2: Rotation matching for main-cardioid satellites
    matched = []
    unmatched_roots = []

    for c in roots:
        rot = compute_rotation_number(c, p, prec)
        orb = critical_orbit(c, p)
        is_real = c.imag().abs() < eps

        entry = {
            'center'         : c,
            'is_real'        : is_real,
            'critical_orbit' : orb,
            'rotation_number': rot,
            'portrait'       : None,
        }

        if rot is not None and rot in sat_by_rot:
            entry['portrait'] = sat_by_rot[rot]
            if verbose:
                tm, tp = entry['portrait']['char_pair']
                r, q = rot
                print(f"  c ≈ {complex(c):.6f}  →  satellite {r}/{q}"
                      f"  char pair ({tm}, {tp})")
        else:
            unmatched_roots.append(entry)

        matched.append(entry)

    # Step 3: Match real roots to self-conjugate portraits by wake nesting.
    #
    # Self-conjugate portraits have char pair midpoint = 1/2, meaning
    # θ⁺ = 1 - θ⁻. These correspond to real roots (on the real axis
    # of the Mandelbrot set).
    #
    # The key geometric fact: on the real axis, more negative c
    # corresponds to narrower wakes (smaller arc length θ⁺ - θ⁻).
    # This is because narrower wakes are nested deeper inside the
    # Mandelbrot set's antenna.  Sort both lists by the appropriate
    # key and pair them up.
    non_sat_self_conj = [
        pt for pt in non_sat
        if pt['char_pair'][1] == 1 - pt['char_pair'][0]
    ]
    non_sat_complex = [
        pt for pt in non_sat
        if pt['char_pair'][1] != 1 - pt['char_pair'][0]
    ]
    unmatched_real = [e for e in unmatched_roots if e['is_real']]
    unmatched_cplx = [e for e in unmatched_roots if not e['is_real']]

    if len(unmatched_real) == len(non_sat_self_conj):
        # Sort roots by Re(c) ascending (most negative first)
        unmatched_real.sort(key=lambda e: float(e['center'].real()))
        # Sort portraits by arc length ascending (narrowest first)
        non_sat_self_conj.sort(
            key=lambda pt: pt['char_pair'][1] - pt['char_pair'][0])

        for entry, portrait in zip(unmatched_real, non_sat_self_conj):
            entry['portrait'] = portrait
            if verbose:
                tm, tp = portrait['char_pair']
                arc = tp - tm
                print(f"  c ≈ {float(entry['center'].real()):.6f}"
                      f"  →  {portrait['type']}"
                      f"  char pair ({tm}, {tp})"
                      f"  [wake nesting, arc={arc}]")
    elif verbose and (unmatched_real or non_sat_self_conj):
        print(f"  WARNING: {len(unmatched_real)} unmatched real roots "
              f"vs {len(non_sat_self_conj)} self-conjugate portraits")

    # Step 4: Match complex roots to non-self-conjugate portraits.
    #
    # Non-self-conjugate portraits (midpoint < 1/2) correspond to
    # complex roots with Im(c) > 0.
    #
    # For a single remaining pair, the match is trivial (exclusion).
    # For multiple, sort by arg(c) and by char-pair midpoint — both
    # are monotonically related to the angular position in the
    # Mandelbrot set.
    if len(unmatched_cplx) == len(non_sat_complex):
        if len(unmatched_cplx) == 1:
            # Trivial exclusion
            entry = unmatched_cplx[0]
            portrait = non_sat_complex[0]
            entry['portrait'] = portrait
            if verbose:
                tm, tp = portrait['char_pair']
                print(f"  c ≈ {complex(entry['center']):.6f}"
                      f"  →  {portrait['type']}"
                      f"  char pair ({tm}, {tp})"
                      f"  [exclusion]")
        elif len(unmatched_cplx) > 1:
            # Multiple: sort by argument of c and by char-pair midpoint.
            # The midpoint of (θ⁻, θ⁺) is monotonically related to
            # the external angle of the wake root, which is monotonically
            # related to arg(c) for Im>0 parameters.
            unmatched_cplx.sort(
                key=lambda e: float(e['center'].argument()))
            non_sat_complex.sort(
                key=lambda pt: float((pt['char_pair'][0]
                                      + pt['char_pair'][1]) / 2))
            for entry, portrait in zip(unmatched_cplx, non_sat_complex):
                entry['portrait'] = portrait
                if verbose:
                    tm, tp = portrait['char_pair']
                    mid = (tm + tp) / 2
                    print(f"  c ≈ {complex(entry['center']):.6f}"
                          f"  →  {portrait['type']}"
                          f"  char pair ({tm}, {tp})"
                          f"  [angular ordering, mid={float(mid):.4f}]")
    elif verbose and (unmatched_cplx or non_sat_complex):
        print(f"  WARNING: {len(unmatched_cplx)} unmatched complex roots "
              f"vs {len(non_sat_complex)} non-self-conj portraits")

    # Final check
    n_unmatched = sum(1 for e in matched if e['portrait'] is None)
    if n_unmatched > 0 and verbose:
        print(f"  WARNING: {n_unmatched} root(s) unmatched for period {p}")

    return matched


# -----------------------------------------------------------------------
# Display
# -----------------------------------------------------------------------

def print_portraits(p, portraits):
    print(f"\n{'='*60}")
    print(f"Period-{p} orbit portraits  ({len(portraits)} components)")
    print(f"{'='*60}")
    for i, op in enumerate(portraits):
        tm, tp = op['char_pair']
        kind = op['type']
        print(f"\n[{i}] {kind.upper()}  char pair ({tm}, {tp})"
              f"  ≈ ({float(tm):.6f}, {float(tp):.6f})")
        print(f"     ν(θ⁻) = {op['kneading_minus']}")
        print(f"     ν(θ⁺) = {op['kneading_plus']}")
        if kind == 'satellite':
            ao = op['alpha_orbit']
            rot = op.get('rotation_number')
            if rot is not None:
                print(f"     α-orbit  ({len(ao)} angles, "
                      f"rotation {rot[0]}/{rot[1]}, main cardioid):")
            else:
                print(f"     α-orbit  ({len(ao)} angles, "
                      f"non-uniform rotation, tuned satellite):")
            print(f"       {ao}")
        else:
            op_pairs = op['orbit_portrait']
            print(f"     Orbit portrait  ({len(op_pairs)} pairs):")
            for k, (a, b) in enumerate(op_pairs):
                print(f"       k={k}: ({a}, {b})")
            print(f"     lamination.py: seed each pair as a separate "
                  f"2-angle group")


def print_matching(p, results):
    print(f"\n{'='*60}")
    print(f"Period-{p} matching: {len(results)} roots (Im≥0)")
    print(f"{'='*60}")
    for i, entry in enumerate(results):
        c = entry['center']
        portrait = entry['portrait']
        tag = "REAL" if entry['is_real'] else "CPLX"

        if portrait is None:
            print(f"\n[{i}] {tag}  c ≈ {complex(c):.10f}  →  UNMATCHED")
            continue

        kind = portrait['type']
        tm, tp = portrait['char_pair']
        if kind == 'satellite' and portrait.get('rotation_number') is not None:
            r, q = portrait['rotation_number']
            print(f"\n[{i}] {tag}  c ≈ {complex(c):.10f}")
            print(f"     →  satellite {r}/{q}  char pair ({tm}, {tp})")
            ao = portrait['alpha_orbit']
            print(f"     α-orbit: {ao}")
        elif kind == 'satellite':
            print(f"\n[{i}] {tag}  c ≈ {complex(c):.10f}")
            print(f"     →  tuned satellite  char pair ({tm}, {tp})")
            ao = portrait['alpha_orbit']
            print(f"     α-orbit: {ao}")
        else:
            print(f"\n[{i}] {tag}  c ≈ {complex(c):.10f}")
            print(f"     →  primitive  char pair ({tm}, {tp})")
            for k, (a, b) in enumerate(portrait['orbit_portrait']):
                print(f"        k={k}: ({a}, {b})")


# -----------------------------------------------------------------------
# Run
# -----------------------------------------------------------------------

print("Phase 1: Orbit portrait enumeration")
print("All arithmetic exact rational (QQ)\n")

for p in range(1, 9):
    portraits = enumerate_orbit_portraits(p)
    validate_portrait_count(p, portraits)

print()
for p in range(2, 7):
    portraits = enumerate_orbit_portraits(p, verbose=False)
    print_portraits(p, portraits)

print("\n\n" + "="*60)
print("Phase 2: Numerical root-finding and matching")
print("="*60 + "\n")

for p in range(2, 9):
    portraits = enumerate_orbit_portraits(p)
    roots = find_center_roots(p, prec=256)
    print(f"\nPeriod {p}: {len(roots)} roots (Im≥0), "
          f"{len(portraits)} portraits, "
          f"{len(dedup_portraits(portraits))} after dedup")
    results = match_portraits_to_roots(p, portraits, roots, prec=256,
                                       verbose=True)
    print_matching(p, results)
