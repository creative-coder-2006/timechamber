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

    def test_an_answer_from_far_away_may_take_longer(self):
        far = lambda t: t['steps'][1].update(took=5.2, date=5.2)
        self.assertIn('came after', self.wrong(far)[0])
        self.assertEqual(self.wrong(lambda t: (far(t), t.update(far=.15))), [])

    def test_a_machine_that_is_called_from_far_away_lives_less_fast(self):
        self.assertIn('only waited', self.wrong(lambda t: t.update(pace=20.))[0])
        self.assertEqual(self.wrong(lambda t: t.update(pace=20., far=.9)), [])
        self.assertIn('only waited', self.wrong(lambda t: t.update(pace=14., far=.9))[0])

    def test_an_answer_that_is_a_little_early(self):
        for kind, early in ('ask', .009), ('compare', .0009):
            self.assertEqual(self.wrong(lambda t: t['steps'][1].update(kind=kind, took=2 - early, date=2 - early)), [])
            self.assertIn('came after', self.wrong(lambda t: t['steps'][1].update(kind=kind, took=2 - early * 1.2, date=2 - early * 1.2))[0])

    def test_an_answer_that_came_while_the_machine_stood_still(self):
        early = lambda t: t['steps'][1].update(took=1.4, date=1.4)
        self.assertIn('came after', self.wrong(early)[0])
        self.assertEqual(self.wrong(lambda t: (early(t), t.update(held=.7))), [])
        settled = lambda t: t['steps'][1].update(took=1.8, date=1.8)
        self.assertIn('came after', self.wrong(settled)[0])
        self.assertEqual(self.wrong(lambda t: (settled(t), t.update(together=1))), [])

    def test_time_that_does_not_add_up(self):
        for change, what in ((dict(drift=[0., .5]), 'more than the machine was let live'), (dict(drift=[-.5, 0.]), 'more than the machine was let live'),
                             (dict(over=[0., .1, .1]), 'longer than it was given'), (dict(pace=1.), 'only waited'), (dict(talking=1.), 'only talked'),
                             (dict(files=(.03, 4.)), 'in ordinary time'), (dict(pings=2), 'nothing else to do')):
            self.assertIn(what, self.wrong(lambda t: t.update(change))[0])
        self.assertEqual(self.wrong(lambda t: t.update(drift=[.001, -.001], over=[0., .001, .2], pace=500., talking=20., files=(.03, .3), pings=3)), [])

    def test_a_slow_net_makes_talking_slow(self):
        self.assertIn('only talked', self.wrong(lambda t: t.update(talking=4.8))[0])
        self.assertEqual(self.wrong(lambda t: t.update(talking=4.8, slow=.005)), [])

    def test_whoever_called_from_outside_and_was_not_served(self):
        self.assertEqual(self.wrong(lambda t: t.update(calls=[['-', '0.8']])), [])
        self.assertIn('called from outside', self.wrong(lambda t: t.update(calls=[['-', '0.8'], ['TimeoutError()', '10.0']]))[0])

    def test_clocks_of_two_machines(self):
        looks = lambda *ahead: dict(compared=[dict(whom='10.0.0.2', before=at, theirs=at + .0001 + by, after=at + .0002) for at, by in enumerate(ahead)])
        self.assertEqual(self.wrong(lambda t: t.update(looks(3, 3, 3.0001))), [])
        self.assertIn('drifted apart', self.wrong(lambda t: t.update(looks(3, 3, 3.001)))[0])

    def test_what_shows_only_in_many_trips(self):
        late = copy.deepcopy(RIGHT)
        late['steps'][0].update(took=10.02, date=10.02)
        self.assertEqual(judge.faults(late), [])
        self.assertEqual(judge.together([RIGHT, RIGHT, late]), [])
        self.assertIn('naps were late', judge.together([RIGHT, late, late])[0])

    def test_the_totals(self):
        bad = copy.deepcopy(RIGHT)
        bad['steps'][1].update(ok=None, error='timed out', took=4.0, date=4.0)
        total = judge.count([RIGHT, bad])
        self.assertEqual((total['rounds'], total['right'], total['steps'], total['asked'], total['answered']), (2, 1, 8, 2, 1))
        self.assertAlmostEqual(total['latest'], .0002)


if __name__ == '__main__':
    unittest.main()
