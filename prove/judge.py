"""What must hold of a trip, whatever time was skipped in it. The limits are the same with Timechamber and without."""

EARLY = .001     # a nap or an answer may come this much too early, for rounding
SOON = .01       # and an answer from outside this much: whenever machines are taken in hand their time stands still for a moment,
                 # and in `held` seconds of a trip it stood still for longer
LATE = .25       # a nap may end this much too late: the machine shares its server with others
ANSWER = 1.5     # an answer may take this much longer than the server waited
WAYS = 12        # and so many times the way there and back, where that is far,
BAD = 7          # and so many seconds, where some of it is lost on the way
STEP = .05       # the date and the stopwatch may differ this much over one step
SHARE = 12       # so many times as long as it worked a step may take: the others want the processors too
FILES = 4        # so many times as long as in ordinary time a file may take whose machine has nothing else to do,
JITTER = .3      # and so many seconds more: other machines use the same disk
SETTLE = .25     # an answer from outside may come this much too early for machines with one time: theirs stands still while it
                 # is found out whether something between them was lost
MIDDLE = .003    # naps may end this much too late in the middle of many
PACE = 30        # a machine that only waits has to live at least this many times as fast,
CALLED = 300     # but every so many seconds as many ways there and back later as an answer, for whoever calls it from far away
TALKING = 5      # and so do several that only tell each other ten times a second that they are still there
DRIFT = .3       # the stopwatch inside may differ this much from what whoever let the machine live says that it lived
APART = .0002    # the clocks of two machines that share one time may be this far apart from one comparison to the next
OVER = .003      # a machine may live this much longer than it was given, in the middle of many times

# What is asked of the world outside, whose time does not stand still when the machine's is made to; and all questions.
OUTSIDE = ('ask', 'sealed', 'parts', 'word', 'load', 'shut', 'ping')
ANSWERED = (*OUTSIDE, 'silence', 'fellow', 'compare')


def faults(trip):
    """Everything that is wrong with a trip, in words; nothing for one that is right."""
    found = []
    longest, held = ANSWER + WAYS * trip.get('far', 0) + BAD * (trip.get('bad', 0) > 0), trip.get('held', 0) + SETTLE * trip.get('together', 0)
    for step in trip['steps']:
        kind, asked, took = step['kind'], step['asked'], step['took']
        if step['error'] or not step['ok']:
            there = trip.get('answered', {})
            when = f' (asked for after {asked:.3f} s, the world gave it after {there[str(step["word"])]})' if str(step.get('word')) in there else ''
            found.append(f'{kind}: failed after {took:.3f} s: {step["error"] or "not what it should be"}{when}')
        elif kind == 'nap' and took < asked - EARLY:
            found.append(f'nap: {took:.4f} s instead of {asked:.4f} s, too short')
        elif kind == 'nap' and took > asked + LATE:
            found.append(f'nap: {took:.3f} s instead of {asked:.3f} s, too long')
        elif kind in ANSWERED and not asked - (SOON + held if kind in OUTSIDE else EARLY) <= took <= asked + longest:
            found.append(f'{kind}: an answer due after {asked:.3f} s came after {took:.3f} s')
        elif kind == 'sums' and took > step.get('worked', took) * SHARE + LATE:
            found.append(f'sums: {took:.3f} s for {step["worked"]:.3f} s of work')
        if abs(step['date'] - took) > STEP:
            found.append(f'{kind}: the date says {step["date"]:.3f} s, the stopwatch {took:.3f} s')
    if trip['clocks']['back']:
        found.append(f'clock: went back {trip["clocks"]["back"]} times')
    if trip['clocks']['apart']:
        found.append(f'clock: date and stopwatch were apart {trip["clocks"]["apart"]} times')
    over = sorted(trip.get('over', []))
    if over and over[len(over) // 2] > OVER:
        found.append(f'span: it lived {over[len(over) // 2]:.3f} s longer than it was given, in the middle of {len(over)} times')
    for drift in trip.get('drift', []):
        if abs(drift) > DRIFT:
            found.append(f'clock: it says {drift:.3f} s more than the machine was let live')
    if trip.get('pace', PACE) < 1 / (1 / PACE + WAYS * trip.get('far', 0) / CALLED):
        found.append(f'pace: it only waited, and lived no more than {trip["pace"]:.1f} times as fast')
    # Ten times a second something goes to the other machine and something comes back, and neither way can be skipped.
    if trip.get('talking', TALKING) < 1 / (1 / TALKING + 10 * 3 * trip.get('slow', 0)):
        found.append(f'pace: they only talked now and then, and lived no more than {trip["talking"]:.1f} times as fast')
    usual, skipped = trip.get('files', (1, 1))
    if skipped > usual * FILES + JITTER:
        found.append(f'files: {skipped:.3f} s for one that takes {usual:.3f} s in ordinary time')
    if trip.get('pings', 3) < 3 and not trip.get('bad'):
        found.append(f'ping: {trip["pings"]} of 3 came back while there was nothing else to do')
    for wrong, took in trip.get('calls', []):
        if wrong != '-':
            found.append(f'call: whoever called from outside got {wrong} after {took} s')
    if not trip['clocks']['looks']:
        found.append('clock: nobody looked')
    return found + apart(trip)


def between(trip):
    """How far each other machine's stopwatch was ahead of this one's: every comparison says between what and what, and one
    number must do for all of them."""
    bounds = {}
    for one in trip.get('compared', []):
        low, high = bounds.get(one['whom'], (float('-inf'), float('inf')))
        bounds[one['whom']] = max(low, one['theirs'] - one['after']), min(high, one['theirs'] - one['before'])
    return bounds


def apart(trip):
    return [f'clock: that of {whom} and this one drifted apart by {(low - high) * 1e6:.0f} us at least'
            for whom, (low, high) in between(trip).items() if low - high > APART]


def together(trips):
    """What is wrong with many trips and shows in none of them by itself: timers go off on time in the middle of many."""
    found = []
    for machine in sorted({trip.get('machine', 0) for trip in trips}):
        late = sorted(step['took'] - step['asked'] for trip in trips if trip.get('machine', 0) == machine for step in trip['steps'] if step['kind'] == 'nap')
        if late and late[len(late) // 2] > MIDDLE:
            found.append(f'naps were late by {late[len(late) // 2] * 1e3:.1f} ms in the middle of {len(late)}')
    return found


def count(trips):
    """The totals of several trips. A round is right if the trip of each machine in it was."""
    steps = [step for trip in trips for step in trip['steps']]
    late = sorted(step['took'] - step['asked'] for step in steps if step['kind'] == 'nap')
    asks = [step for step in steps if step['kind'] in OUTSIDE]
    fellows = [step for step in steps if step['kind'] in ('fellow', 'compare')]
    rounds = {trip.get('round', at) for at, trip in enumerate(trips)}
    return dict(
        rounds=len(rounds), right=len(rounds - {trip.get('round', at) for at, trip in enumerate(trips) if faults(trip)}), steps=len(steps),
        asked=len(asks), answered=sum(bool(step['ok']) for step in asks),
        fellows=len(fellows), heard=sum(bool(step['ok']) for step in fellows),
        calls=sum(len(trip.get('calls', [])) for trip in trips), served=sum(call[0] == '-' for trip in trips for call in trip.get('calls', [])),
        looks=sum(trip['clocks']['looks'] for trip in trips), back=sum(trip['clocks']['back'] for trip in trips),
        lived=sum(trip['lived'] for trip in trips), took=sum(trip.get('real', 0) for trip in trips),
        late=late[len(late) // 2] if late else 0, latest=late[-1] if late else 0)
