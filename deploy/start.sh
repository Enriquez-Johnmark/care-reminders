#!/bin/sh
# Starts the demo in its container: waits for its own FHIR server (which
# shares this container's network, so it is on 127.0.0.1), then serves. Each
# demo reset loads the made-up patients into that server itself. Settings come
# from the environment; see the README's "Live demo" section.
set -eu
for _ in $(seq 1 120); do
    curl -sf "$DEMO_FHIR_URL/metadata" >/dev/null && break
    sleep 2
done
exec care-reminders serve
