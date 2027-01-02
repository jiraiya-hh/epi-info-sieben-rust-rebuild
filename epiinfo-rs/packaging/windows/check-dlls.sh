#!/bin/sh

if [ "$#" -eq 0 ]; then
    echo "Give at least one .exe file to check." >&2
    exit 1
fi
if ! command -v objdump >/dev/null 2>&1; then
    echo "objdump is required to check DLL imports." >&2
    exit 1
fi

status=0
for exe do
    if [ ! -f "$exe" ]; then
        printf '%s: file not found\n' "$exe" >&2
        status=1
        continue
    fi
    if ! imports=$(LC_ALL=C objdump -p -- "$exe"); then
        printf '%s: objdump failed\n' "$exe" >&2
        status=1
        continue
    fi
    if ! EXE_TO_CHECK="$exe" LC_ALL=C awk '
        $1 == "DLL" && $2 == "Name:" {
            sub(/\r$/, "", $3)
            dll = tolower($3)
            if (dll == "kernel32.dll") kernel = 1
            if (dll ~ /^(vcruntime|msvcp|api-ms-win-crt-|ucrtbase|concrt|vcomp)/)
                blocked = blocked " " $3
        }
        END {
            file = ENVIRON["EXE_TO_CHECK"]
            if (blocked) print file ": imports" blocked
            if (!kernel) print file ": no kernel32.dll import found"
            exit (blocked || !kernel)
        }
    ' >&2 <<IMPORTS
$imports
IMPORTS
    then
        status=1
    fi
done
exit "$status"
