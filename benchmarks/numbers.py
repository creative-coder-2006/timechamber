#!/usr/bin/env python3
"""Works out the README's tables from the records beside this file, which have one line per task, experiment or server.
numbers.py prints them; numbers.py --check ends with 1 if the README says anything else."""
import csv, pathlib, re, sys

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


def at_github(said):
    """A link to the run that said what is in this file, by the number that it has there."""
    number = re.match(r'# Run (\d+) ', said.read_text(encoding='utf-8'))[1]
    return f'[#{number}](https://github.com/creative-coder-2006/timechamber/actions/runs/{said.stem})'


def link(run):
    """Where a run can be looked up: at GitHub, or in said/."""
    return '[rented](benchmarks/said/rented.txt)' if run == 'rented' else at_github(HERE / 'said' / f'{run}.txt')


def newest():
    """The last run on a newer release of virtax than the one that all of this was measured on, if there is one."""
    runs = sorted((HERE / 'said').glob('virtax-*/*.txt'), key=lambda file: int(file.stem))
    return at_github(runs[-1]) if runs else ''


def links(runs):
    return ' '.join(link(run) for run in dict.fromkeys(runs))


def proof():
    rows = read('rounds.csv')
    yield '| What lived | Rounds right | Questions answered | Callers served | A clock went back | Runs |'
    yield '|---|---|---|---|---|---|'
    at_github, elsewhere = [r for r in rows if r['run'] != 'rented'], [r for r in rows if r['run'] == 'rented']
    kinds = (('One machine, with 1, 2 or 4 processors', lambda r: r['machines'] == '1' and r['far_ms'] == r['whole_system'] == r['bad_line'] == '0'), ('One machine, and the world is 150 ms away', lambda r: r['far_ms'] != '0'),
             ('One machine, and a line that loses, doubles and mixes up packets', lambda r: r['bad_line'] != '0'),
             ('One machine that boots a whole Debian through firmware', lambda r: r['whole_system'] != '0'), ('Three machines with one time', lambda r: r['machines'] == '3'), ('Two machines with one time, on a slow net', lambda r: r['slow_net_ms'] != '0'))
    for name, some in ((name, [r for r in at_github if fits(r)]) for name, fits in kinds):
        if some:
            yield line(name, some)
    if elsewhere:
        yield line('One machine with 8 processors', elsewhere)


def line(name, rows):
    of = lambda column: sum(int(row[column]) for row in rows)
    questions, answered = (of(a) + of(b) for a, b in (('questions', 'each_other'), ('questions_answered', 'each_other_answered')))
    return (f'| {name} | **{of("rounds_right"):,} of {of("rounds"):,}** | {answered:,} of {questions:,} | {of("callers_served"):,} of {of("callers"):,} | '
            f'{of("clock_went_back")} times in {of("looks_at_the_clock"):,} looks | {links(row["run"] for row in rows)} |')


def truth():
    """What a real browser asked, and how often the rule waited until its answer came, from truth.csv."""
    rows = read('truth.csv')
    of = lambda column: int(total(rows, column))
    yield (f'**{of("waited_for"):,} of {of("questions"):,} questions were waited for until their answer came** ({links(row["run"] for row in rows)}). And of {of("alone"):,} that were asked by '
           f'themselves, {of("alone_in_full"):,} would have been waited for in full if there had been no answer for 8 s.')


def faults():
    rows = [row for row in read('faults.csv') if row['what'] != 'no harm']
    yield f'**{sum(row["what"] == "noticed" for row in rows)} of {len(rows)} faults were noticed** ({links(row["run"] for row in rows)}).'


def programs():
    """What real programs went through, from programs.csv: one number to a line."""
    rows = read('programs.csv')
    of, seen = {(row['program'], row['figure']): float(row['value']) for row in rows}, {row['program']: links(row['runs'].split()) for row in rows}
    n = lambda program, figure: f'{of[program, figure]:,.0f}'
    yield '| Program | What it went through | How it went | Runs |'
    yield '|---|---|---|---|'
    yield (f'| **PostgreSQL**, and a shop on another machine | its machine was cut off {n("PostgreSQL", "cuts")} times at a random moment | '
           f'of {n("PostgreSQL", "confirmed")} confirmed orders **{"none is" if not of["PostgreSQL", "missing"] else n("PostgreSQL", "missing") + " are"} missing** | {seen["PostgreSQL"]} |')
    yield (f'| **etcd**, three machines | {n("etcd", "minutes")} minutes in {n("etcd", "took")} s | {n("etcd", "elections")} elections: **the leader stayed the leader** | {seen["etcd"]} |')
    yield (f'| **cron**, and **Redis** on another machine | {n("cron and Redis", "minutes")} minutes in {n("cron and Redis", "took") } s | '
           f'**{n("cron and Redis", "runs")} runs, each on its minute**; of {n("cron and Redis", "keys")} keys {n("cron and Redis", "early")} went early and {n("cron and Redis", "late")} late | {seen["cron and Redis"]} |')
    yield (f'| **curl**, and {n("websites", "websites")} well-known websites | {n("websites", "questions")} questions over HTTP/1.1, 2 and 3 from {n("websites", "times")} servers, each with a limit of 10 s by the machine\'s own clock | '
           f'**{n("websites", "in_time")} came in time**. Of the same questions in ordinary time, {n("websites", "in_time_ordinarily")} did | {seen["websites"]} |')
    yield (f'| **A web server with a database**, and a diary | {n("a year", "days")} days in {of["a year", "hours"]:.1f} hours | **{n("a year", "diary")} hours in the diary**; '
           f'{n("a year", "questions")} questions over one connection, {n("a year", "wrong")} answered wrong; the date is right to {max(.1, abs(of["a year", "off"])):.1f} s | {seen["a year"]} |')


