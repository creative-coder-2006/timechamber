#!/usr/bin/env python3
"""Works out the README's tables from the records beside this file, which have one line per task, experiment or server.
numbers.py prints them; numbers.py --check ends with 1 if the README says anything else."""
import csv, pathlib, sys

HERE = pathlib.Path(__file__).resolve().parent


def read(name):
    with open(HERE / name, encoding='utf-8') as f:
        return list(csv.DictReader(f))


def mean(rows, column):
    return sum(float(row[column]) for row in rows) / len(rows)


def total(rows, column):
    return sum(float(row[column]) for row in rows)


def timed():
    """OSWorld without the two tasks whose screenshots stalled at normal speed: they count for the score, not for the time."""
    return [row for row in read('osworld.csv') if row['timed'] == '1']


def results():
    osworld, sentinel, lab = read('osworld.csv'), read('sentinelbench.csv'), read('lab-robot.csv')
    a, b = mean(timed(), 'seconds_normal'), mean(timed(), 'seconds_timechamber')
    c, d = mean(sentinel, 'seconds_normal'), mean(sentinel, 'seconds_timechamber')
    yield '| | Normal speed | Timechamber | Faster | Result |'
    yield '|---|---|---|---|---|'
    yield (f'| [OSWorld](docs/benchmarks.md#osworld), {len(osworld)} office tasks | {a:.0f} s a task | **{b:.0f} s** | **{a / b:.1f}x** | '
           f'score {100 * mean(osworld, "score_normal"):.1f}% and {100 * mean(osworld, "score_timechamber"):.1f}% |')
    yield (f'| [SentinelBench](docs/benchmarks.md#sentinelbench), {len(sentinel)} tasks of watching websites | {c:.0f} s a task | **{d:.0f} s** | **{c / d:.1f}x** | '
           f'{total(sentinel, "passed_normal"):.0f} and {total(sentinel, "passed_timechamber"):.0f} passed |')
    for row in lab:
        asked, took = float(row['seconds_by_its_own_clock']), float(row['seconds_in_reality'])
        # Nobody waited four days for this: the star says that the time is the one by the robot's own clock.
        normal = f'{float(row["seconds_at_normal_speed"]) / 60:.0f} min' if row['seconds_at_normal_speed'] else f'{asked / 3600:.0f} hours*'
        now = f'{took / 60:.0f} min' if took > 120 else f'{took:.0f} s'
        yield f'| [Lab robot](docs/benchmarks.md#lab-robot), {row["experiment"]} | {normal} | **{now}** | **{asked / took:.0f}x** | all {row["steps"]} steps done |'


def savings():
    """What the same work takes from beginning to end, one task after another."""
    yield '| The same work | Normal speed | Timechamber | You save |'
    yield '|---|---|---|---|'
    for name, rows in ((f'{len(timed())} office tasks by a live AI', timed()), (f'{len(read("sentinelbench.csv"))} website tasks by a live AI', read('sentinelbench.csv'))):
        a, b = total(rows, 'seconds_normal') / 3600, total(rows, 'seconds_timechamber') / 3600
        yield f'| {name} | {a:.1f} hours | **{b:.1f} hours** | **{a - b:.1f} hours**, {100 * (1 - b / a):.0f}% |'
    days = read('lab-robot.csv')[-1]
    a, b = float(days['seconds_by_its_own_clock']) / 3600, float(days['seconds_in_reality']) / 3600
    yield f'| {days["experiment"]} of a lab robot | {a:.0f} hours* | **{b:.1f} hours** | **{(a - b) / 24:.0f} days**, {100 * (1 - b / a):.0f}% |'


def money():
    """What the times above mean for a bill. The first two lines are calculated from them, the third is from boxd's meter."""
    card, side_by_side, server = 5.56, 10, {row['how']: row for row in read('lab-robot-server.csv') if row['usd_per_hour_by_boxds_meter']}
    yield '| What you pay for | Normal speed | Timechamber | You save |'
    yield '|---|---|---|---|'
    for name, rows in ((f'**A graphics card by the hour**, such as our H100 at ${card}: 1,000 website tasks, ten at a time', read('sentinelbench.csv')), ('The same card: 1,000 office tasks, ten at a time', timed())):
        a, b = (1000 * mean(rows, 'seconds_' + speed) / side_by_side / 3600 * card for speed in ('normal', 'timechamber'))
        yield f'| {name} | ${a:.0f} | **${b:.0f}** | **{100 * (1 - b / a):.0f}%**, calculated |'
    days = float(read('lab-robot.csv')[-1]['seconds_by_its_own_clock']) / 3600
    a, b = (days * float(server[how]['usd_per_hour_by_boxds_meter']) / float(server[how]['lab_hours_per_hour']) for how in ('normal speed', 'Timechamber'))
    yield f'| **What a server uses**, by boxd\'s own meter: a four-day lab experiment | ${a:.2f} | **${b:.2f}** | **{100 * (1 - b / a):.0f}%**, measured |'
    yield '| **An AI\'s tokens** | the same | the same | nothing: it thinks as much as before |'


def film():
    """The filmed task, whose every second is in one-task.csv."""
    a, b = (max(float(row['end']) for row in read('one-task.csv') if row['speed'] == speed) for speed in ('normal speed', 'Timechamber'))
    yield f'**{a:.0f} s at normal speed, {b:.0f} s with Timechamber.**'


def proof():
    rows = read('rounds.csv')
    of = lambda rows, column: sum(int(row[column]) for row in rows)
    yield '| | Rounds right | Questions answered | A clock went back |'
    yield '|---|---|---|---|'
    for name, some in (("GitHub's 12 servers, virtax 0.1.26 and 0.1.23", [r for r in rows if r['where'].startswith('GitHub') and r['network_rule'] == 'on']),
                       ('A rented server, virtax 0.1.23', [r for r in rows if r['where'] == 'a rented server' and r['network_rule'] == 'on']),
                       ('Both, with the network rule switched off', [r for r in rows if r['network_rule'] == 'off'])):
        yield (f'| {name} | **{of(some, "rounds_right")} of {of(some, "rounds")}** | {of(some, "questions_answered"):,} of {of(some, "questions"):,} | '
               f'{of(some, "clock_went_back")} times in {of(some, "looks_at_the_clock"):,} looks |')


if __name__ == '__main__':
    readme, wrong = (HERE.parent / 'README.md').read_text(encoding='utf-8'), []
    for table in (film, results, savings, money, proof):
        said = '\n'.join(table())
        if '--check' not in sys.argv:
            print(said, end='\n\n')
        elif said not in readme:
            wrong.append(said)
    rounds = [row for row in read('rounds.csv') if row['network_rule'] == 'on']
    badge = f'random_rounds_right-{total(rounds, "rounds_right"):.0f}_of_{total(rounds, "rounds"):.0f}-'
    if '--check' in sys.argv and badge not in readme:
        wrong.append(badge)
    if wrong:
        sys.exit('README.md does not say what the records say:\n' + '\n\n'.join(wrong))
    if '--check' in sys.argv:
        print('README.md says what the records say')
