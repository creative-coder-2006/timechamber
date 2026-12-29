"""The command against a stand-in for the monitor, which keeps a clock of its own. Needs Linux or a Mac, no virtax."""
import argparse, os, pathlib, socket, sys, tempfile, threading, unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))
import timechamber


def machine(id, name=None, phase='running', disk='dsk_a'):
    return dict(id=id, name=name, phase=phase, shape=dict(devices=[dict(kind='net'), dict(kind='block', disk=disk)]))


class Monitor(threading.Thread):
    """Answers as chamber.rs does, for one caller after another."""

    def __init__(self, path):
        super().__init__(daemon=True)
        self.orders, self.lived = [], 0
        self.listener = socket.socket(socket.AF_UNIX)
        self.listener.bind(path)
        self.listener.listen()

    def run(self):
        while True:
            caller, _ = self.listener.accept()
            with caller, caller.makefile('r') as lines:
                for line in lines:
                    word, *more = line.split()
                    self.orders.append(line.strip())
                    if word in ('live', 'real'):
                        self.lived += int(more[0])
                        said = f'ok {more[0]} 1000000 7 0'
                    elif word in ('here', 'hold', 'free', 'patience', 'with'):
                        said = 'ok'
                    else:
                        said = 'failed no such order'
                    try:
                        caller.sendall((said + '\n').encode())
                    except OSError:  # this caller did not wait for its turn
                        break


@unittest.skipUnless(hasattr(socket, 'AF_UNIX'), 'needs unix sockets')
class Command(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.path = os.path.join(self.folder.name, 'vmm.1.time')
        self.monitor = Monitor(self.path)
        self.monitor.start()
        self.chamber = timechamber.Chamber(self.path)
        self.addCleanup(self.chamber.close)

    def test_a_span_is_lived_to_the_nanosecond(self):
        lived, _, leaps, _ = timechamber.skip(self.chamber, 3600)
        self.assertAlmostEqual(lived, 3600)
        self.assertEqual(self.monitor.lived, 3600 * 10**9)
        self.assertGreater(leaps, 0)

    def test_it_stops_when_the_command_has_ended(self):
        left = iter([True, True, False])
        timechamber.skip(self.chamber, going=lambda: next(left))
        self.assertEqual(sum(order.startswith('live') for order in self.monitor.orders), 2)

    def test_what_the_monitor_refuses_is_said(self):
        with self.assertRaisesRegex(timechamber.Refused, 'no such order'):
            self.chamber.ask('dance')

    def test_patience(self):
        self.chamber.patience(110, whole_calls=True)
        self.assertEqual(self.monitor.orders[-1], 'patience 110000000000 whole')

    def test_several_share_the_time_of_the_first(self):
        with mock.patch.object(timechamber, 'BY_DISK', self.folder.name):
            others = [machine(f'mch_{disk}', disk=disk) for disk in ('dsk_a', 'dsk_b')]
            for other in others:
                Monitor(os.path.join(self.folder.name, timechamber.disks(other).pop())).start()
            self.chamber.share([])
            self.assertEqual(self.monitor.orders, [])
            self.chamber.share(others)
        self.assertEqual(self.monitor.orders, [f'with {self.folder.name}/dsk_a {self.folder.name}/dsk_b'])

    def test_a_machine_is_found_by_its_disk(self):
        with mock.patch.object(timechamber, 'BY_DISK', self.folder.name):
            for disk in ('dsk_a', 'dsk_b'):
                Monitor(os.path.join(self.folder.name, disk)).start()
                found = timechamber.find(machine('mch_1', disk=disk))
                self.assertTrue(found.path.endswith(disk))
                found.close()
            with self.assertRaisesRegex(timechamber.Refused, 'no time control here'):
                timechamber.find(machine('mch_1', disk='dsk_c'))

    def test_a_machine_that_somebody_else_controls_is_refused_at_once(self):
        Monitor(os.path.join(self.folder.name, 'dsk_a')).start()
        with mock.patch.object(timechamber, 'BY_DISK', self.folder.name):
            first = timechamber.find(machine('mch_1', disk='dsk_a'))
            with self.assertRaisesRegex(timechamber.Refused, 'somebody else'):
                timechamber.find(machine('mch_1', disk='dsk_a'))
            first.close()
            timechamber.find(machine('mch_1', disk='dsk_a'), patience=5).close()


class Names(unittest.TestCase):
    def named(self, name, *machines):
        with mock.patch.object(timechamber, 'vx', lambda *_: dict(machines=list(machines))):
            return timechamber.named(name)['id']

    def test_by_name_or_id(self):
        both = machine('mch_1', 'one'), machine('mch_2', 'two')
        self.assertEqual(self.named('two', *both), 'mch_2')
        self.assertEqual(self.named('mch_1', *both), 'mch_1')

    def test_of_several_the_one_that_runs(self):
        self.assertEqual(self.named('one', machine('mch_1', 'one', 'stopped'), machine('mch_2', 'one')), 'mch_2')

    def test_what_cannot_be_told_is_refused(self):
        for machines, why in (((), 'no machine'), ((machine('mch_1', 'one', 'stopped'),), 'does not run'), ((machine('mch_1', 'one'), machine('mch_2', 'one')), '2 machines')):
            with self.assertRaisesRegex(timechamber.Refused, why):
                self.named('one', *machines)


class Spans(unittest.TestCase):
    def test_spans(self):
        for text, seconds in (('90', 90), ('90s', 90), ('1.5m', 90), ('2h', 7200), ('4d', 345600)):
            self.assertEqual(timechamber.span(text), seconds)
        for text in ('', 'soon', '-1s', '3w'):
            with self.assertRaises(argparse.ArgumentTypeError):
                timechamber.span(text)

    def test_how_a_span_is_said(self):
        self.assertEqual(timechamber.said(83.6), '83.6 seconds')
        self.assertEqual(timechamber.said(3657), '61.0 minutes')
        self.assertEqual(timechamber.said(349285), '4.0 days')


if __name__ == '__main__':
    unittest.main()
