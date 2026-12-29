"""What must hold of a trip, whatever time was skipped in it. The limits are the same with Timechamber and without."""

EARLY = .001     # a nap or an answer may come this much too early, for rounding
LATE = .5        # a nap may end this much too late: the machine shares its server with others
ANSWER = 1.5     # an answer may take this much longer than the server outside waited
STEP = .05       # the date and the stopwatch may differ this much over one step


def faults(trip):
    """Everything that is wrong with a trip, in words; nothing for one that is right."""
    found = []
    for step in trip['steps']:
        kind, asked, took = step['kind'], step['asked'], step['took']
        if step['error'] or not step['ok']:
            found.append(f'{kind}: failed after {took:.3f} s: {step["error"] or "not what it should be"}')
        elif kind == 'nap' and took < asked - EARLY:
            found.append(f'nap: {took:.4f} s instead of {asked:.4f} s, too short')
        elif kind == 'nap' and took > asked + LATE:
            found.append(f'nap: {took:.3f} s instead of {asked:.3f} s, too long')
        elif kind == 'ask' and not asked - EARLY <= took <= asked + ANSWER:
            found.append(f'ask: an answer due after {asked:.3f} s came after {took:.3f} s')
        if abs(step['date'] - took) > STEP:
            found.append(f'{kind}: the date says {step["date"]:.3f} s, the stopwatch {took:.3f} s')
    if trip['clocks']['back']:
        found.append(f'clock: went back {trip["clocks"]["back"]} times')
    if trip['clocks']['apart']:
        found.append(f'clock: date and stopwatch were apart {trip["clocks"]["apart"]} times')
    if not trip['clocks']['looks']:
        found.append('clock: nobody looked')
    return found


def count(trips):
    """The totals of several trips, for the table."""
    steps = [step for trip in trips for step in trip['steps']]
    late = sorted(step['took'] - step['asked'] for step in steps if step['kind'] == 'nap')
    asks = [step for step in steps if step['kind'] == 'ask']
    return dict(
        rounds=len(trips), right=sum(not faults(trip) for trip in trips), steps=len(steps),
        asked=len(asks), answered=sum(bool(step['ok']) for step in asks),
        looks=sum(trip['clocks']['looks'] for trip in trips), back=sum(trip['clocks']['back'] for trip in trips),
        lived=sum(trip['lived'] for trip in trips), took=sum(trip.get('real', 0) for trip in trips),
        late=late[len(late) // 2] if late else 0, latest=late[-1] if late else 0)
