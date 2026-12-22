#!/usr/bin/env bash
# usage: runlabs.sh BIN OUTFILE [lab ...]
# Every lab gets its own temp XDG dirs; never touches the real profile. Prints one "== lab rc=N" line per lab.
BIN=$1; OUT=$2; shift 2
if ! "$BIN" --help 2>/dev/null | grep -q -- '--lab-'; then
  echo "ERROR: $BIN was built without --features labs (rebuild with: cargo build --manifest-path crates/mmbrowser/Cargo.toml --features labs)" >&2
  exit 2
fi
REPO=$(cd "$(dirname "$0")/.." && pwd)
T=$(mktemp -d /tmp/mmb-labs.XXXXXX)
python3 $REPO/scripts/fixture_server.py 0 > $T/srv.log 2>&1 &
SP=$!
sleep 1
PORT=$(awk -F= '/READY port=/{print $2}' $T/srv.log | tr -d '\r')
U="http://127.0.0.1:$PORT"
declare -A A
A[keys]="--tabs 1 --url $U/ --lab-keys"
A[urlbar]="--tabs 1 --url $U/ --lab-urlbar"
A[resume]="--tabs 2 --url $U/long.html --url2 about:blank --suspend-after 3 --lab-resume"
A[zoom]="--tabs 1 --url $U/ --lab-zoom"
A[10tab]="--tabs 10 --max-live 5 --url $U/long.html --url2 $U/long2.html --lab-10tab"
A[close-middle]="--tabs 3 --url $U/ --lab-close-middle"
A[adblock]="--tabs 3 --url $U/t1.html --url2 $U/t2.html --url3 $U/t3.html --lab-adblock"
A[close-suspend]="--tabs 2 --url $U/busy.html --url2 about:home --suspend-after 1 --lab-close-suspend"
A[stress]="--tabs 30 --suspend-after 1 --url $U/ --lab-stress"
A[split]="--tabs 2 --url $U/long.html --url2 $U/long2.html --lab-split"
A[idle]="--tabs 2 --url $U/ --suspend-after 5 --lab-idle"
A[downloads]="--url $U/ --lab-downloads"
A[perms]="--url $U/perms.html --lab-perms"
A[print]="--tabs 1 --url $U/ --lab-print"
A[tabs]="--url about:blank --lab-tabs"
A[settings]="--url about:blank --lab-settings"
A[single-instance]="--url about:blank --lab-single-instance"
A[crash]="--url about:blank --lab-crash"
A[tls]="--url about:blank --lab-tls"
A[clear-data]="--url about:blank --lab-clear-data"
A[private]="--url about:blank --lab-private"
A[tor]="--url about:blank --lab-tor"
A[https-only]="--url about:blank --lab-https-only"
A[site-zoom]="--url about:blank --lab-site-zoom"
A[view-source]="--url about:blank --lab-view-source"
A[reader]="--url about:blank --lab-reader"
A[dark]="--url about:blank --lab-dark"
A[bookmarks]="--url about:blank --lab-bookmarks"
A[sandbox]="--url about:blank --lab-sandbox"
A[scheme-guard]="--url about:blank --lab-scheme-guard"
A[memlimit]="--url about:blank --lab-memlimit"
A[cache-cap]="--url about:blank --lab-cache-cap"
A[procnames]="--url about:blank --lab-procnames"
A[procrelease]="--url about:blank --lab-procrelease"
A[pages]="--url about:blank --lab-pages"
LABS=("$@"); [ ${#LABS[@]} -eq 0 ] && LABS=("${!A[@]}")
: > $OUT
for l in "${LABS[@]}"; do
  D=$T/$l; mkdir -p $D/data $D/config $D/cache $D/dl; mkdir -m 700 $D/run
  EX=""; [ $l = perms ] && EX="MMB_MOCK_CAPTURE=1"
  env $EX XDG_DATA_HOME=$D/data XDG_CONFIG_HOME=$D/config XDG_CACHE_HOME=$D/cache XDG_RUNTIME_DIR=$D/run MM_DOWNLOAD_DIR=$D/dl timeout 240 $BIN ${A[$l]} > $D/log 2>&1
  rc=$?
  echo "== $l rc=$rc :: $(grep -hE 'SUMMARY|PASS|FAIL' $D/log | grep -v 'VK_ERROR' | tail -2 | tr '\n' '|')" | tee -a $OUT
  cp $D/log $OUT.$l.log
done
kill $SP 2>/dev/null
