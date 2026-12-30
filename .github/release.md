Skip the waiting of virtax machines, not their work: `vx machine skip`.

On an empty Ubuntu server of your own with x86-64, KVM, Linux 6.17 or newer and `sudo` without a password:

```sh
curl -fsSL https://github.com/creative-coder-2006/timechamber/releases/latest/download/try.sh | bash
```

That installs virtax 0.1.26 if there is none, puts four of its programs in place with Timechamber in them, starts a machine and has it
sleep for an hour. If the server runs virtax 0.1.26 or 0.1.27 already, it takes the programs for that one. `sudo tools/install.sh undo`, in
the folder that this makes, puts virtax's own programs back.

**New in 1.1.** What it waits for on the internet was compared with what a real browser really asked 136 websites
([how](https://github.com/creative-coder-2006/timechamber/blob/main/prove/README.md#what-it-guesses-against-the-truth)). Five mistakes
came out by which an answer could be missed, and all are mended. A sixth one showed in one of 10,650 random rounds, and is mended, too. It
also waits in vain less than a third as long as before. And on a server with much to do, machines whose time is skipped no longer slow
each other down. And there is one for virtax 0.1.27, too.

From Python: `virtax-0.1.26+timechamber-py3-none-any.whl` is virtax's own client with two calls more, for `pip install`. For a server with
virtax 0.1.27 there is one, too.

```python
with virtax.Client() as client:
    client.machine.skip(machine, length=timedelta(days=1))     # a day of its life
    with client.machine.skipping(web, database, cache):        # for as long as the block lasts
        run_the_tests()
```

All of this was built by GitHub from this tag, and tried on an empty server before it appeared here. The four programs are boxd's virtax
with changes, under virtax's own licences, which are in the archive. The Python client is under Apache 2.0, as virtax's own is.
