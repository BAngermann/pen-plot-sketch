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
    standard critical partition. It is NOT yet the kneading sequence of
    the hyperbolic component (that reconciliation happens in Phase 3).
    Both boundary angles of a characteristic pair are stored because
    they agree in all but at most one position, and both are needed for
    unambiguous matching in Phase 3.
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
    # Each chord (a, b) with a < b defines a "short arc" of length b - a.
    # The characteristic pair has the smallest short arc.
    candidate_length = theta_plus - theta_minus
    for a, b in chords:
        if b - a < candidate_length:
            return False   # a shorter orbit arc exists → not characteristic

    return True


# -----------------------------------------------------------------------
# Satellite vs primitive classification
# -----------------------------------------------------------------------

def classify_pair(theta_minus, theta_plus, p):
    """
    A valid characteristic pair is:

    'satellite' if θ⁻ and θ⁺ lie in the SAME σ₂-orbit.
        The component is a p/q-bulb; q rays land at its α-fixed point,
        all in one orbit.  The lamination seed is the full q-angle orbit.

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
    This is the complete set of q angles that all land at the α-fixed point.
    For a 1/q-satellite this equals the σ₂-orbit of θ⁻ (= orbit of θ⁺).
    """
    return sorted(sigma2_orbit(theta_minus, p))


