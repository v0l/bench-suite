#!/bin/sh
say() { echo "bench-hw: $*"; }
uid=$(id -u bench)
user() { runuser -u bench -- env XDG_RUNTIME_DIR=/run/user/$uid DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$uid/bus "$@"; }

for _ in $(seq 1 120); do
    [ -S /run/user/$uid/pipewire-0 ] && user pw-cli ls Node 2>/dev/null | grep -q 'Audio/Sink' && break
    sleep 1
done

for unit in bluetooth NetworkManager; do
    say "service $unit $(systemctl is-active $unit)"
done
say "bluetooth enabled $(systemctl is-enabled bluetooth)"
/usr/libexec/bluetooth/bluetoothd -n >/run/bluetoothd.log 2>&1 &
sleep 3
say "bluetoothd on dbus $(busctl list --no-pager 2>/dev/null | grep -c '^org.bluez ')"
say "process bluetoothd $(pgrep -c bluetoothd)"
say "process NetworkManager $(pgrep -c NetworkManager)"
say "process pipewire $(pgrep -u bench -c -x pipewire)"
say "process wireplumber $(pgrep -u bench -c -x wireplumber)"
say "process pipewire-pulse $(pgrep -u bench -c -x pipewire-pulse)"
say "sinks $(user pw-cli ls Node 2>/dev/null | grep -c 'Audio/Sink')"
user pw-cli ls Node 2>/dev/null | grep 'node.name\|media.class' | while read -r l; do say "node $l"; done
say "rfkill $(rfkill list 2>&1 | head -n1 | tr -d '\n')"

for m in ftdi_sio ch341 cp210x cdc_acm pl2303 usbtmc uvcvideo btusb usbhid; do
    if modinfo -n "$m" >/dev/null 2>&1 || grep -q "/$m.ko" /lib/modules/$(uname -r)/modules.builtin; then
        say "module $m present"
    else
        say "module $m MISSING"
    fi
done
say "hidraw $(grep -c hidraw /proc/devices)"
say "blacklist $(modprobe -c | grep -c 'blacklist dvb_usb_rtl28xxu')"
say "loaded $(lsmod | awk '$1 == "ftdi_sio" || $1 == "usbtmc" {print $1}' | tr '\n' ' ')"

for _ in $(seq 1 30); do
    [ -e /dev/ttyUSB0 ] && break
    sleep 1
done
if [ -e /dev/ttyUSB0 ]; then
    udevadm settle
    say "ttyUSB0 tags $(udevadm info -q property -n /dev/ttyUSB0 | grep '^CURRENT_TAGS=')"
    say "ttyUSB0 acl $(getfacl -p /dev/ttyUSB0 2>/dev/null | grep '^user:bench')"
    say "ttyUSB0 mode $(ls -l /dev/ttyUSB0)"
    say "ttyUSB0 open $(user sh -c 'exec 3<>/dev/ttyUSB0 && echo ok' 2>&1)"
else
    say "ttyUSB0 missing"
    for d in /sys/bus/usb/devices/*; do say "usb $(basename $d) $(cat $d/idVendor 2>/dev/null) $(cat $d/idProduct 2>/dev/null)"; done
    dmesg | grep -i 'usb 1-3\|usb 1-4\|ftdi_sio\|ttyUSB\|xhci' | tail -n 15 | while read -r l; do say "dmesg $l"; done
fi
say "verify $(udevadm verify /usr/lib/udev/rules.d/70-bench-*.rules /usr/lib/udev/rules.d/99-radio-tool.rules /usr/lib/udev/rules.d/60-testbench-hantek.rules 2>&1 | tail -n1)"
say "done"
