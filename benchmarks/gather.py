#!/usr/bin/env python3
"""Makes records of what the tests in prove/ say at their end, one line for each server and each kind of rounds.
  gather.py WHERE < what they said >> rounds.csv
  gather.py --faults < what prove/faults.py said > faults.csv
  gather.py --programs < what prove/real.py said, line by line > programs.csv"""
import csv, re, sys

ROUNDS = re.compile(r'live, (?P<machines>\d+) machines?(?: with one time)?, (?P<processors>\d+) processors?(?: each)?(?:, a whole (?P<system>system)(?: each)?)?(?:, the world (?P<far_ms>\d+) ms away)?(?:, a net (?P<slow_net_ms>\d+) ms slower)?: '
                    r'(?P<rounds_right>\d+) of (?P<rounds>\d+) rounds right, (?P<steps>\d+) steps, (?P<questions_answered>\d+) of (?P<questions>\d+) questions answered, '
                    r'(?:(?P<each_other_answered>\d+) of (?P<each_other>\d+) to each other, )?(?:(?P<callers_served>\d+) of (?P<callers>\d+) callers from outside served, )?'
                    r'a clock went back (?P<clock_went_back>\d+) times in (?P<looks_at_the_clock>\d+) looks, (?P<seconds_lived>\d+) s lived in (?P<seconds_taken>\d+) s, '
                    r'naps late by (?P<nap_late_ms_middle>[\d.]+) ms in the middle and (?P<nap_late_ms_most>[\d.]+) ms at most')
FAULT = re.compile(r'(?P<what>noticed|NOT NOTICED|no harm) +(?P<fault>[\w-]+): (?P<words>.*?): (?P<said>.*) \((?P<seconds>\d+) s\)$', re.M)
# What is said of each program. Several lines of PostgreSQL's and of the websites' are added up, of the others the last one
# counts. A line on websites that does not compare with ordinary time is how it was at first.
PROGRAMS = {
    'PostgreSQL': r'database: right: (?P<cuts>\d+) times cut off in the middle, (?P<confirmed>\d+) orders confirmed in [\d.]+ hours of the shop, (?P<missing>none) missing',
    'etcd': r'cluster: right: (?P<minutes>\d+) minutes with one time in (?P<took>\d+) s, \d+ times as fast: (?P<elections>\d+) elections',
    'cron and Redis': r'calendar: right: \d+ days in (?P<took>\d+) s: cron ran (?P<runs>\d+) times in (?P<minutes>\d+) minutes, 0 times not a minute after the time before; of (?P<keys>\d+) keys (?P<early>\d+) went early and (?P<late>\d+) late',
    'a year': r"year: right: (?P<days>\d+) days in (?P<hours>[\d.]+) hours: (?P<diary>\d+) hours in the diary, \d+ of them a full one after the one before; (?P<questions>\d+) questions, (?P<wrong>\d+) answered wrong, all over 1 connection; the date is off by (?P<off>-?[\d.]+) s",
    'websites': r'web: \w+: (?P<websites>\d+) websites and .*? waits were skipped (?P<in_time>\d+) of these (?P<questions>\d+) answers came at once, \d+ when asked again and \d+ not(?:; in ordinary time (?P<in_time_ordinarily>\d+) came)?'}
COLUMNS = ['where', 'machines', 'processors', 'whole_system', 'far_ms', 'slow_net_ms', 'rounds', 'rounds_right', 'steps', 'questions', 'questions_answered', 'each_other', 'each_other_answered',
           'callers', 'callers_served', 'looks_at_the_clock', 'clock_went_back', 'seconds_lived', 'seconds_taken', 'nap_late_ms_middle', 'nap_late_ms_most']

if __name__ == '__main__':
    text = sys.stdin.read()
    if sys.argv[1:] == ['--faults']:
        out = csv.DictWriter(sys.stdout, ['fault', 'words', 'what', 'said', 'seconds'], lineterminator='\n')
        out.writeheader()
        out.writerows(one.groupdict() for one in FAULT.finditer(text))
    elif sys.argv[1:] == ['--programs']:
        out = csv.writer(sys.stdout, lineterminator='\n')
        out.writerow(['program', 'figure', 'value'])
        for program, says in PROGRAMS.items():
            found = [{k: 0. if v == 'none' else float(v) for k, v in one.groupdict().items() if v} for one in re.finditer(says, text)]
            if not found:
                continue
            of = {k: sum(one[k] for one in found) for k in found[0]} if program == 'PostgreSQL' else found[-1]
            if program == 'websites':
                now, first = [one for one in found if 'in_time_ordinarily' in one], found[0]
                of = dict(websites=of['websites'], times=len(now), **{k: sum(one[k] for one in now) for k in ('questions', 'in_time', 'in_time_ordinarily')}, questions_at_first=first['questions'], in_time_at_first=first['in_time'])
            out.writerows([program, figure, f'{value:g}' if value < 1e5 else f'{value:.0f}'] for figure, value in of.items())
    elif len(sys.argv) == 2:
        out = csv.DictWriter(sys.stdout, COLUMNS, lineterminator='\n')
        for one in ROUNDS.finditer(text):
            row = one.groupdict(default=0)
            out.writerow(dict(row, where=sys.argv[1], whole_system=int(bool(row.pop('system')))))
    else:
        sys.exit(__doc__)
