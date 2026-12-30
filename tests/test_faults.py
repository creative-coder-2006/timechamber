"""The monitors with a fault in them: whether virtax's source is as it was after each has been built."""
import pathlib, sys, tempfile, unittest
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / 'prove'))
import faults


class Faults(unittest.TestCase):
    def test_every_change_is_taken_back(self):
        for fault in faults.FAULTS:
            changes = [(fault.file, fault.old, fault.new), *([fault.also] if fault.also else [])]
            with self.subTest(fault.name), tempfile.TemporaryDirectory() as source:
                files = {}
                for file, old, _ in changes:
                    files[file] = files.get(file, '') + f'before\n{old}\nafter\n'
                for file, text in files.items():
                    path = pathlib.Path(source, faults.VM, file)
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_text(text)

                def cargo(command, **_):
                    for file, _, new in changes if command[0] == 'cargo' else []:
                        self.assertIn(new, pathlib.Path(source, faults.VM, file).read_text())
                    return mock.Mock(returncode=0)

                with mock.patch.object(faults.subprocess, 'run', side_effect=cargo):
                    faults.build(source, source, pathlib.Path(source, 'faulty'), [fault.name], quiet=True)
                for file, text in files.items():
                    self.assertEqual(pathlib.Path(source, faults.VM, file).read_text(), text)


if __name__ == '__main__':
    unittest.main()
