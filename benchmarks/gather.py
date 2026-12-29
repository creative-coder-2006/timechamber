#!/usr/bin/env python3
"""Makes records of what the tests in prove/ say at their end, one line for each server and each kind of rounds.
  gather.py WHERE < what they said >> rounds.csv
  gather.py --faults < what prove/faults.py said > faults.csv"""
import csv, re, sys

ROUNDS = re.compile(r'live, (?P<machines>\d+) machines?(?: with one time)?, (?P<processors>\d+) processors?(?: each)?(?:, the world (?P<far_ms>\d+) ms away)?(?:, a net (?P<slow_net_ms>\d+) ms slower)?: '
                    r'(?P<rounds_right>\d+) of (?P<rounds>\d+) rounds right, (?P<steps>\d+) steps, (?P<questions_answered>\d+) of (?P<questions>\d+) questions answered, '
                    r'(?:(?P<each_other_answered>\d+) of (?P<each_other>\d+) to each other, )?(?:(?P<callers_served>\d+) of (?P<callers>\d+) callers from outside served, )?'
                    r'a clock went back (?P<clock_went_back>\d+) times in (?P<looks_at_the_clock>\d+) looks, (?P<seconds_lived>\d+) s lived in (?P<seconds_taken>\d+) s, '
                    r'naps late by (?P<nap_late_ms_middle>[\d.]+) ms in the middle and (?P<nap_late_ms_most>[\d.]+) ms at most')
FAULT = re.compile(r'(?P<what>noticed|NOT NOTICED|no harm) +(?P<fault>[\w-]+): (?P<words>.*?): (?P<said>.*) \((?P<seconds>\d+) s\)$', re.M)
COLUMNS = ['where', 'machines', 'processors', 'far_ms', 'slow_net_ms', 'rounds', 'rounds_right', 'steps', 'questions', 'questions_answered', 'each_other', 'each_other_answered',
           'callers', 'callers_served', 'looks_at_the_clock', 'clock_went_back', 'seconds_lived', 'seconds_taken', 'nap_late_ms_middle', 'nap_late_ms_most']

if __name__ == '__main__':
    text = sys.stdin.read()
    if sys.argv[1:] == ['--faults']:
        out = csv.DictWriter(sys.stdout, ['fault', 'words', 'what', 'said', 'seconds'], lineterminator='\n')
        out.writeheader()
        out.writerows(one.groupdict() for one in FAULT.finditer(text))
    elif len(sys.argv) == 2:
        out = csv.DictWriter(sys.stdout, COLUMNS, lineterminator='\n')
        out.writerows(dict(one.groupdict(default=0), where=sys.argv[1]) for one in ROUNDS.finditer(text))
    else:
        sys.exit(__doc__)
