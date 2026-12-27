"""Cubeless home-board reference. Use --binary for the LRP2 parity stream.

Each board is a sorted tuple of remaining checker distances. All probabilities
and policy comparisons are rational. Only the final value on the wire is f64.
"""

import argparse
import sys
from fractions import Fraction
from functools import cache
from itertools import accumulate, combinations_with_replacement, product
from struct import pack

FACES = range(1, 7)
ROLLS = tuple(combinations_with_replacement(FACES, 2))
WEIGHTS = tuple(1 if a == b else 2 for a, b in ROLLS)
Board = tuple[int, ...]
Actions = tuple[Board, ...]
Graph = dict[Board, tuple[Actions, ...]]


def boards(limit: int) -> list[Board]:
    positions = (s for n in range(limit + 1)
                 for s in combinations_with_replacement(FACES, n))
    return sorted(positions, key=lambda s: (sum(s), s))


@cache
def play_die(s: Board, die: int) -> Actions:
    if not s:
        return ((),)  # The turn already ended.
    if die > s[-1]:
        return (s[:-1],)  # Overshoot can take only the farthest checker.
    result = []
    for i, distance in enumerate(s):
        if distance < die or (i and distance == s[i - 1]):
            continue
        left = s[:i] + s[i + 1:]
        if distance > die:
            left = tuple(sorted(left + (distance - die,)))
        result.append(left)
    return tuple(result)


def successors(s: Board, a: int, b: int) -> Actions:
    if not s:
        return ()
    # Every die can be played until the board empties. When only one die
    # can be played, using the larger die also gives the sole empty child.
    orders = ((a,) * 4,) if a == b else ((a, b), (b, a))
    children = set()
    for order in orders:
        frontier = {s}
        for die in order:
            frontier = {child for p in frontier for child in play_die(p, die)}
        children.update(frontier)
    if not children or any(sum(c) >= sum(s) for c in children):
        raise ValueError(f"Missing or nondecreasing successor for {s} on {(a, b)}")
    return tuple(sorted(children))


def one_sided(states: list[Board], graph: Graph):
    """Compute completion-time distributions when minimizing expected rolls."""
    means = {(): Fraction(0)}
    pmf = {(): (Fraction(1),)}
    greedy = {}
    for p in states[1:]:
        choices = []
        for row in graph[p]:
            least = min(means[c] for c in row)
            best = {c for c in row if means[c] == least}
            if len({pmf[c] for c in best}) != 1:
                raise ValueError(f"Minimum-roll tie needs a distribution rule at {p}")
            choices.append(best)
        greedy[p] = choices
        children = [pmf[next(iter(best))] for best in choices]
        mass = [Fraction(0)] * (1 + max(map(len, children)))
        for weight, child in zip(WEIGHTS, children):
            for turn, probability in enumerate(child, start=1):
                mass[turn] += weight * probability / 36
        if sum(mass) != 1:
            raise ValueError(f"Incomplete distribution for {p}")
        pmf[p] = tuple(mass)
        means[p] = sum(turn * prob for turn, prob in enumerate(mass))

    # After the selected play the opponent rolls first. Our completion time
    # has to be strictly smaller. An already empty child wins immediately.
    static = {}
    for q in states[1:]:
        survival = [1 - x for x in accumulate(pmf[q])]
        static[q] = {
            c: sum(a * b for a, b in zip(pmf[c], survival)) for c in states
        }
    return greedy, static


def encode_actions(row: Actions, ids: dict[Board, int]) -> bytes:
    children = sorted(ids[c] for c in row)
    return pack(f"<{len(row) + 1}H", len(row), *children)


def encode_value(value: Fraction) -> bytes:
    """Check the output conversion and the entire exact numerator separately."""
    scaled = value * 36**33
    if scaled.denominator != 1:
        raise ValueError("Value exceeds export precision")
    high, low = divmod(scaled.numerator, 36**11)
    high, middle = divmod(high, 36**11)
    return pack("<d3Q", float(value), high, middle, low)


