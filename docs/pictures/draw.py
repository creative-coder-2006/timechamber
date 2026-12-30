#!/usr/bin/env python3
"""Draws the pictures of the README from the records in benchmarks/, each once for light pages and once for dark ones.
draw.py writes them beside itself; draw.py --check ends with 1 if one of them is not what the records give."""
import csv, math, pathlib, sys
from html import escape

HERE = pathlib.Path(__file__).resolve().parent
RECORDS = HERE.parent.parent / 'benchmarks'
W = 1280
# Blue is what the machine does and what Timechamber gives, orange is the AI, grey is waiting and normal speed. Blue and
# orange can be told apart by colour-blind readers on both backgrounds, and nothing is said by colour alone.
THEMES = {
    'light': dict(ink='#1f2328', dim='#59636e', line='#d1d9e0', wait='#e4e9ee', hatch='#c8d1da', normal='#a3adb8', work='#257de0', think='#f47230', bad='#dc3c3d', on='#ffffff'),
    'dark': dict(ink='#f0f6fc', dim='#9198a1', line='#3d444d', wait='#232a33', hatch='#3a434e', normal='#656c76', work='#338ced', think='#e76624', bad='#e5534b', on='#ffffff')}


def read(name):
    with open(RECORDS / name, encoding='utf-8') as f:
        return list(csv.DictReader(f))


def mean(rows, column):
    return sum(float(row[column]) for row in rows) / len(rows)


def span(seconds):
    """A stretch of time as people say it."""
    return f'{seconds:.0f} s' if seconds < 600 else f'{seconds / 60:.0f} min' if seconds < 7200 else f'{seconds / 3600:.0f} h'


