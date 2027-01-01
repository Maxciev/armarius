# $1 rounds, $2 label ; 10 at once, the two arms turn by turn
T=$(cat "$RUNNER_TEMP/test-path"); [ -x "$T" ] || { echo "no test program: $T"; exit 1; }
N=folder::watch::tests::the_fields_changed_from_outside_are_told_once
out=$(mktemp -d)
for r in $(seq 1 $1); do for arm in before after; do
  pids=""
  for i in 1 2 3 4 5 6 7 8 9 10; do
    ( [ "$2" = sweep ] && export TRIAL_SLEEP=$((240 + (r * 10 + i) * 7 % 200)); [ $arm = after ] && export TRIAL_AFTER=1; "$T" --exact $N --nocapture > "$out/$arm-$r-$i.log" 2>&1; echo $? > "$out/$arm-$r-$i.code" ) &
    pids="$pids $!"
  done
  wait $pids
done; done
for arm in before after; do
  ok=$(cat "$out"/$arm-*.code | grep -c '^0$'); ko=$(cat "$out"/$arm-*.code | grep -vc '^0$')
  ran=$(cat "$out"/$arm-*.log | grep -c "running 1 test")
  echo "RESULT $2 $arm ok=$ok failed=$ko ran=$ran"
  for c in "$out"/$arm-*.code; do [ "$(cat $c)" = 0 ] || grep -h "panicked" -A1 "${c%.code}.log"; done | sed 's/([0-9]*)//' | sort | uniq -c | sed "s/^/CAUSE $2 $arm /"
  cat "$out"/$arm-*.log | awk '/ named/{b=$1} /own write noted/{print $1-b}' | sort -n | awk -v l="$2 $arm" '{a[NR]=$1; if ($1>300) n++} END{print "NAMED TO NOTED ms", l, "median", a[int((NR+1)/2)], "most", a[NR], a[NR-1], a[NR-2], "above 300:", n}'
  # how long after the own write had its name (ms, below 0: before) the watching asked whose it was, the nearest of each run
  for f in "$out"/$arm-*.log; do awk '/OWN CHANGE/{o=1} / named/&&o&&!b{b=$1} /news asked/{a[++n]=$1} END{m="";for(i=1;i<=n;i++){d=a[i]-b;if(m==""||(d<0?-d:d)<(m<0?-m:m))m=d} if(b)print int(m)}' "$f"; done | awk -v l="$2 $arm" '{k=$1<-500?"before -500":$1<-100?"-500 to -100":$1<0?"-100 to 0":$1<20?"0 to 20":$1<100?"20 to 100":$1<300?"100 to 300":"after 300"; c[k]++} END{for(k in c)print "LOOKED", l, k, c[k]}'
  # the last event of the start, after the watching began
  for f in "$out"/$arm-*.log; do awk '/WATCHED/{w=$1} /OWN CHANGE/{exit} /event/{e=$1} END{print (e==""?"none":int((e-w)/50)*50)}' "$f"; done | sort -n | uniq -c | sed "s/^/LAST EVENT OF THE START ms $2 $arm /"
  n=0; for c in "$out"/$arm-*.code; do [ "$(cat $c)" = 0 ] && continue; n=$((n+1)); [ $n -gt 3 ] && break; echo "--- $2 $arm $c"; grep -v "^$" "${c%.code}.log" | cut -c1-260 | head -70; done
done
