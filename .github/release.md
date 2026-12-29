Skip the waiting of virtax machines, not their work: `vx machine skip`.

On an empty Ubuntu server of your own with x86-64, KVM, Linux 6.17 or newer and `sudo` without a password:

```sh
curl -fsSL https://github.com/creative-coder-2006/timechamber/releases/latest/download/try.sh | bash
```

That installs virtax 0.1.26 if it is not there, puts four of its programs in place with Timechamber in them, starts a machine and has it
sleep for an hour. On a server that runs virtax 0.1.26 already, unpack the archive and run `sudo tools/install.sh .` in it;
`sudo tools/install.sh undo` puts virtax's own programs back.

This download was built by GitHub from this tag, and tried on an empty server before it appeared here. The four programs are boxd's
virtax with changes, under virtax's own licences, which are in the archive.
