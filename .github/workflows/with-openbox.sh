#!/usr/bin/env bash
# Use inside a fresh xvfb-run display. Openbox changes directory on startup.
set -eu
log="${RUNNER_TEMP:-/tmp}/silvan-openbox-$$.log"
openbox --sm-disable --config-file "$PWD/.github/workflows/runtime-openbox.xml" >"$log" 2>&1 &
wm=$!
trap 'kill "$wm" 2>/dev/null || true' EXIT
for attempt in {1..50}; do
    if xprop -root _NET_SUPPORTING_WM_CHECK | grep -q "window id"; then
        "$@"
        exit 0
    fi
    kill -0 "$wm" 2>/dev/null || break
    sleep 0.1
done
cat "$log" >&2
echo "Openbox did not take ownership of $DISPLAY" >&2
exit 1
