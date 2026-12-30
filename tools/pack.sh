#!/bin/bash
# Packs what tools/build.sh made for others to download.  tools/pack.sh [BUILD] [RESULT]
# In it: the four programs, the tools that install them, timechamber.py, and the licences that belong to them. Beside it
# lies the package of virtax's Python client, if tools/client.sh has made one.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
build=${1:-$here/build}
result=${2:-$here/build/download}
version=$(cat "$build/VERSION")
name=timechamber-for-virtax-$version-x86_64
rm -rf "$result"
mkdir -p "$result/$name/tools" "$result/$name/virtax"
for program in virtax-vmm virtax-worker virtax-control vx; do
    install -m 755 "$build/$program" "$result/$name/$program"
    strip --strip-debug "$result/$name/$program"
done
cp "$build/VERSION" "$here/timechamber.py" "$here/LICENSE" "$result/$name/"
cp "$here"/tools/{install,virtax}.sh "$result/$name/tools/"
cp "$build/VERSION" "$result/$name/virtax/"
source=$build/virtax-$version
cp -r "$source/LICENSE" "$source/NOTICE" "$source/LICENSES" "$result/$name/virtax/"
cp "$source"/release/licenses/* "$result/$name/virtax/LICENSES/"
cat > "$result/$name/README" <<TEXT
Timechamber for virtax $version, on x86-64: skip the waiting, not the work.
https://github.com/creative-coder-2006/timechamber

  sudo tools/install.sh .        puts these four programs in the place of virtax's own on this server
  sudo tools/install.sh undo     puts virtax's own back
  tools/virtax.sh                installs virtax $version first, on an empty server to try things out

virtax-vmm, virtax-worker, virtax-control and vx are boxd's virtax with changes. They come under virtax's own licences,
which are in virtax/: PolyForm Noncommercial with the Virtax Small Company Exception, vx under Apache 2.0, and what runs in
the kernel under GPL 2.0. The changes in full: https://github.com/creative-coder-2006/timechamber/tree/main/virtax
timechamber.py and tools/ are under Apache 2.0, which is in LICENSE.
TEXT
tar -C "$result" --owner=0 --group=0 -c "$name" | zstd -q -19 -T0 -o "$result/$name.tar.zst"
cp "$here/tools/try.sh" "$result/try.sh"
cp "$build"/virtax-*.whl "$result/" 2> /dev/null || echo "there is no Python client: tools/client.sh makes it"
(cd "$result" && sums=$(find . -maxdepth 1 -type f -printf '%f\n' | sort | xargs sha256sum) && echo "$sums" > SHA256SUMS)
ls -l "$result"
