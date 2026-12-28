#!/bin/sh
# Serve the app at http://localhost:8500 (this computer only).
cd "$(dirname "$0")/web" && exec python3 -m http.server 8500 --bind 127.0.0.1
