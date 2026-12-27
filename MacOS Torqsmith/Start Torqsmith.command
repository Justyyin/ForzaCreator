#!/bin/bash
# Double-click to start Torqsmith. Unpacks the app next to this file the first time.
cd "$(dirname "$0")" || exit 1
if [[ ! -d Torqsmith.app ]]; then
    ditto -x -k Torqsmith-macos.zip . || { read -r -p "Torqsmith-macos.zip is missing. Press Return to close."; exit 1; }
fi
open Torqsmith.app
