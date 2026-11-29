set -eu
RUN=$1; Q=/tmp/kbq-$RUN; P=; CASE=prep
. /tmp/kbq-scripts/common.sh
install -d -m 0700 "$Q" "$Q/sock" "$Q/state" "$Q/keys"
head -c 32 /dev/urandom > "$Q/keys/host.key"; chmod 0600 "$Q/keys/host.key"
"$BRIDGE" public-key "$Q/keys/host.key" > "$Q/keys/host.pub.json"
if [ "${2:-}" = third ]; then
  head -c 32 /dev/urandom > "$Q/keys/third.key"; chmod 0600 "$Q/keys/third.key"
  "$BRIDGE" public-key "$Q/keys/third.key" > "$Q/keys/third.pub.json"
fi
