#!/usr/bin/env python3
"""Works out the numbers in the README from one line per task (osworld.csv, sentinelbench.csv, lab-robot.csv).
numbers.py prints them; numbers.py --check ends with 1 if the README says anything else."""
import csv, pathlib, sys

HERE = pathlib.Path(__file__).resolve().parent


def read(name):
    with open(HERE / name, encoding='utf-8') as f:
        return list(csv.DictReader(f))


def mean(rows, column):
    return sum(float(row[column]) for row in rows) / len(rows)


def table():
    osworld, sentinel, lab = read('osworld.csv'), read('sentinelbench.csv'), read('lab-robot.csv')
    timed = [row for row in osworld if row['timed'] == '1']
    a, b = mean(timed, 'seconds_normal'), mean(timed, 'seconds_timechamber')
    c, d = mean(sentinel, 'seconds_normal'), mean(sentinel, 'seconds_timechamber')
    lines = [
        '| | Normal speed | Timechamber | Faster | Result |',
        '|---|---|---|---|---|',
        f'| [OSWorld](docs/benchmarks.md#osworld), {len(osworld)} office tasks | {a:.0f} s a task | **{b:.0f} s** | **{a / b:.1f}x** | '
        f'score {100 * mean(osworld, "score_normal"):.1f}% and {100 * mean(osworld, "score_timechamber"):.1f}% |',
        f'| [SentinelBench](docs/benchmarks.md#sentinelbench), {len(sentinel)} tasks of watching websites | {c:.0f} s a task | **{d:.0f} s** | **{c / d:.1f}x** | '
        f'{sum(int(row["passed_normal"]) for row in sentinel)} and {sum(int(row["passed_timechamber"]) for row in sentinel)} passed |']
    for row in lab:
        asked, took = float(row['seconds_by_its_own_clock']), float(row['seconds_in_reality'])
        # Nobody waited four days for this: the star says that the time is the one by the robot's own clock.
        normal = f'{float(row["seconds_at_normal_speed"]) / 60:.0f} min' if row['seconds_at_normal_speed'] else f'{asked / 3600:.0f} hours*'
        now = f'{took / 60:.0f} min' if took > 120 else f'{took:.0f} s'
        lines.append(f'| [Lab robot](docs/benchmarks.md#lab-robot), {row["experiment"]} | {normal} | **{now}** | **{asked / took:.0f}x** | all {row["steps"]} steps done |')
    return '\n'.join(lines)


if __name__ == '__main__':
    said = table()
    if '--check' in sys.argv:
        if said not in (HERE.parent / 'README.md').read_text(encoding='utf-8'):
            sys.exit('README.md does not say what the records say:\n' + said)
        print('README.md says what the records say')
    else:
        print(said)
