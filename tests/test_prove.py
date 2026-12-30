"""What the tests on real machines do when virtax loses one of their commands. Needs Linux or a Mac, no virtax."""
import pathlib, sys, unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / 'prove'))
try:
    import prove
except ImportError:
    prove = None

GONE = "vx machine exec: error: the machine's worker, or init in the machine, does not answer"


@unittest.skipIf(prove is None, 'needs Linux or a Mac')
class Lost(unittest.TestCase):
    def given(self, *ends):
        """What `inside` makes of commands that end like these, and how many it gave."""
        with mock.patch.object(prove, 'vx', side_effect=ends) as vx, mock.patch.object(prove, 'lost', []) as lost:
            try:
                return prove.inside('m', 'true'), vx.call_count, len(lost)
            except prove.Broken as error:
                return str(error), vx.call_count, len(lost)

    def test_a_lost_command_is_given_once_more(self):
        self.assertEqual(self.given('said\n'), ('said', 1, 0))
        self.assertEqual(self.given(prove.Broken(GONE), 'said\n'), ('said', 2, 1))
        self.assertEqual(self.given(prove.Broken(GONE), prove.Broken(GONE)), (GONE, 2, 1), 'a machine that never answers is broken')

    def test_a_command_that_fails_is_not(self):
        self.assertEqual(self.given(prove.Broken('cat: no such file')), ('cat: no such file', 1, 0))

    def test_what_goes_on_by_itself_begins_once(self):
        with mock.patch.object(prove, 'vx', side_effect=[prove.Broken(GONE), '']) as vx, mock.patch.object(prove, 'lost', []):
            prove.begin('m', 'sleep 9 > /dev/null')
        first, second = (call.args[-1] for call in vx.call_args_list)
        self.assertEqual(first, second)
        self.assertRegex(first, r'^\[ -e (/tmp/began-\d+) \] \|\| \{ : > \1; nohup sleep 9 > /dev/null & \}$')


if __name__ == '__main__':
    unittest.main()
