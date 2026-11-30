#!/bin/sh
say() { systemd-cat --identifier=bench-check echo "bench-check: $*"; }
case $1 in
    read)
        bench-disks list | while read -r line; do say "list $line"; done
        for m in /media/bench/*; do
            findmnt -n "$m" >/dev/null || { say "$m not-mounted"; continue; }
            opts=$(findmnt -no OPTIONS "$m" | cut -d, -f1)
            file=none
            [ -f "$m/hello.txt" ] && file=$(tr -d '\n ' <"$m/hello.txt")
            if touch "$m/write-probe" 2>/dev/null; then write=ok; rm -f "$m/write-probe"; else write=denied; fi
            say "$m mode=$opts file=$file write=$write"
        done
        say "done $2"
        ;;
    write)
        m=$(ls -d /media/bench/"$2"* | head -n1)
        echo "written-$3" >"$m/from-bench.txt" && sync && say "$m wrote=$(cat "$m/from-bench.txt")" || say "$m wrote=failed"
        ;;
    hold)
        m=$(ls -d /media/bench/"$2"* | head -n1)
        say "holding $m"
        i=0
        while true; do
            i=$((i + 1))
            dd if=/dev/urandom of="$m/busy-$((i % 8))" bs=1M count=4 conv=fsync status=none
            [ "$i" = 3 ] && say "writer busy on $m"
        done
        ;;
esac
