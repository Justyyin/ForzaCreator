#!/bin/bash
# Double-click to start ForzaCreator. Unpacks the app next to this file the first time.
cd "$(dirname "$0")" || exit 1
if [[ ! -d ForzaCreator.app ]]; then
    ditto -x -k ForzaCreator-macos.zip . || { read -r -p "ForzaCreator-macos.zip is missing. Press Return to close."; exit 1; }
fi
open ForzaCreator.app
