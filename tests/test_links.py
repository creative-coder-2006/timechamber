"""Every link in the documents leads somewhere, and those to a function lead to where it is now.
test_links.py --mend writes the lines anew that functions are at."""
import pathlib, re, sys, unittest

HERE = pathlib.Path(__file__).resolve().parent.parent
PAGES = [HERE / 'README.md', *sorted((HERE / 'docs').glob('*.md')), HERE / 'prove' / 'README.md']
# [`name`](file.rs#L10-L20) or [`Type::name`](file.rs#L10-L20): the function or type of that name.
CODE = re.compile(r'\[`((?:\w+::)?\w+)`\]\(([^)#\s]+)#(\w[\w-]*)\)')
LINK = re.compile(r'\]\(([^)\s]+)\)|(?:href|src|srcset)="([^"]+)"')


def lines(path, name):
    """Where something is defined, as GitHub names it: from its first line to the one that closes it."""
    text = path.read_text(encoding='utf-8').splitlines()
    kind, _, name = name.rpartition('::')
    start = next(at for at, line in enumerate(text) if re.match(rf'impl.* {kind}\b.* {{', line)) if kind else 0
    first = next(at for at, line in enumerate(text) if at >= start and re.match(rf'\s*(pub(\(.*\))? )?(async )?(fn|struct|enum|def|class) {name}\b', line))
    indent = len(text[first]) - len(text[first].lstrip())
    if path.suffix == '.py':
        last = next((at for at in range(first + 1, len(text)) if text[at].strip() and len(text[at]) - len(text[at].lstrip()) <= indent), len(text)) - 1
        while not text[last].strip():
            last -= 1
    else:
        last = next(at for at in range(first, len(text)) if text[at].startswith(' ' * indent + '}'))
    return f'L{first + 1}-L{last + 1}'


def anchors(page):
    """The headings of a page, as GitHub makes links of them."""
    heads = re.findall(r'^#+ (.+)$', page.read_text(encoding='utf-8'), re.M)
    return {re.sub(r'[^\w\- ]', '', re.sub(r'\[([^\]]*)\]\([^)]*\)', r'\1', head).lower()).replace(' ', '-') for head in heads}


class Links(unittest.TestCase):
    def test_functions_are_where_the_links_say(self):
        for page in PAGES:
            for name, file, where in CODE.findall(page.read_text(encoding='utf-8')):
                with self.subTest(page=page.name, name=name):
                    self.assertEqual(where, lines((page.parent / file).resolve(), name), 'python3 tests/test_links.py --mend')

    def test_every_file_and_heading_is_there(self):
        for page in PAGES:
            for link in {a or b for a, b in LINK.findall(page.read_text(encoding='utf-8'))}:
                if re.match(r'\w+:', link):
                    continue
                file, _, head = link.partition('#')
                to = (page.parent / file).resolve() if file else page
                with self.subTest(page=page.name, link=link):
                    self.assertTrue(to.exists())
                    if head and to.suffix == '.md':
                        self.assertIn(head, anchors(to))


if __name__ == '__main__':
    if '--mend' in sys.argv:
        for page in PAGES:
            text = page.read_text(encoding='utf-8')
            mended = CODE.sub(lambda one: f'[`{one[1]}`]({one[2]}#{lines((page.parent / one[2]).resolve(), one[1])})', text)
            if mended != text:
                page.write_text(mended, encoding='utf-8', newline='\n')
                print(page.name)
    else:
        unittest.main()
