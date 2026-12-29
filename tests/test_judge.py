"""Does the judge notice what it is there for? A right trip, and the same trip with one fault at a time."""
import copy, pathlib, sys, unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / 'prove'))
import judge

RIGHT = dict(seed=1, processors=2, lived=30.0, real=2.0, clocks=dict(looks=100, back=0, apart=0), steps=[
    dict(kind='nap', asked=10.0, took=10.0002, date=10.0002, at=0, ok=True, error=None),
    dict(kind='ask', asked=2.0, took=2.004, date=2.004, at=1, ok=True, error=None),
    dict(kind='file', asked=0, took=.01, date=.01, at=2, ok=True, error=None),
    dict(kind='sums', asked=0, took=.2, date=.2, at=3, ok=True, error=None)])


class Judge(unittest.TestCase):
    def wrong(self, change):
        trip = copy.deepcopy(RIGHT)
        change(trip)
        return judge.faults(trip)

    def test_a_right_trip_has_no_faults(self):
        self.assertEqual(judge.faults(RIGHT), [])

    def test_a_nap_that_ends_early_or_very_late(self):
        self.assertIn('too short', self.wrong(lambda t: t['steps'][0].update(took=9.99, date=9.99))[0])
        self.assertIn('too long', self.wrong(lambda t: t['steps'][0].update(took=11, date=11))[0])

    def test_an_answer_that_was_skipped_over(self):
        self.assertIn('timed out', self.wrong(lambda t: t['steps'][1].update(ok=None, error='timed out', took=4.0, date=4.0))[0])

    def test_an_answer_at_the_wrong_time(self):
        self.assertIn('ask', self.wrong(lambda t: t['steps'][1].update(took=.5, date=.5))[0])
        self.assertIn('ask', self.wrong(lambda t: t['steps'][1].update(took=3.9, date=3.9))[0])

    def test_a_file_or_a_sum_that_is_not_what_it_should_be(self):
        for number in (2, 3):
            self.assertIn('not what it should be', self.wrong(lambda t: t['steps'][number].update(ok=False))[0])

    def test_clocks_that_go_back_or_apart_or_were_not_looked_at(self):
        self.assertIn('went back', self.wrong(lambda t: t['clocks'].update(back=1))[0])
        self.assertIn('apart', self.wrong(lambda t: t['clocks'].update(apart=3))[0])
        self.assertIn('nobody looked', self.wrong(lambda t: t['clocks'].update(looks=0))[0])
        self.assertIn('the date says', self.wrong(lambda t: t['steps'][0].update(date=9.0))[0])

    def test_the_totals(self):
        bad = copy.deepcopy(RIGHT)
        bad['steps'][1].update(ok=None, error='timed out', took=4.0, date=4.0)
        total = judge.count([RIGHT, bad])
        self.assertEqual((total['rounds'], total['right'], total['steps'], total['asked'], total['answered']), (2, 1, 8, 2, 1))
        self.assertAlmostEqual(total['latest'], .0002)


if __name__ == '__main__':
    unittest.main()
