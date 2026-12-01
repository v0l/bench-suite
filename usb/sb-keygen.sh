#!/usr/bin/env bash
# Makes the bench suite Secure Boot signing key, offline, once.
#
#   usb/sb-keygen.sh DIR [NAME]
#
# Writes DIR/bench-sb.key (private, keep it secret), DIR/bench-sb.crt and DIR/bench-sb.der.
set -euo pipefail

dir=${1:?usage: usb/sb-keygen.sh DIR [NAME]}
name=${2:-Bench Suite Secure Boot}
mkdir -p "$dir"
key=$dir/bench-sb.key
crt=$dir/bench-sb.crt
der=$dir/bench-sb.der
for f in "$key" "$crt" "$der"; do
    [ -e "$f" ] && { echo "$f already exists, not replacing it" >&2; exit 1; }
done

umask 077
openssl req -x509 -new -newkey rsa:2048 -sha256 -nodes -days 7300 \
    -subj "/CN=$name/" \
    -addext "basicConstraints=critical,CA:FALSE" \
    -addext "keyUsage=digitalSignature" \
    -addext "extendedKeyUsage=codeSigning" \
    -addext "subjectKeyIdentifier=hash" \
    -keyout "$key" -out "$crt" 2>/dev/null
openssl x509 -in "$crt" -outform DER -out "$der"
chmod 0600 "$key"
chmod 0644 "$crt" "$der"

cat <<EOF
Made the key for "$name":

  $key  private key: the CI secret BENCH_SB_KEY (paste the whole file), and one offline backup
  $crt  certificate: the CI secret BENCH_SB_CERT (paste the whole file)
  $der  the same certificate as DER, what users enrol; build.sh puts it on the stick for them

Fingerprint:
$(openssl x509 -in "$crt" -noout -fingerprint -sha256)

Build a signed image with:
  BENCH_SB_KEY=$key BENCH_SB_CERT=$crt usb/build.sh ...

Never commit the key. If it leaks, make a new one: every user enrols the new certificate again.
EOF