def satellite_rotation_number(theta_minus, theta_plus, p):
    """
    For a satellite-type pair with period q = p, compute the rotation
    number r/q of the α-fixed point portrait.

    The q angles are sorted on the circle. σ₂ advances each angle by
    r positions in the sorted cyclic order. Returns (r, q).
    """
    alpha_orb = sorted(sigma2_orbit(theta_minus, p))
    q = len(alpha_orb)
    angle_to_idx = {a: i for i, a in enumerate(alpha_orb)}

    # σ₂ maps alpha_orb[0] to some alpha_orb[r]
    img = sigma2(alpha_orb[0])
    r = angle_to_idx[img]
    return (r, q)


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
          alpha_orbit     : sorted list of q angles (the α-fixed-point portrait)
          rotation_number : (r, q) where r/q is the rotation number
                            → pass directly to lamination.py as orbit_angles

        For primitive:
          orbit_portrait  : list of p pairs (αₖ, βₖ), one per orbit point
                            → pass each pair as a separate seed group to
                               lamination.py; do NOT flatten to a single list
                               (the full convex hull would contain crossings)

        kneading_minus    : kneading_sequence(θ⁻, p)  — standard kneading
        kneading_plus     : kneading_sequence(θ⁺, p)  — standard kneading
    """
    angles = period_p_angles(p)

    if verbose:
        print(f"Period-{p} angles: {len(angles)} total")
        for a in angles:
            print(f"  {a}  ({float(a):.6f})  ν = {kneading_sequence(a, p)}")
        print()

    portraits = []

    # Candidate pairs: all (θᵢ, θⱼ) with θᵢ < θⱼ and θⱼ - θᵢ < 1/2.
    # The outer loop on i, inner on j with early-exit on arc length,
    # together with the fact that angles are sorted, is O(n * avg_window).
    for i in range(len(angles)):
        for j in range(i + 1, len(angles)):
            tm, tp = angles[i], angles[j]
            if tp - tm >= QQ(1) / QQ(2):
                break   # all further j give longer arcs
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
    (i.e. φ_p(c) = 0) by dividing out all φ_d for proper divisors d | p.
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
    period-p center polynomial (number of period-p hyperbolic components,
    counting complex-conjugate pairs separately).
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
    Find all roots of the period-p center polynomial using multi-precision
    complex arithmetic.  Returns roots with Im(c) >= 0 (conjugate
    deduplication), each as a ComplexField element.

    Note: roots with |Im(c)| < epsilon are snapped to the real axis.
    """
    poly = center_polynomial(p)
    CC = ComplexField(prec)

    # Use Sage's polynomial root-finder at the requested precision
    roots_all = poly.roots(ring=CC, multiplicities=False)

    # Conjugate deduplication: keep Im(c) >= 0
    eps = RealField(prec)(2) ** (-(prec * 3 // 4))
    roots = []
    for c in roots_all:
        if c.imag().abs() < eps:
            # Real root — snap to real axis, always keep
            roots.append(CC(c.real(), 0))
        elif c.imag() > 0:
            roots.append(c)

    return roots


def critical_orbit(c, p):
    """
    Compute the critical orbit z_0=0, z_1=c, z_2=c^2+c, ..., z_{p-1}
    for the map f(z) = z^2 + c.  Returns a list of length p.
    """
    orb = [c.parent()(0)]
    z = c.parent()(0)
    for _ in range(p - 1):
        z = z * z + c
        orb.append(z)
    return orb


def compute_rotation_number(c, p, prec=256):
    """
    For a center c of a period-p component, determine the rotation number
    of the critical orbit around the α-fixed point.

    Method:
      1. Compute α = (1 - √(1-4c))/2  (using the principal branch,
         which is continuous from c=0 where α=0 and β=1).
      2. Compute angular positions arg(z_k - α) for each orbit point.
      3. Sort orbit by angle, determine the cyclic advance per step.

    Returns:
      (r, q) for a satellite (rotation number r/q with gcd(r,q)=1),
      or None for a primitive component (non-uniform rotation).
    """
    CC = c.parent()

    # Compute α-fixed point.
    # Fixed points of z^2+c are z = (1 ± √(1-4c))/2.
    # α is the one with |2α| ≤ 1 for c in the main cardioid,
    # and continuously extends to the landing point of all the
    # co-landing rays for satellite components.
    # Using the principal branch of √(1-4c) gives β; α = 1 - β.
    w = CC(1) - 4*c
    sqrt_w = w.sqrt()      # principal branch: Re(√w) ≥ 0
    alpha = (CC(1) - sqrt_w) / 2

    # Critical orbit
    orb = critical_orbit(c, p)

    # Angular positions relative to α
    diffs = [orb[k] - alpha for k in range(p)]
    angles = [d.argument() for d in diffs]  # returns values in (-π, π]

    # Sort orbit indices by angle
    idx_sorted = sorted(range(p), key=lambda k: float(angles[k]))

    # Build the inverse map: position_of[k] = where orbit point k
    # sits in the angular sorted order
    position_of = [0] * p
    for pos, k in enumerate(idx_sorted):
        position_of[k] = pos

    # The map f sends z_k → z_{k+1 mod p}.
    # In the angular sorted order, this induces a permutation.
    # For a satellite, this permutation is a cyclic rotation by r positions.
    # Check if the advance is uniform.
    advances = []
    for k in range(p):
        k_next = (k + 1) % p
        advance = (position_of[k_next] - position_of[k]) % p
        advances.append(advance)

    if len(set(advances)) == 1:
        # Uniform rotation
        r = advances[0]
        g = gcd(r, p)
        return (r // g, p // g)
    else:
        # Non-uniform: primitive component
        return None


def match_portraits_to_roots(p, portraits, roots, prec=256, verbose=False):
    """
    Phase 2 + 3: Match each numerical center root to its orbit portrait.

    Strategy:
      - For satellite portraits: match by rotation number (r, q).
        The rotation number is a discrete topological invariant —
        it's exact even with floating-point arithmetic.
      - For primitive portraits: match by exclusion. Roots that don't
        match any satellite are primitive. When multiple primitives
        exist at the same period, distinguish by the conjugate-symmetry
        structure: self-conjugate portraits (θ⁺ = 1-θ⁻) correspond
        to real roots, and non-self-conjugate portraits come in
        conjugate pairs matching complex roots.

    Returns a list of dicts, one per root (with Im(c)≥0), containing
    the root, its matched portrait, and the critical orbit.
    """
    CC = ComplexField(prec)
    eps = RealField(prec)(2) ** (-(prec * 3 // 4))

    # Separate portraits by type
    sat_portraits = [pt for pt in portraits if pt['type'] == 'satellite']
    prim_portraits = [pt for pt in portraits if pt['type'] == 'primitive']

    # Build satellite lookup: rotation_number → portrait
    sat_by_rot = {}
    for sp in sat_portraits:
        rot = sp['rotation_number']
        # After conjugate deduplication on the portrait side:
        # rotation r/q and (q-r)/q are conjugate pairs. Keep both
        # in the lookup since we may have the Im≥0 root matching either.
        sat_by_rot[rot] = sp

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
            'portrait'       : None,    # filled below
        }

        if rot is not None and rot in sat_by_rot:
            entry['portrait'] = sat_by_rot[rot]
            if verbose:
                tm, tp = entry['portrait']['char_pair']
                print(f"  c ≈ {complex(c):.6f}  →  satellite {rot[0]}/{rot[1]}"
                      f"  char pair ({tm}, {tp})")
        else:
            # Unmatched → will be assigned a primitive portrait
            unmatched_roots.append(entry)
            if verbose:
                print(f"  c ≈ {complex(c):.6f}  →  primitive (rotation={rot})")

        matched.append(entry)

    # Assign primitive portraits to unmatched roots.
    #
    # Key asymmetry: enumerate_orbit_portraits() returns ALL portraits
    # (both conjugate members), but find_center_roots() keeps only
    # Im(c) ≥ 0 roots.  We must deduplicate the primitive portraits
    # the same way.
    #
    # Conjugate symmetry on angles: θ ↦ 1-θ maps char pair (θ⁻, θ⁺)
    # to (1-θ⁺, 1-θ⁻).  A portrait is self-conjugate iff θ⁺ = 1-θ⁻
    # (equivalently, the midpoint of the char pair is 1/2).  These
    # correspond to real roots and appear exactly once in the list.
    #
    # Non-self-conjugate portraits come in pairs.  We keep one per pair
    # (the one with smaller θ⁻) to match against complex Im>0 roots.
    prim_self_conj = []     # self-conjugate → match to real roots
    prim_complex_deduped = []  # one per conjugate pair → complex roots
    seen_prim_pairs = set()

    for pp in prim_portraits:
        tm, tp = pp['char_pair']
        if tp == 1 - tm:
            # Self-conjugate: corresponds to a real root
            prim_self_conj.append(pp)
        else:
            # Non-self-conjugate: comes in a conjugate pair.
            # The conjugate char pair is (1-tp, 1-tm).
            # Use frozenset of the two midpoints as a canonical dedup key.
            conj_tm, conj_tp = 1 - tp, 1 - tm
            mid = (tm + tp) / 2
            conj_mid = (conj_tm + conj_tp) / 2
            key = frozenset([mid, conj_mid])
            if key not in seen_prim_pairs:
                seen_prim_pairs.add(key)
                prim_complex_deduped.append(pp)

    unmatched_real = [e for e in unmatched_roots if e['is_real']]
    unmatched_cplx = [e for e in unmatched_roots if not e['is_real']]

    # Match real primitives to self-conjugate portraits.
    # Typically 0 or 1 per period. For multiple, sort by Re(c) and
    # by the midpoint of the char pair (both are monotonically related
    # to position on the real axis of the Mandelbrot set).
    if len(unmatched_real) == len(prim_self_conj):
        unmatched_real.sort(key=lambda e: float(e['center'].real()))
        prim_self_conj.sort(key=lambda pp: float((pp['char_pair'][0]
                                                   + pp['char_pair'][1]) / 2))
        for entry, portrait in zip(unmatched_real, prim_self_conj):
            entry['portrait'] = portrait
            if verbose:
                tm, tp = portrait['char_pair']
                print(f"  c ≈ {float(entry['center'].real()):.6f}  →  "
                      f"primitive (real)  char pair ({tm}, {tp})")
    elif unmatched_real or prim_self_conj:
        print(f"  WARNING: {len(unmatched_real)} unmatched real roots vs "
              f"{len(prim_self_conj)} self-conjugate primitive portraits")

    # Match complex primitives to deduplicated non-self-conjugate portraits.
    # After deduplication, counts should match.  Sort by arg(c) and by
    # char pair midpoint for disambiguation when multiple exist.
    if len(unmatched_cplx) == len(prim_complex_deduped):
        unmatched_cplx.sort(key=lambda e: float(e['center'].argument()))
        prim_complex_deduped.sort(
            key=lambda pp: float((pp['char_pair'][0]
                                  + pp['char_pair'][1]) / 2))
        for entry, portrait in zip(unmatched_cplx, prim_complex_deduped):
            entry['portrait'] = portrait
            if verbose:
                tm, tp = portrait['char_pair']
                print(f"  c ≈ {complex(entry['center']):.6f}  →  "
                      f"primitive (complex)  char pair ({tm}, {tp})")
    elif unmatched_cplx or prim_complex_deduped:
        print(f"  WARNING: {len(unmatched_cplx)} unmatched complex roots vs "
              f"{len(prim_complex_deduped)} deduplicated complex primitive portraits")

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
            r, q = op['rotation_number']
            print(f"     α-orbit  ({len(ao)} angles, rotation {r}/{q}):")
            print(f"       {ao}")
        else:
            op_pairs = op['orbit_portrait']
            print(f"     Orbit portrait  ({len(op_pairs)} pairs):")
            for k, (a, b) in enumerate(op_pairs):
                print(f"       k={k}: ({a}, {b})")
            print(f"     lamination.py: seed each pair as a separate 2-angle group")


def print_matching(p, results):
    print(f"\n{'='*60}")
    print(f"Period-{p} matching: {len(results)} roots (Im≥0)")
    print(f"{'='*60}")
    for i, entry in enumerate(results):
        c = entry['center']
        portrait = entry['portrait']
        rot = entry['rotation_number']
        tag = "REAL" if entry['is_real'] else "CPLX"

        if portrait is None:
            print(f"\n[{i}] {tag}  c ≈ {complex(c):.10f}  →  UNMATCHED")
            continue

        kind = portrait['type']
        tm, tp = portrait['char_pair']
        if kind == 'satellite':
            r, q = portrait['rotation_number']
            print(f"\n[{i}] {tag}  c ≈ {complex(c):.10f}")
            print(f"     →  satellite {r}/{q}  char pair ({tm}, {tp})")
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

for p in range(2, 3):
    portraits = enumerate_orbit_portraits(p)
    validate_portrait_count(p, portraits)

print()
for p in range(2, 3):
    portraits = enumerate_orbit_portraits(p, verbose=False)
    print_portraits(p, portraits)

print("\n\n" + "="*60)
print("Phase 2: Numerical root-finding and matching")
print("="*60 + "\n")

for p in range(2, 7):
    portraits = enumerate_orbit_portraits(p)
    roots = find_center_roots(p, prec=256)
    print(f"\nPeriod {p}: {len(roots)} roots (Im≥0), "
          f"{len(portraits)} portraits")
    results = match_portraits_to_roots(p, portraits, roots, prec=256,
                                       verbose=True)
    print_matching(p, results)
