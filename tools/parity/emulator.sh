# parity-emulator [start|stop|status]: the T5 parity AVD, headless.
#
# Its own AVD name and console port, so it runs next to T3's emulator
# (habits-api37_0 on 5580) without touching it. Same SDK, system image and
# adb as T3 (nix/android.nix). Sourced by nix/parity.nix, which sets
# ANDROID_SDK_ROOT and $parity / $cache.
#
#   PARITY_AVD           AVD name (parity-api37)
#   PARITY_PORT          console port (5590); the serial is emulator-$PARITY_PORT
#   PARITY_WIPE=1        wipe the AVD's user data on this boot
#   PARITY_BOOT_TIMEOUT  seconds (420)

avd="${PARITY_AVD:-parity-api37}"
port="${PARITY_PORT:-5590}"
serial="emulator-$port"
# Keys shared with T3 so either track's adb server can talk to both devices.
export ANDROID_USER_HOME="$cache/android"
export ANDROID_EMULATOR_HOME="$ANDROID_USER_HOME"
export ANDROID_AVD_HOME="$parity/avd"
mkdir -p "$ANDROID_USER_HOME" "$ANDROID_AVD_HOME"
log="$parity/emulator-$port.log"

emulator_up() { [ "$(adb -s "$serial" get-state 2>/dev/null || true)" = device ]; }
# The launcher execs into qemu, which keeps these arguments.
emulator_running() { pgrep -f -- "-avd $avd -port $port " >/dev/null; }

case "${1:-start}" in
  status)
    if emulator_up; then echo "$serial up"; else echo "$serial down"; fi
    exit 0
    ;;
  stop)
    if emulator_up; then adb -s "$serial" emu kill >/dev/null 2>&1 || true; fi
    for _ in $(seq 60); do
      emulator_running || break
      sleep 0.5
    done
    # Only ever our own AVD/port pair.
    if emulator_running; then pkill -f -- "-avd $avd -port $port " || true; fi
    echo "$serial stopped"
    exit 0
    ;;
  start) ;;
  *)
    echo "usage: parity-emulator [start|stop|status]" >&2
    exit 2
    ;;
esac

if emulator_up; then
  echo "$serial already running"
  exit 0
fi

# The newest google_apis x86_64 image the runtime SDK ships (T3's image).
sysdir="$(cd "$ANDROID_SDK_ROOT" && printf '%s\n' system-images/android-*/google_apis/x86_64 | grep -v '\*' | sort -V | tail -n 1)"
if [ -z "$sysdir" ]; then
  echo "parity-emulator: no google_apis x86_64 system image in $ANDROID_SDK_ROOT" >&2
  exit 1
fi
target="$(basename "$(dirname "$(dirname "$sysdir")")")"

# Hand-written AVD (no avdmanager), recreated when the SDK path moves.
# Screen: 1080x2400 at 420 dpi (411x914 dp), like T3's AVD.
if ! grep -qsF "$ANDROID_SDK_ROOT" "$ANDROID_AVD_HOME/$avd.avd/.sdk"; then
  rm -rf "${ANDROID_AVD_HOME:?}/$avd.avd"
  mkdir -p "$ANDROID_AVD_HOME/$avd.avd"
  printf '%s\n' \
    "avd.ini.encoding=UTF-8" \
    "path=$ANDROID_AVD_HOME/$avd.avd" \
    "target=$target" >"$ANDROID_AVD_HOME/$avd.ini"
  printf '%s\n' \
    "AvdId=$avd" \
    "avd.ini.displayname=$avd" \
    "abi.type=x86_64" \
    "hw.cpu.arch=x86_64" \
    "hw.cpu.ncore=4" \
    "hw.ramSize=4096" \
    "disk.dataPartition.size=6G" \
    "image.sysdir.1=$sysdir/" \
    "tag.id=google_apis" \
    "hw.lcd.width=1080" \
    "hw.lcd.height=2400" \
    "hw.lcd.density=420" \
    "hw.keyboard=yes" \
    "hw.gpu.enabled=yes" \
    "hw.gpu.mode=swiftshader_indirect" \
    "fastboot.forceColdBoot=yes" >"$ANDROID_AVD_HOME/$avd.avd/config.ini"
  echo "$ANDROID_SDK_ROOT" >"$ANDROID_AVD_HOME/$avd.avd/.sdk"
fi

if [ ! -w /dev/kvm ]; then
  echo "parity-emulator: /dev/kvm is not writable; the emulator needs KVM" >&2
  exit 1
fi

adb start-server >/dev/null
if emulator_running; then
  echo "::: $avd is already starting as $serial"
else
  wipe=()
  if [ "${PARITY_WIPE:-0}" = 1 ]; then wipe=(-wipe-data); fi
  echo "::: booting $avd ($target) as $serial (log: $log)"
  # swiftshader: CPU rendering, identical frames run to run.
  nohup emulator -avd "$avd" -port "$port" \
    -no-window -gpu swiftshader_indirect -no-snapshot \
    -no-boot-anim -no-audio -no-metrics "${wipe[@]}" \
    >"$log" 2>&1 &
fi

start=$SECONDS
deadline=$((SECONDS + ${PARITY_BOOT_TIMEOUT:-420}))
until [ "$(adb -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do
  if [ $((SECONDS - start)) -ge 5 ] && ! emulator_running; then
    echo "parity-emulator: emulator exited during boot; tail of $log:" >&2
    tail -n 40 "$log" >&2
    exit 1
  fi
  if [ "$SECONDS" -ge "$deadline" ]; then
    echo "parity-emulator: boot timed out; tail of $log:" >&2
    tail -n 40 "$log" >&2
    pkill -f -- "-avd $avd -port $port " || true
    exit 1
  fi
  sleep 2
done
echo "$serial booted in $((SECONDS - start))s"
