#!/bin/bash
# On GitHub: what a test says at its end goes to its log, to the run's summary, and as a note to the run's page, where everybody
# can read it without signing in. benchmarks/gather.py fetches it from there.
while IFS= read -r line; do
    [ -n "$line" ] || continue
    echo "$line" >> "$GITHUB_STEP_SUMMARY"
    echo "::notice title=said::${line//%/%25}"
done