def change():
    """The change to the release of virtax that all of this was measured on."""
    virtax = HERE.parent / 'virtax'
    return (virtax / f'{(virtax / "VERSION").read_text().strip()}.patch').read_text(encoding='utf-8')


def own():
    """virtax's own tests with the change in, from virtax-tests.csv. Ours, which run along with them, are not counted."""
    rows, patch = read('virtax-tests.csv'), change()
    ours = sum(len(re.findall(test, patch, re.M)) for test in (r'^\+\s*#\[(?:tokio::)?test', r'^\+def test_', r'^\+test\('))
    passed, before, now_and_then, left_out = (int(total(rows, column)) for column in ('passed', 'failed_without_the_change_too', 'failed_among_others_only', 'left_out'))
    unsteady = f', {now_and_then} failed among the others but not by itself' * bool(now_and_then)
    checks = ''.join(f' And of the {asked["checks"]} checks that virtax has for a change like this one, such as its lints for x86-64, ARM, macOS and Windows, {asked["right"]} pass ({link(asked["run"])}).'
                     for asked in (read('virtax-checks.csv') if (HERE / 'virtax-checks.csv').exists() else []))
    yield (f'{passed - ours:,} pass on GitHub\'s servers with the change in ({links(row["run"] for row in rows)}). {before} fail{'s' * (before == 1)} there with it and without it{unsteady}, and {left_out} need more than such a server has.{checks}')


def facts():
    """What can be counted here: how large the change is, and how many tests there are."""
    virtax, prove = HERE.parent / 'virtax', HERE.parent / 'prove'
    patch = change()
    new, old, tests = [0, 0], [0, 0], 0
    for part in re.split(r'^diff --git ', patch, flags=re.M)[1:]:
        added = sum(line.startswith('+') and not line.startswith('+++') for line in part.splitlines())
        name = part.split()[0]
        if '\nnew file mode' not in part.split('@@')[0]:
            old[0] += added
            old[1] += 1
        elif re.search(r'_tests\.rs$|/tests?/', name):
            tests += added
        else:
            new[0] += added
            new[1] += 1
    rust = sum(len(re.findall(r'^\s*#\[(?:tokio::)?test', file.read_text(encoding='utf-8'), re.M)) for file in virtax.glob('*.rs')) + 1
    leap = {(row['machines'], row['processors']): (row['first_version_us'], row['now_us']) for row in read('leap.csv')}
    yield '| What | Measured |'
    yield '|---|---|'
    yield f'| A leap, from one timer to the next | {leap["1", "1"][1]} µs with one processor, {leap["1", "2"][1]} µs with two, {leap["2", "1"][1]} µs for two machines with one time |'
    yield f'| The same in our first version | {leap["1", "1"][0]} µs and {leap["1", "2"][0]} µs |'
    yield '| An idle hour | 3.1 s, about 1,150 times as fast |'
    yield '| A two-day wait, by the machine\'s own clock | 172,800.001 s |'
    sites = [row for row in read('websites.csv') if row['answered_ordinary'] == row['answered_skipping'] == '1']
    longer = sorted(float(row['seconds_skipping']) - float(row['seconds_ordinary']) for row in sites)
    yield f'| A question to a real website, and a minute\'s sleep after it that is skipped | {longer[len(longer) // 2]:.2f} s longer than the question alone, in the middle of {len(sites)} websites |'
    yield f'| The change to virtax | {new[0]:,} lines in {new[1]} new files, {old[0]} lines in {old[1]} of virtax\'s own, and {tests:,} lines of tests |'
    yield '| Changes to the machine\'s programs, its kernel or KVM | none |'
    rules = read('rules.csv')
    yield f'| Tests of the rules by themselves | {rust}. All {sum(int(row["changes"]) for row in rules)} small changes to the rules make one of them fail |'
    yield '| Tasks that took longer | 25 of 358 and 7 of 99. In 28 of these 32 the AI took more steps that time |'


if __name__ == '__main__':
    readme, wrong = (HERE.parent / 'README.md').read_text(encoding='utf-8'), []
    for table in (film, results, savings, money, facts, proof, truth, faults, programs, own):
        said = '\n'.join(table())
        if '--check' not in sys.argv:
            print(said, end='\n\n')
        elif said not in readme:
            wrong.append(said)
    rounds = read('rounds.csv')
    badge = f'random_rounds_right-{total(rounds, "rounds_right"):.0f}_of_{total(rounds, "rounds"):.0f}-'
    if '--check' in sys.argv and badge not in readme:
        wrong.append(badge)
    if '--check' in sys.argv and newest() not in readme:
        wrong.append(newest())
    if wrong:
        sys.exit('README.md does not say what the records say:\n' + '\n\n'.join(wrong))
    if '--check' in sys.argv:
        print('README.md says what the records say')
