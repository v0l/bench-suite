#!/bin/sh
dir=/var/lib/bench/home/netcheck
say() { echo "bench-net: $*"; }
case $1 in
    all)
        sh "$0" wifi
        sh "$0" state
        ;;
    wifi)
        systemctl stop NetworkManager wpa_supplicant
        modprobe mac80211_hwsim radios=2 || { say "hwsim load failed"; exit 1; }
        iw reg set US
        for _ in $(seq 1 50); do
            [ "$(iw dev | grep -c Interface)" -ge 2 ] && break
            sleep 0.2
        done
        cp $dir/hostapd /run/hostapd
        cp $dir/busybox /run/busybox
        chmod 0755 /run/hostapd /run/busybox
        bb=/run/busybox
        $bb ip addr flush dev wlan1
        $bb ip addr add 10.77.0.1/24 dev wlan1
        $bb ip link set wlan1 up
        cat >/run/bench-ap.conf <<EOF
interface=wlan1
driver=nl80211
country_code=US
ssid=BenchTest
hw_mode=g
channel=6
wpa=2
wpa_key_mgmt=WPA-PSK
rsn_pairwise=CCMP
wpa_passphrase=benchtest123
EOF
        cat >/run/bench-dhcp.conf <<EOF
start 10.77.0.50
end 10.77.0.90
interface wlan1
lease_file /run/bench-dhcp.leases
opt router 10.77.0.1
EOF
        /run/hostapd -B -P /run/bench-ap.pid /run/bench-ap.conf >/run/bench-ap.log 2>&1
        $bb udhcpd /run/bench-dhcp.conf
        say "access point BenchTest up on wlan1"
        mkdir -p /run/NetworkManager/conf.d
        printf '[keyfile]\nunmanaged-devices=interface-name:wlan1\n' >/run/NetworkManager/conf.d/10-ap.conf
        systemctl start NetworkManager
        for _ in $(seq 1 30); do
            nmcli -t -f SSID device wifi list ifname wlan0 --rescan yes 2>/dev/null | grep -q BenchTest && break
            sleep 2
        done
        nmcli -t -f SSID,SIGNAL,SECURITY device wifi list ifname wlan0 | while read -r l; do say "scan $l"; done
        ;;
    state)
        for _ in $(seq 1 60); do
            nmcli -t -f GENERAL.STATE device show wlan0 2>/dev/null | grep -q '(connected)' && break
            sleep 1
        done
        say "wlan0 $(nmcli -t -f GENERAL.STATE,GENERAL.CONNECTION device show wlan0 | tr '\n' ' ')"
        say "connectivity $(nmcli -t -f CONNECTIVITY general)"
        say "saved $(ls /etc/NetworkManager/system-connections | tr '\n' ' ')"
        ;;
esac
