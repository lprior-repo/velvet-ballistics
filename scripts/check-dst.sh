#!/usr/bin/env bash
# Backwards-compatible entry point for the workspace simulation campaign.
set -euo pipefail
cd "$(dirname -- "$0")/.."
exec cargo dst check