class Picture:
    """A few shapes and words of an SVG file. Nothing in it is loaded from elsewhere, and it has no background."""

    def __init__(self, theme, height, says, width=W):
        self.colour, self.height, self.width, self.says, self.parts = THEMES[theme], height, width, says, []

    def add(self, text):
        self.parts.append(text)

    def box(self, x, y, w, h, colour, r=0, more=''):
        self.add(f'<rect x="{x:.1f}" y="{y:.1f}" width="{max(w, 0):.1f}" height="{h:.1f}" rx="{r}" fill="{self.colour.get(colour, colour)}"{more}/>')

    def bar(self, x, y, w, h, colour, r=5):
        """A bar that starts at a line: only its far end is round."""
        r = min(r, w / 2)
        self.add(f'<path d="M{x:.1f} {y:.1f}h{w - r:.1f}a{r:.1f} {r:.1f} 0 0 1 {r:.1f} {r:.1f}v{h - 2 * r:.1f}a{r:.1f} {r:.1f} 0 0 1 -{r:.1f} {r:.1f}h-{w - r:.1f}z" fill="{self.colour[colour]}"/>')

    def say(self, x, y, words, size=22, colour='ink', weight=400, at='start', more=''):
        self.add(f'<text x="{x:.1f}" y="{y:.1f}" font-size="{size}" font-weight="{weight}" text-anchor="{at}" fill="{self.colour[colour]}"{more}>{escape(words)}</text>')

    def line(self, x1, y1, x2, y2, colour='line', width=1.5, more=''):
        self.add(f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" stroke="{self.colour[colour]}" stroke-width="{width}"{more}/>')

    def file(self):
        c = self.colour
        return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {self.width} {self.height}" role="img"><title>{escape(self.says)}</title>
<style>text{{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI","Noto Sans",Helvetica,Arial,sans-serif}}
@media(prefers-reduced-motion:reduce){{.lit{{clip-path:none!important;opacity:1!important}}.moves{{display:none}}}}</style>
<defs><pattern id="w" width="9" height="9" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="9" height="9" fill="{c['wait']}"/><rect width="2.4" height="9" fill="{c['hatch']}"/></pattern></defs>
''' + '\n'.join(self.parts) + '\n</svg>\n'


def banner(theme):
    """One real task, second by second, at both speeds. Twelve of its seconds pass in one of the picture's."""
    rows = read('one-task.csv')
    tracks = {speed: [r for r in rows if r['speed'] == speed] for speed in ('normal speed', 'Timechamber')}
    total = {speed: float(track[-1]['end']) for speed, track in tracks.items()}
    of = lambda speed, what: sum(float(r['end']) - float(r['start']) for r in tracks[speed] if r['what'] == what)
    a, b = total['normal speed'], total['Timechamber']
    p = Picture(theme, 452, f'Timechamber: skip the waiting, not the work. One real task of a live AI took {a:.0f} seconds at normal speed and {b:.0f} with Timechamber.')
    # The ring is the same task: how much of its time was work, thinking and waiting.
    x, y, r, at = 82, 92, 33, 0
    p.add(f'<circle cx="{x}" cy="{y}" r="{r}" fill="none" stroke="{p.colour["wait"]}" stroke-width="13"/>')
    for what in ('work', 'think'):
        share = of('normal speed', what) / a
        begin, end = ((x + r * math.sin(2 * math.pi * t), y - r * math.cos(2 * math.pi * t)) for t in (at + .008, at + share - .008))
        p.add(f'<path d="M{begin[0]:.1f} {begin[1]:.1f}A{r} {r} 0 {int(share > .5)} 1 {end[0]:.1f} {end[1]:.1f}" fill="none" stroke="{p.colour[what]}" stroke-width="13"/>')
        at += share
    p.say(142, 116, 'Timechamber', 76, weight=800, more=' letter-spacing="-2.5"')
    p.say(146, 162, 'Skip the waiting, not the work.', 31, 'dim')
    for k, words in enumerate(('One real task, second by second', 'The same live AI copies a picture from GIMP', 'into a Writer document. Both times it passed.')):
        p.say(1240, 84 + 31 * k, words, 22, 'dim' if k else 'ink', 400 if k else 600, 'end')
    left, scale, high, tops = 226, 900 / a, 50, {'normal speed': 214, 'Timechamber': 326}
    lasts, whole = a / 12, a / 12 + 4.3
    pauses = [[r for r in tracks[speed] if r['what'] == 'wait' and 'benchmark' in r['note']] for speed in tracks]
    for before, after in zip(*pauses):
        x1, x2, x3, x4 = (left + float(r[k]) * scale for r in (before, after) for k in ('start', 'end'))
        p.add(f'<path d="M{x1:.1f} 267H{x2 - 2:.1f}L{x4 - 2:.1f} 323H{x3:.1f}z" fill="{p.colour["wait"]}" opacity=".5"/>')
    p.add(f'<defs><clipPath id="now"><rect x="{left}" y="0" width="{900}" height="452"><animate attributeName="width" values="0;900;900" keyTimes="0;{lasts / whole:.4f};1" dur="{whole:.2f}s" repeatCount="indefinite"/></rect></clipPath></defs>')
    for speed, track in tracks.items():
        top, wide = tops[speed], total[speed] * scale
        p.add(f'<defs><clipPath id="{speed[0]}"><rect x="{left}" y="{top}" width="{wide:.1f}" height="{high}" rx="9"/></clipPath></defs>')
        for group in ('opacity=".3"', 'class="lit" style="clip-path:url(#now)"'):
            p.add(f'<g {group}><g clip-path="url(#{speed[0]})">')
            for r in track:
                begin, end = float(r['start']) * scale, float(r['end']) * scale
                p.box(left + begin, top, end - begin - min(2, (end - begin) / 4), high, 'url(#w)' if r['what'] == 'wait' else r['what'])
            p.add('</g></g>')
        for r in pauses[0] if speed == 'normal speed' else ():
            begin, end = float(r['start']), float(r['end'])
            p.say(left + (begin + end) / 2 * scale, top + 33, f'waits {end - begin:.0f} s', 21, 'dim', at='middle')
        p.say(left - 22, top + 33, speed[0].upper() + speed[1:], 25, weight=600, at='end')
    p.say(left + 900 + 18, tops['normal speed'] + 36, f'{a:.0f} s', 33, 'dim', 600)
    done = b / 12 / whole
    p.add(f'<g class="lit"><animate attributeName="opacity" values=".3;.3;1;1" keyTimes="0;{done:.4f};{done + .02:.4f};1" dur="{whole:.2f}s" repeatCount="indefinite"/>')
    p.say(left + b * scale + 18, tops['Timechamber'] + 40, f'{b:.0f} s', 46, weight=800, more=' letter-spacing="-1"')
    p.say(left + b * scale + 130, tops['Timechamber'] + 19, f'{a / b:.1f} times as fast', 22, weight=600)
    p.say(left + b * scale + 130, tops['Timechamber'] + 47, f'its own clock still counted {float(tracks["Timechamber"][-1]["own_clock_at_the_end"]):.0f} s', 22, 'dim')
    p.add('</g>')
    p.add('<g class="moves">')
    p.line(left, 204, left, 386, 'ink', 2.5, ' stroke-linecap="round"')
    p.parts[-1] = p.parts[-1].replace('/>', f'><animateTransform attributeName="transform" type="translate" values="0 0;900 0;900 0" keyTimes="0;{lasts / whole:.4f};1" dur="{whole:.2f}s" repeatCount="indefinite"/></line>')
    p.add('</g>')
    x = left
    for what, words in (('wait', 'waiting'), ('work', 'the computer works'), ('think', 'the AI thinks')):
        p.box(x, 415, 19, 19, 'url(#w)' if what == 'wait' else what, 5)
        text = f'{words}: {of("normal speed", what):.0f} s → {of("Timechamber", what):.0f} s'
        p.say(x + 29, 432, text, 22, 'ink' if what == 'wait' else 'dim', 600 if what == 'wait' else 400)
        x += {'wait': 270, 'work': 378, 'think': 0}[what]
    return p.file()


def results():
    """Every benchmark in one line: what was done, seconds at normal speed, seconds with Timechamber."""
    office, sites, lab = [r for r in read('osworld.csv') if r['timed'] == '1'], read('sentinelbench.csv'), read('lab-robot.csv')
    lines = [(name, what, mean(rows, 'seconds_normal'), mean(rows, 'seconds_timechamber')) for name, what, rows in (
        ('OSWorld', f'a live AI, {len(office)} office tasks', office), ('SentinelBench', f'a live AI, {len(sites)} website tasks', sites))]
    return lines + [('Lab robot', r['experiment'], float(r['seconds_at_normal_speed'] or r['seconds_by_its_own_clock']), float(r['seconds_in_reality'])) for r in lab]


def tiles(theme):
    """The four numbers to remember."""
    lines, rows, faults = results(), read('rounds.csv'), planted()
    of = lambda column: sum(int(r[column]) for r in rows)
    times = [a / b for _, _, a, b in lines]
    four = ((f'{times[0]:.1f}x', 'office tasks', 'a live AI, same score'), (f'{times[1]:.1f}x', 'website tasks', 'a live AI, same score'),
            (f'{times[2]:.0f}x to {times[-1]:.0f}x', 'a lab robot', 'from an hour to four days'),
            (f'{of("rounds_right"):,}', 'random rounds, all right' if of('rounds_right') == of('rounds') else f'of {of("rounds"):,} rounds right', f'{sum(faults)} of {len(faults)} planted faults noticed'))
    p = Picture(theme, 172, '. '.join(f'{number} {what}, {more}' for number, what, more in four))
    for k, (number, what, more) in enumerate(four):
        x = 18 + 316 * k
        p.add(f'<rect x="{x}" y="6" width="296" height="156" rx="16" fill="{p.colour["work"]}" fill-opacity=".07" stroke="{p.colour["line"]}" stroke-width="1.5"/>')
        p.say(x + 148, 70, number, 48, weight=800, at='middle', more=' letter-spacing="-1.5"')
        p.say(x + 148, 106, what, 23, weight=600, at='middle')
        p.say(x + 148, 137, more, 20, 'dim', at='middle')
    return p.file()


def saved(theme):
    """How much of the time is left, benchmark by benchmark."""
    lines = results()
    p = Picture(theme, 96 + 66 * len(lines), 'Time with Timechamber as a share of normal speed: ' + ', '.join(f'{name} {span(b)} instead of {span(a)}' for name, _, a, b in lines))
    left, wide = 356, 560
    p.box(left, 14, 19, 19, 'work', 5)
    p.say(left + 29, 31, 'time it takes with Timechamber', 21, 'dim')
    p.box(left + 356, 14, 19, 19, 'url(#w)', 5)
    p.say(left + 385, 31, 'time saved', 21, 'dim')
    for k, (name, what, a, b) in enumerate(lines):
        y = 62 + 66 * k
        p.say(40, y + 16, name, 24, weight=600)
        p.say(40, y + 41, what, 19, 'dim')
        p.add(f'<path d="M{left + wide * b / a + 2:.1f} {y}H{left + wide - 7}a7 7 0 0 1 7 7v20a7 7 0 0 1 -7 7H{left + wide * b / a + 2:.1f}z" fill="url(#w)"/>')
        p.box(left, y, wide * b / a, 34, 'work', 2)
        p.say(left + wide * b / a + 12, y + 24, span(b), 22, weight=700)
        p.say(left + wide + 14, y + 24, span(a), 22, 'dim')
        p.say(1130, y + 29, f'{a / b:.1f}x' if a / b < 10 else f'{a / b:.0f}x', 36, weight=800, at='end', more=' letter-spacing="-1"')
        p.say(1146, y + 26, f'{100 * (1 - b / a):.0f}% less', 21, 'dim')
    return p.file()


def by_group(theme, title, says, rows, names, key, foot):
    """Seconds a task at both speeds, for each app or website, the one that gains most first."""
    groups = {}
    for r in rows:
        groups.setdefault(names[r[key]], []).append(r)
    lines = [(name, len(g), mean(g, 'seconds_normal'), mean(g, 'seconds_timechamber')) for name, g in groups.items()]
    lines.sort(key=lambda line: -line[2] / line[3])
    a, b = mean(rows, 'seconds_normal'), mean(rows, 'seconds_timechamber')
    p = Picture(theme, 150 + 47 * len(lines), f'{title}: {a:.0f} s a task at normal speed, {b:.0f} s with Timechamber. ' + ', '.join(f'{n} {x:.0f} and {y:.0f} s' for n, _, x, y in lines), 640)
    p.say(16, 34, title, 28, weight=700)
    p.say(16, 63, says, 19.5, 'dim')
    for x, colour, words in ((16, 'normal', f'normal speed, {a:.0f} s'), (246, 'work', f'Timechamber, {b:.0f} s')):
        p.box(x, 82, 16, 16, colour, 4)
        p.say(x + 25, 97, words, 19.5, 'dim')
    p.say(624, 97, 'faster', 19.5, 'dim', at='end')
    left, scale = 214, 292 / max(line[2] for line in lines)
    p.line(left - 1, 112, left - 1, 112 + 47 * len(lines), 'line')
    for k, (name, n, x, y) in enumerate(lines):
        top = 119 + 47 * k
        p.say(left - 14, top + 23, name, 20, at='end')
        for shift, colour, value in ((0, 'normal', x), (17, 'work', y)):
            p.bar(left, top + shift, value * scale, 14, colour, 4)
            p.say(left + value * scale + 8, top + shift + 13, f'{value:.0f} s', 16.5, 'ink' if shift else 'dim', 600 if shift else 400)
        p.say(624, top + 24, f'{x / y:.1f}x', 22, weight=700, at='end')
    p.say(16, 140 + 47 * len(lines), foot, 17.5, 'dim')
    return p.file()


def osworld(theme):
    names = dict(os='Ubuntu itself', gimp='GIMP', libreoffice_impress='Impress', vlc='VLC', libreoffice_writer='Writer', libreoffice_calc='Calc', multi_apps='Several apps', vs_code='VS Code', thunderbird='Thunderbird', chrome='Chrome')
    every = read('osworld.csv')
    score = [100 * mean(every, 'score_' + speed) for speed in ('normal', 'timechamber')]
    return by_group(theme, 'OSWorld, by app', 'seconds a task, a live AI at both speeds', [r for r in every if r['timed'] == '1'], names, 'app', f'Score: {score[0]:.1f}% at normal speed, {score[1]:.1f}% with Timechamber.')


def sentinelbench(theme):
    names = dict(micromail='Email', microhub='Code hosting', microdin='Job network', microhood='Stock trading', microscholar='Papers', microtube='Video', microchat='Chat', microgram='Photos', microlendar='Calendar', microfy='Music')
    rows = read('sentinelbench.csv')
    done = [sum(int(r['passed_' + speed]) for r in rows) for speed in ('normal', 'timechamber')]
    return by_group(theme, 'SentinelBench, by website', 'seconds a task, a live AI at both speeds', rows, names, 'site', f'Passed: {done[0]} at normal speed, {done[1]} with Timechamber.')


def thinking(theme):
    """What the time of a task consists of: the AI's thinking, which is never skipped, and the rest."""
    p = Picture(theme, 318, 'The AI thinks as long as before, and only the rest gets shorter')
    left, scale, y = 372, 1.95, 58
    p.box(left, 12, 19, 19, 'think', 5)
    p.say(left + 29, 29, 'the AI thinks', 21, 'dim')
    p.box(left + 190, 12, 19, 19, 'normal', 5)
    p.say(left + 219, 29, 'everything else: waiting, clicking, loading', 21, 'dim')
    for name, rows in (('OSWorld', [r for r in read('osworld.csv') if r['timed'] == '1']), ('SentinelBench', read('sentinelbench.csv'))):
        p.say(40, y + 47, name, 25, weight=600)
        for speed, words in (('normal', 'normal speed'), ('timechamber', 'Timechamber')):
            whole, thought = mean(rows, 'seconds_' + speed), mean(rows, 'thinking_' + speed)
            p.say(left - 14, y + 26, words, 20, 'dim', at='end')
            p.box(left, y, thought * scale - 2, 36, 'think', 3)
            p.bar(left + thought * scale, y, (whole - thought) * scale, 36, 'normal', 6)
            p.say(left + thought * scale / 2 - 1, y + 25, f'{thought:.0f} s', 20, 'on', 700, 'middle')
            p.say(left + whole * scale + 12, y + 26, f'{whole:.0f} s', 22, weight=700)
            y += 46
        y += 34
    return p.file()


def fold(theme):
    """What happens to a machine's time: a sketch, with no numbers from a record."""
    p = Picture(theme, 420, "Work and answers from outside keep their length. Every other wait is skipped, and the machine's own clock still counts it.")
    story = [('work', 7), ('wait', 22), ('work', 5), ('wait', 26), ('work', 5), ('think', 11), ('work', 5), ('wait', 14), ('work', 5)]
    left, scale, top, low, high = 40, 12, 96, 262, 50
    p.say(left, 40, "The machine's own clock", 25, weight=600)
    p.say(left + 296, 40, 'counts every second, so its programs notice nothing', 22, 'dim')
    x, x2 = left, left
    for what, units in story:
        w, w2 = units * scale, 5 if what == 'wait' else units * scale
        p.add(f'<path d="M{x:.1f} {top + high + 4}H{x + w - 3:.1f}L{x2 + w2 - (0 if what == "wait" else 3):.1f} {low - 4}H{x2:.1f}z" fill="{p.colour[what]}" opacity="{.5 if what == "wait" else .2}"/>')
        x, x2 = x + w, x2 + w2
    x, x2, waits = left, left, 0
    for what, units in story:
        w = units * scale
        if what == 'wait':
            p.box(x, top, w - 3, high, 'url(#w)', 4)
            p.say(x + w / 2, top + 33, ('sleeps an hour', 'until the next try', 'a pause')[waits], 21, 'dim', at='middle')
            p.box(x2, low, 2.5, high, 'hatch', 1)
            waits, x2 = waits + 1, x2 + 5
        else:
            for a, y in ((x, top), (x2, low)):
                p.box(a, y, w - 3, high, what, 4)
            if what == 'think':
                p.say(x + w / 2 - 1, top - 14, 'asks the internet', 21, at='middle')
            x2 += w
        x += w
    p.say(x2 + 22, low + 22, "The world's clock", 25, weight=600)
    p.say(x2 + 22, low + 49, 'counts only the work, and the real wait for the answer', 22, 'dim')
    for x, colour, words in ((left, 'work', 'work: as long as ever'), (left + 270, 'think', 'an answer from outside: waited for'), (left + 660, 'url(#w)', 'any other wait: skipped')):
        p.box(x, 372, 19, 19, colour, 5)
        p.say(x + 29, 389, words, 22, 'dim')
    return p.file()


def planted():
    """For each fault that was built in on purpose, whether the tests noticed."""
    return [row['what'] == 'noticed' for row in read('faults.csv') if row['what'] != 'no harm']


def kind(row):
    """What lived in some rounds, in words."""
    machines, processors = int(row['machines']), int(row['processors'])
    if row['whole_system'] != '0':
        return 'a whole Debian'
    if row['bad_line'] != '0':
        return 'a bad line'
    if machines > 1:
        return f'{machines} machines, one time' if row['slow_net_ms'] == '0' else f'{machines} machines, a slow net'
    return f'{processors} processor{"s" * (processors > 1)}' if row['far_ms'] == '0' else f'the world {row["far_ms"]} ms away'


def rounds(theme):
    """Every round on GitHub's servers as a square of its own, red if anything was wrong in it. Beside them a cross for every
    fault that was built in on purpose and noticed."""
    rows, faults = [r for r in read('rounds.csv') if r['run'] != 'rented'], planted()
    of = lambda column, some=rows: sum(int(r[column]) for r in some)
    left, wide, right, top = 262, 800, 1112, 104
    # The plain ones first, then a harder world, then several machines.
    order = lambda r: (r['machines'], r['slow_net_ms'] != '0', r['whole_system'], r['bad_line'], r['far_ms'] != '0', int(r['processors']))
    kinds = list(dict.fromkeys(map(kind, sorted(rows, key=order))))
    step = min(15, math.sqrt(wide * 250 / of('rounds')))
    across = int(wide / step)
    blocks = [(what, [r for r in rows if kind(r) == what]) for what in kinds]
    highs = [max(26, math.ceil(of('rounds', some) / across) * step) for _, some in blocks]
    p = Picture(theme, round(top + sum(highs) + 13 * len(blocks) + 6), f'{of("rounds_right"):,} of {of("rounds"):,} random rounds were right with every wait skipped, and {sum(faults)} of {len(faults)} faults built in on purpose were noticed')
    p.say(left, 40, f'{of("rounds_right"):,} of {of("rounds"):,} rounds right', 30, weight=800, more=' letter-spacing="-.5"')
    p.say(left, 72, f'each square is one: {of("questions_answered"):,} of {of("questions"):,} questions answered', 21, 'dim')
    p.say(1240, 40, f'{sum(faults)} of {len(faults)}', 30, weight=800, at='end', more=' letter-spacing="-.5"')
    p.say(1240, 72, 'planted faults noticed', 21, 'dim', at='end')
    y = top
    for k, ((what, some), high) in enumerate(zip(blocks, highs)):
        count, good = of('rounds', some), of('rounds_right', some)
        p.say(left - 20, y + 19, what, 20, 'dim', at='end')
        p.add(f'<defs><pattern id="r{k}" x="{left}" y="{y:.2f}" width="{step:.3f}" height="{step:.3f}" patternUnits="userSpaceOnUse"><rect width="{step * .8:.2f}" height="{step * .8:.2f}" rx="{step / 9:.2f}" fill="{p.colour["work"]}"/></pattern></defs>')
        whole, rest = divmod(good, across)
        p.box(left, y, across * step, whole * step, f'url(#r{k})')
        p.box(left, y + whole * step, rest * step, step, f'url(#r{k})')
        for n in range(good, count):
            p.box(left + n % across * step, y + n // across * step, step * .8, step * .8, 'bad', step / 9)
        y += high + 13
    for n, noticed in enumerate(faults):
        x, z = right + 19 * (n % 7), top + 26 * (n // 7)
        if noticed:
            p.add(f'<path d="M{x + 1.5:.1f} {z + 3.5:.1f}l10 10m0 -10l-10 10" stroke="{p.colour["bad"]}" stroke-width="2.8" stroke-linecap="round"/>')
        else:
            p.box(x, z, 12.6, 18, 'wait', 3)
    return p.file()


PICTURES = dict(banner=banner, tiles=tiles, saved=saved, osworld=osworld, sentinelbench=sentinelbench, thinking=thinking, fold=fold, rounds=rounds)


if __name__ == '__main__':
    wrong = []
    for name, draw in PICTURES.items():
        for theme in THEMES:
            path, text = HERE / f'{name}-{theme}.svg', draw(theme)
            if '--check' not in sys.argv:
                path.write_text(text, encoding='utf-8', newline='\n')
            elif not path.exists() or path.read_text(encoding='utf-8') != text:
                wrong.append(path.name)
    if wrong:
        sys.exit('not what the records give: ' + ', '.join(wrong))
    print(2 * len(PICTURES), 'pictures', 'are what the records give' if '--check' in sys.argv else 'drawn')
