#!/usr/bin/env python3
"""Makes the records rounds.csv, programs.csv, truth.csv, rules.csv, faults.csv, virtax-tests.csv and virtax-checks.csv of what
the tests in prove/ said at their end. That is kept word for word in said/: a file for each run on GitHub, and rented.txt for
the servers that were rented. In its folders is what they said of an older version, or on another release of virtax. It does
not count.
  gather.py            makes the records anew
  gather.py --check    ends with 1 if they are not what said/ says
  gather.py RUN...     fetches what runs on GitHub said into said/ first. They say it on their pages, for everybody to see
"""
import csv, io, json, os, pathlib, re, sys, urllib.request

HERE = pathlib.Path(__file__).resolve().parent
API = 'https://api.github.com/repos/creative-coder-2006/timechamber/'
ROUNDS = re.compile(r'^live, (?P<machines>\d+) machines?(?: with one time)?, (?P<processors>\d+) processors?(?: each)?(?:, a whole (?P<whole_system>system)(?: each)?)?(?:, the world (?P<far_ms>\d+) ms away)?(?:, a net (?P<slow_net_ms>\d+) ms slower)?(?P<bad_line>, over a bad line)?: '
                    r'(?P<rounds_right>\d+) of (?P<rounds>\d+) rounds right, (?P<steps>\d+) steps, (?P<questions_answered>\d+) of (?P<questions>\d+) questions answered, '
                    r'(?:(?P<each_other_answered>\d+) of (?P<each_other>\d+) to each other, )?(?:(?P<callers_served>\d+) of (?P<callers>\d+) callers from outside served, )?'
                    r'a clock went back (?P<clock_went_back>\d+) times in (?P<looks_at_the_clock>\d+) looks, (?P<seconds_lived>\d+) s lived in (?P<seconds_taken>\d+) s, '
                    r'naps late by (?P<nap_late_ms_middle>[\d.]+) ms in the middle and (?P<nap_late_ms_most>[\d.]+) ms at most', re.M)
COLUMNS = ['run', 'machines', 'processors', 'whole_system', 'far_ms', 'slow_net_ms', 'bad_line', 'rounds', 'rounds_right', 'steps', 'questions', 'questions_answered', 'each_other', 'each_other_answered',
           'callers', 'callers_served', 'looks_at_the_clock', 'clock_went_back', 'seconds_lived', 'seconds_taken', 'nap_late_ms_middle', 'nap_late_ms_most']
TRUTH = re.compile(r'^over (?P<over>HTTP/2 and older|HTTP/3): (?P<questions>\d+) questions in (?P<conversations>\d+) conversations, (?P<waited_for>\d+) waited for until the answer came; '
                   r'of (?P<alone>\d+) asked by themselves (?P<alone_in_full>\d+) would have been for 8 s; of (?P<seconds_waited>\d+) s waited (?P<seconds_for_nothing>\d+) for nothing$', re.M)
CHECKS = re.compile(r"^virtax's own checks: (?P<right>\d+) of (?P<checks>\d+) right$", re.M)
RULE = re.compile(r'^(?P<rule>leap|talk|sealed|pings|group): (?P<noticed>\d+) of (?P<changes>\d+) changes noticed$', re.M)
FAULT = re.compile(r'^(?P<what>noticed|NOT NOTICED|no harm) +(?P<fault>[\w-]+): (?P<words>.*?): (?P<said>.*) \((?P<seconds>\d+) s\)$', re.M)
# What is said of each program. Several lines of PostgreSQL's and of the websites' are added up. Of the others the last one
# counts, and of the years the longest.
PROGRAMS = {
    'PostgreSQL': r'database: right: (?P<cuts>\d+) times cut off in the middle, (?P<confirmed>\d+) orders confirmed in [\d.]+ hours of the shop, (?P<missing>none) missing',
    'etcd': r'cluster: right: (?P<minutes>\d+) minutes with one time in (?P<took>\d+) s, \d+ times as fast: (?P<elections>\d+) elections',
    'cron and Redis': r'calendar: right: \d+ days in (?P<took>\d+) s: cron ran (?P<runs>\d+) times in (?P<minutes>\d+) minutes, 0 times not a minute after the time before; of (?P<keys>\d+) keys (?P<early>\d+) went early and (?P<late>\d+) late',
    'a year': r"year: right: (?P<days>\d+) days in (?P<hours>[\d.]+) hours: (?P<diary>\d+) hours in the diary, \d+ of them a full one after the one before; (?P<questions>\d+) questions, (?P<wrong>\d+) answered wrong, all over 1 connection; the date is off by (?P<off>-?[\d.]+) s",
    'websites': r'web: \w+: (?P<websites>\d+) websites and .*? waits were skipped (?P<in_time>\d+) of these (?P<questions>\d+) answers came at once, \d+ when asked again and \d+ not; in ordinary time (?P<in_time_ordinarily>\d+) came'}


def said():
    """What each run said, the oldest first, and before them all what the rented servers did."""
    files = sorted((HERE / 'said').glob('*.txt'), key=lambda file: (file.stem.isdigit(), file.stem.zfill(20)))
    return {file.stem: file.read_text(encoding='utf-8') for file in files}


def rounds(runs):
    for run, text in runs.items():
        for one in ROUNDS.finditer(text):
            row = one.groupdict(default=0)
            yield dict(row, run=run, **{what: int(bool(row[what])) for what in ('whole_system', 'bad_line')})


