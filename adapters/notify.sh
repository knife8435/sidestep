#!/bin/sh
# Call with two literal arguments, e.g. sh adapters/notify.sh build done
export LC_ALL=C
port=${SIDESTEP_PORT-47321}
case "$port" in ''|0*|*[!0-9]*|??????*) exit 0 ;; esac
[ "$port" -le 65535 ] || exit 0
case "$1" in ''|preview|[!a-z0-9]*|*[!a-z0-9_.-]*) exit 0 ;; esac
[ "${#1}" -le 40 ] || exit 0
case "$2" in
  idle|flee|thinking|working|needs_approval|interrupted|error|done|reviewing|delegating|reading|editing|running|searching) ;;
  *) exit 0 ;;
esac
# Ignore curl defaults, bypass proxies, disconnect all hook streams and return.
curl -q --silent --noproxy '*' --max-time 0.25 \
  --header 'Content-Type: application/json' \
  --data "{\"source\":\"$1\",\"state\":\"$2\"}" \
  "http://127.0.0.1:$port/state" </dev/null >/dev/null 2>&1 &
exit 0
