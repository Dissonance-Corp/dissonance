#!/bin/sh
# Production entrypoint (Dockerfile `prod`): migrations, then the release.
set -e

echo "==> Running database migrations..."
/app/bin/dissonance eval "Dissonance.Release.migrate()"

echo "==> Starting Dissonance..."
exec /app/bin/dissonance start