def programs(runs):
    for program, says in PROGRAMS.items():
        found = [(run, {k: 0. if v == 'none' else float(v) for k, v in one.groupdict().items() if v}) for run, text in runs.items() for one in re.finditer(says, text)]
        if not found:
            continue
        if program == 'PostgreSQL':
            of = {k: sum(one[k] for _, one in found) for k in found[0][1]}
        elif program == 'websites':
            of = dict(websites=found[0][1]['websites'], times=len(found), **{k: sum(one[k] for _, one in found) for k in ('questions', 'in_time', 'in_time_ordinarily')})
        else:
            found = [max(found, key=lambda one: one[1]['days'])] if program == 'a year' else found[-1:]
            of = found[0][1]
        for figure, value in of.items():
            yield dict(program=program, figure=figure, value=f'{value:g}' if value < 1e5 else f'{value:.0f}', runs=' '.join(dict.fromkeys(run for run, _ in found)))


def faults(runs):
    """Of the last run that tried them all."""
    for run, text in reversed(runs.items()):
        if found := [dict(one.groupdict(), run=run) for one in FAULT.finditer(text)]:
            return found
    return []


def tests(runs):
    """virtax's own, of the last run that tells which program or client they are of."""
    for run, text in reversed(runs.items()):
        found = []
        for of, lines in re.findall(r'^## virtax \((.*?)\)\n((?:(?!## ).*\n)*)', text, re.M):
            passed, _, left_out = map(int, re.search(r'(\d+) passed, (\d+) failed, (\d+) need more', lines).groups())
            alone, before = (len(re.findall(r'\S+', match[1])) if (match := re.search(rf'^{words}: *(.*)$', lines, re.M)) else 0 for words in ('Failing among the others, but not by itself', 'Failing in virtax as it is, too'))
            found.append(dict(of=of, passed=passed, failed_without_the_change_too=before, failed_among_others_only=alone, left_out=left_out, run=run))
        for client, passed in re.findall(r'^the (\w+) client: (\d+) passed', text, re.M):
            found.append(dict(of=f'the {client} client', passed=passed, failed_without_the_change_too=0, failed_among_others_only=0, left_out=0, run=run))
        if found:
            return found
    return []


def truth(runs):
    for run, text in runs.items():
        for one in TRUTH.finditer(text):
            yield dict(run=run, **one.groupdict())


def checks(runs):
    """What virtax asks of whoever changes it, of the last run that looked."""
    for run, text in reversed(runs.items()):
        if found := CHECKS.search(text):
            return [dict(checks=found['checks'], right=found['right'], run=run)]
    return []


def rules(runs):
    """Of the last run that changed them all in every small way."""
    for run, text in reversed(runs.items()):
        if found := [dict(rule=one['rule'], changes=one['changes'], noticed=one['noticed'], run=run) for one in RULE.finditer(text)]:
            return found
    return []


def fetch(run):
    """What a run on GitHub said, job by job, and the folder for it. Whoever is not signed in may ask GitHub sixty times an
    hour, which is enough for one."""
    def ask(what):
        key = {'Authorization': f'Bearer {os.environ["GITHUB_TOKEN"]}'} if 'GITHUB_TOKEN' in os.environ else {}
        with urllib.request.urlopen(urllib.request.Request(API + what, headers={'Accept': 'application/vnd.github+json', **key}), timeout=30) as answer:
            return json.load(answer)
    about, text = ask(f'actions/runs/{run}'), ''
    jobs = [job for page in (1, 2) for job in ask(f'actions/runs/{run}/jobs?per_page=100&page={page}')['jobs']]
    for job in sorted(jobs, key=lambda job: job['name']):
        notes = [note['message'] for note in ask(f'check-runs/{job["id"]}/annotations') if note['title'] == 'said']
        text += f'## {job["name"]}\n' * bool(notes) + ''.join(note + '\n' for note in notes)
    other = re.search(r'on (virtax) ([\d.]+)$', about['display_title'])
    return '-'.join(other.groups()) if other else '', f'# Run {about["run_number"]} of {about["run_started_at"][:10]}, commit {about["head_sha"][:7]}\n{text}'


def main():
    for run in (given := [one for one in sys.argv[1:] if one.isdigit()]):
        folder, text = fetch(run)
        (HERE / 'said' / folder).mkdir(exist_ok=True)
        (HERE / 'said' / folder / f'{run}.txt').write_text(text, encoding='utf-8', newline='\n')
    if set(sys.argv[1:]) - {'--check', *given}:
        sys.exit(__doc__)
    runs, wrong = said(), []
    for name, rows in (('rounds', rounds(runs)), ('programs', programs(runs)), ('truth', truth(runs)), ('rules', rules(runs)), ('faults', faults(runs)), ('virtax-tests', tests(runs)), ('virtax-checks', checks(runs))):
        rows, out = list(rows), io.StringIO()
        if not rows and name != 'rounds':
            continue
        table = csv.DictWriter(out, COLUMNS if name == 'rounds' else list(rows[0]), lineterminator='\n')
        table.writeheader()
        table.writerows(rows)
        file = HERE / f'{name}.csv'
        if '--check' not in sys.argv:
            file.write_text(out.getvalue(), encoding='utf-8', newline='\n')
        elif file.read_text(encoding='utf-8') != out.getvalue():
            wrong.append(file.name)
    if wrong:
        sys.exit(f'not what said/ says: {", ".join(wrong)}. gather.py makes them anew')
    print(f'the records are what {len(runs)} files in said/ say')


if __name__ == '__main__':
    main()
