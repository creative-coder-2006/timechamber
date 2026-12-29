#!/usr/bin/env python3
"""Alters the rules that say when time may be skipped, one small change at a time, and runs their tests on each: every
change that alters what a rule does has to be noticed. Needs rustc and nothing else.

  prove/alter.py [--folder virtax] [--rule leap] [--list]

The changes are made by pattern, not by hand: every comparison turned round or moved by one, every "and" made an "or",
every number one more, every "not" and every line left out. A change that no test can notice, because the rule still does the
same, is listed in SAME below with the reason, and has to be there: one that is noticed after all fails too.
"""
import argparse, concurrent.futures, os, pathlib, re, subprocess, sys, tempfile, time

RULES = ('leap', 'talk', 'sealed', 'pings', 'group')
HERE = pathlib.Path(__file__).resolve().parent

# Changes that make no difference to what a rule says: the line, what becomes of it, and why nobody can notice.
SAME = {}

# What is changed into what. Each pattern is tried at every place of a line where it fits.
SWAPS = [(re.escape(a), b) for a, b in (
    (' == ', ' != '), (' != ', ' == '), (' <= ', ' < '), (' >= ', ' > '), (' && ', ' || '), (' || ', ' && '),
    (' + ', ' - '), (' - ', ' + '), (' * ', ' / '), (' / ', ' * '), (' += ', ' -= '), (' |= ', ' &= '), (' &= ', ' |= '),
    ('true', 'false'), ('false', 'true'), ('u64::min', 'u64::max'), ('.min()', '.max()'), ('.max()', '.min()'), ('.max(', '.min('),
    ('.all(', '.any('), ('.any(', '.all('), ('is_some()', 'is_none()'), ('is_none()', 'is_some()'), ('wrapping_add', 'wrapping_sub'),
    ('wrapping_sub', 'wrapping_add'), ('saturating_sub', 'wrapping_sub'), ('u64::MAX', '0'), ('.unwrap_or(0)', '.unwrap_or(1)'),
)] + [(r' < (?![A-Za-z]+[,>])', ' <= '), (r'(?<![-=]) > (?!\{)', ' >= '), (r'!(?=[a-z(])(?<!\w!)', ''), (r'(?<![\w.\[x])(\d+)(?![\w.\]]*\w|;\s*(16|8|6|4)\])', lambda m: str(int(m[1]) + 1))]


def code(text):
    """The rule without its tests."""
    return text.split('#[cfg(test)]')[0]


def changes(text):
    """Every change to a rule: the number of a line and what becomes of it."""
    skipped = False
    for number, line in enumerate(code(text).splitlines()):
        bare = line.strip()
        # Words for people are no part of the rule, nor is what the compiler is told, nor how a fault is put into words.
        if bare.startswith('impl std::fmt::Display') or bare.startswith('impl std::error::Error'):
            skipped = True
        if skipped or not bare or bare.startswith(('//', '#[', 'use ', 'assert')):
            skipped = skipped and line != '}'
            continue
        for pattern, new in SWAPS:
            for found in re.finditer(pattern, line):
                yield number, line[:found.start()] + (new(found) if callable(new) else new) + line[found.end():]
        if bare.endswith(';') and not bare.startswith(('let ', 'return', 'pub ', 'const ', '}', ')')) and ' = [' not in bare:
            yield number, line[:len(line) - len(line.lstrip())] + ';'


def tried(folder, rule, number, new, text, work):
    """What came of one change: noticed, not noticed, or no longer a program."""
    lines = text.splitlines(keepends=True)
    if number is not None:
        lines[number] = new + '\n'
    with tempfile.TemporaryDirectory(dir=work) as place:
        place = pathlib.Path(place)
        (place / f'{rule}.rs').write_text(''.join(lines))
        # Its tests, and any rule that it is built on.
        beside = re.findall(r'#\[path = "(\w+\.rs)"\]', text)
        for name in beside:
            (place / name).write_text((folder / name).read_text())
            for tests in folder.glob(f'{pathlib.Path(name).stem}_tests.rs'):
                (place / tests.name).write_text(tests.read_text())
        built = subprocess.run(['rustc', '--edition', '2024', '-O', '-A', 'warnings', '--test', f'{rule}.rs', '-o', 'tests'], cwd=place, capture_output=True, text=True)
        if built.returncode:
            return 'no program'
        try:
            ran = subprocess.run(['./tests', '--quiet'], cwd=place, capture_output=True, text=True, timeout=120)
        except subprocess.TimeoutExpired:
            return 'noticed'
        return 'noticed' if ran.returncode else 'not noticed'


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--folder', type=pathlib.Path, default=HERE.parent / 'virtax')
    parser.add_argument('--rule', choices=RULES)
    parser.add_argument('--list', action='store_true', help='say what became of each change')
    given = parser.parse_args()
    began, wrong, sums = time.monotonic(), 0, []
    with tempfile.TemporaryDirectory() as work, concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as many:
        for rule in [given.rule] if given.rule else RULES:
            text = (given.folder / f'{rule}.rs').read_text()
            if tried(given.folder, rule, None, None, text, work) != 'not noticed':
                sys.exit(f'{rule}: the tests fail as it is')
            all_changes = list(changes(text))
            came = list(many.map(lambda change: tried(given.folder, rule, *change, text, work), all_changes))
            count = dict(noticed=0, same=0)
            for (number, new), what in zip(all_changes, came):
                old = text.splitlines()[number].strip()
                same = SAME.get((rule, old, new.strip()))
                if given.list:
                    print(f'{what:12} {rule}.rs:{number + 1}  {old}  ->  {new.strip()}' + (f'  (the same: {same})' if same else ''))
                if what == 'no program':
                    continue
                if (what == 'noticed') == bool(same):
                    wrong += 1
                    print(f'{rule}.rs:{number + 1}: {"listed as the same, but" if same else "not"} noticed\n    {old}\n    {new.strip()}', flush=True)
                count['same' if same else 'noticed'] += what == ('not noticed' if same else 'noticed')
            total = sum(what != 'no program' for what in came)
            sums.append((count['noticed'], total - count['same']))
            print(f'{rule}: {count["noticed"]} of {total - count["same"]} changes noticed' + (f', {count["same"]} more change nothing' if count['same'] else ''), flush=True)
    print(f'{sum(a for a, _ in sums)} of {sum(b for _, b in sums)} changes noticed in {time.monotonic() - began:.0f} s')
    return bool(wrong)


if __name__ == '__main__':
    sys.exit(main())