def solve(states: list[Board], graph: Graph):
    """Solve each pair once and retain every optimum in the parity records."""
    greedy, static = one_sided(states, graph)
    ids = {s: i for i, s in enumerate(states)}
    live = states[1:]
    values = {p: {(): Fraction(0)} for p in live}
    values[()] = {q: Fraction(1) for q in live}  # Both-empty has no entry.
    records = {}
    three, four = [0, 0, 0], [0, 0, 0]
    pairs = sorted(product(live, repeat=2), key=lambda pq: sum(pq[0]) + sum(pq[1]))
    for p, q in pairs:
        loss = Fraction(0)
        reply = values[q]
        ranking = static[q]
        rows = bytearray()
        for k, children in enumerate(graph[p]):
            lowest = min(reply[c] for c in children)
            best = tuple(c for c in children if reply[c] == lowest)
            loss += WEIGHTS[k] * lowest
            rows.extend(encode_actions(best, ids))
            if len(children) == 1:
                continue

            # A disagreement requires disjoint optimal sets, so a harmless
            # choice among ties cannot count against either baseline.
            min_error = greedy[p][k].isdisjoint(best)
            highest = max(ranking[c] for c in children)
            dist_error = all(ranking[c] != highest for c in best)
            four[0] += 1
            four[1] += min_error
            four[2] += dist_error
            if len(p) <= 3 and len(q) <= 3:
                three[0] += 1
                three[1] += min_error
                three[2] += dist_error
            if ROLLS[k] == (1, 1) and p == (6, 6, 6, 6) and q == (1, 3, 3, 3):
                preferred = tuple(c for c in children if ranking[c] == highest)
                if (best != ((4, 4, 6, 6),) or preferred != ((5, 5, 5, 5),)
                        or reply[preferred[0]] - lowest != Fraction(11579, 3359232)):
                    raise ValueError("Incorrect four-sixes distribution counterexample")

        value = 1 - loss / 36
        if not 0 <= value <= 1:
            raise ValueError(f"Invalid win probability at {p}, {q}")
        values[p][q] = value
        records[p, q] = encode_value(value) + rows
    return three + four, records


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", action="store_true", help="write LRP2 to stdout")
    args = parser.parse_args()
    six, four = boards(6), boards(4)
    graph = {s: tuple(successors(s, a, b) for a, b in ROLLS) for s in six}
    arcs = [sum(len(row) for s in states for row in graph[s]) for states in (four, six)]
    if (len(four), len(six), *arcs) != (210, 924, 10504, 69022):
        raise ValueError(f"Unexpected state or transition counts: {len(four)}, {len(six)}, {arcs}")
    counts, records = solve(four, graph)
    if counts != [73289, 371, 0, 545699, 11074, 157]:
        raise ValueError(f"Unexpected policy counts: {counts}")
    if args.binary:
        write = sys.stdout.buffer.write
        write(pack("<4s6I", b"LRP2", *counts))
        ids = {s: i for i, s in enumerate(six)}
        for s in six:
            write(bytes(s.count(face) for face in FACES))
            for row in graph[s]:
                write(encode_actions(row, ids))
        for s in four:
            write(bytes(s.count(face) for face in FACES))
        for pair in product(four[1:], repeat=2):
            write(records[pair])
    else:
        print(f"Four checkers: {len(four)} states, {arcs[0]} arcs, {len(records)} live pairs")
        print(f"Six checkers: {len(six)} states, {arcs[1]} arcs")
        print("Limit  Non-forced decisions  Min-roll disagreements  Distribution errors")
        for limit, (n, m, d) in zip((3, 4), (counts[:3], counts[3:])):
            print(f"{limit:5}  {n:20}  {m:22}  {d:19}")


if __name__ == "__main__":
    main()
