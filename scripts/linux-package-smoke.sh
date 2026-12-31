#!/usr/bin/env bash
# Run only on an ephemeral GitHub-hosted Linux validation runner.
set -euo pipefail
[[ "${GITHUB_ACTIONS:-}" == true && "${RUNNER_OS:-}" == Linux ]] || exit 2
isolated() {
  local links v4 v6
  links=$(ip -o link show) || return 1
  v4=$(ip -4 route show default) || return 1
  v6=$(ip -6 route show default) || return 1
  [[ $(printf '%s\n' "$links" | cut -d: -f2 | tr -d ' ') == lo && -z "$v4" && -z "$v6" ]]
}
if [[ "${1:-}" == --inside ]]; then
  [[ $# -eq 4 && $(id -u) != 0 ]]
  mode=$4
  [[ "$mode" == ordinary || "$mode" == bundled-local ]]
  isolated || { echo "Network isolation unavailable"; exit 1; }
  profile=$2; binary=$3
  [[ -d "$profile" && -x "$binary" ]]
  openbox --sm-disable >"$profile/wm.log" 2>&1 & wm=$!
  app=0
  cleanup() {
    if [[ "$app" -gt 0 ]] && kill -0 "$app" 2>/dev/null; then
      kill -TERM "$app" 2>/dev/null || true
      for _ in 1 2 3; do kill -0 "$app" 2>/dev/null || break; sleep 1; done
      kill -KILL "$app" 2>/dev/null || true
      wait "$app" || true
    fi
    kill -TERM "$wm" 2>/dev/null || true
    wait "$wm" 2>/dev/null || true
  }
  trap cleanup EXIT
  # Allow window manager readiness; the later assertion also confirms a mapped main window.
  for _ in {1..10}; do
    xprop -root _NET_SUPPORTING_WM_CHECK 2>/dev/null | grep -q 'window id #' && break
    sleep 1
  done
  xprop -root _NET_SUPPORTING_WM_CHECK | grep -q 'window id #'
  launch=("$binary")
  title_pattern="^Pidailey .*Server"
  if [[ "$mode" == bundled-local ]]; then
    launch+=(--local-workspace-preview)
    title_pattern="^Pidailey$"
  fi
  "${launch[@]}" >"$profile/app.log" 2>&1 & app=$!
  window=""
  for ((i=0;i<50;i++)); do
    kill -0 "$app" 2>/dev/null || { echo "App exited before visible window"; exit 1; }
    # The splash and local window have the same title. A title-only check
    # would falsely accept the splash. Require full-size mapped workspace.
    while IFS= read -r candidate; do
      [[ "$candidate" =~ ^[0-9]+$ ]] || continue
      bounds=$(xwininfo -id "$candidate" 2>/dev/null) || continue
      grep -q "Map State: IsViewable" <<<"$bounds" || continue
      width=$(awk '/^[[:space:]]*Width:/ {print $2;exit}' <<<"$bounds")
      height=$(awk '/^[[:space:]]*Height:/ {print $2;exit}' <<<"$bounds")
      [[ "$width" =~ ^[0-9]+$ && "$height" =~ ^[0-9]+$ ]] || continue
      if [[ "$mode" == bundled-local ]]; then
        ((width>=900 && height>=600)) || continue
      fi
      window=$candidate; break
    done < <(xdotool search --onlyvisible --all --pid "$app" --name "$title_pattern" 2>/dev/null || true)
    [[ -n "$window" ]] && break
    sleep 1
  done
  [[ -n "$window" ]] || { echo "No visible main app window"; exit 1; }
  xwininfo -id "$window" | grep -q "Map State: IsViewable"
  if [[ "$mode" == bundled-local ]]; then
    # Verify the actual rendered local sign-in screen, not just the native
    # title or static HTML. This is a completely fresh unprivileged home,
    # inside a network namespace without any non-loopback interfaces.
    # No credentials, approval link, or native IPC test injection is used.
    rendered=0
    for ((i=0;i<8;i++)); do
      kill -0 "$app" 2>/dev/null || exit 1
      if timeout 5s import -window "$window" "$profile/workspace.png" 2>/dev/null; then
        caption=$(timeout 10s tesseract "$profile/workspace.png" stdout --psm 11 2>/dev/null || true)
        normalized=$(printf '%s' "$caption" | tr '\n' ' ' | tr '[:upper:]' '[:lower:]' | tr -s '[:space:]' ' ')
        if grep -Fq 'sign in to pidailey' <<<"$normalized" &&
           grep -Fq 'authenticate securely in your browser' <<<"$normalized" &&
           ! grep -Eq 'local runs|create run|server workspace|verify your session' <<<"$normalized"; then
          rendered=1;break
        fi
      fi
      sleep 1
    done
    [[ "$rendered" == 1 ]] || { echo "Signed-out bundled workspace marker was not rendered"; exit 1; }
    # No ordinary remote window or surviving splash may be visible.
    mapfile -t windows < <(xdotool search --onlyvisible --all --pid "$app" --name "^Pidailey" 2>/dev/null || true)
    [[ ${#windows[@]} -eq 1 && "${windows[0]}" == "$window" ]] || { echo "Unexpected app window(s)"; exit 1; }
    isolated
    echo "Rendered offline bundled workspace: signed-out screen, no visible run actions"
  else
    echo "Visible main Pidailey X11 window verified (no content/auth assertion)"
  fi
  timeout 8s xdotool windowactivate --sync "$window"
  [[ $(xdotool getactivewindow) == "$window" ]]
  if [[ "$mode" == bundled-local ]]; then
    # Window's normal WM close is required to close the standalone preview.
    # Do not kill/terminate to satisfy the graceful-exit assertion.
    xdotool key --clearmodifiers alt+F4
  else
    xdotool key --clearmodifiers ctrl+q
  fi
  for ((i=0;i<15;i++)); do
    if ! kill -0 "$app" 2>/dev/null; then
      wait "$app"; app=0
      echo "Pidailey Quit exited successfully (0)"
      exit 0
    fi
    sleep 1
  done
  echo "Quit did not complete"; exit 1
fi
[[ $# -ge 1 && $# -le 2 && -f "$1" && "$1" == *.deb ]] || exit 2
mode=${2:-ordinary}
[[ "$mode" == ordinary || "$mode" == bundled-local ]] || exit 2
if [[ "$mode" == bundled-local ]]; then
  command -v import >/dev/null && command -v tesseract >/dev/null || exit 2
fi
deb=$(realpath "$1"); script=$(realpath "$0")
[[ $(dpkg-deb --field "$deb" Architecture) == amd64 ]]
package=$(dpkg-deb --field "$deb" Package)
[[ "$package" =~ ^[a-z0-9][a-z0-9.+-]{1,100}$ ]]
version=$(dpkg-deb --field "$deb" Version)
[[ -n "$version" ]]
if dpkg-query -W "$package" >/dev/null 2>&1; then
  echo "The package is already present; expected a clean runner"
  exit 1
fi
# Acquire dependencies without executing the verified package, then install
# with network egress unavailable even to its Debian maintainer scripts.
sudo -n apt-get install --download-only -y --no-install-recommends "$deb"
timeout --kill-after=10s 180s sudo -n unshare --net -- bash -c '
 set -euo pipefail
 links=$(ip -o link show) || exit 1
 v4=$(ip -4 route show default) || exit 1
 v6=$(ip -6 route show default) || exit 1
 [[ $(printf "%s\n" "$links" | cut -d: -f2 | tr -d " ") == lo && -z "$v4" && -z "$v6" ]] || exit 1
 # APT Jammy can lose the absolute local .deb filename when a
 # download-only transaction is followed by --no-download. Keep the exact
 # local archive in dpkg, and use APT solely for cached dependencies.
 dpkg --unpack "$1"
 export DEBIAN_FRONTEND=noninteractive
 exec apt-get --no-download --no-remove --fix-broken -y --no-install-recommends install
' _ "$deb"
[[ $(dpkg-query -W -f='${Status}' "$package:amd64") == 'install ok installed' ]]
[[ $(dpkg-query -W -f='${Version}' "$package:amd64") == "$version" ]]
[[ $(dpkg-query -W -f='${Architecture}' "$package:amd64") == amd64 ]]
audit=$(dpkg --audit)
[[ -z "$audit" ]] || { echo "Incomplete package transaction"; exit 1; }
echo "Exact verified Linux package installed offline"
mapfile -t candidates < <(dpkg-query -L "$package" | grep -E '^/usr/bin/[A-Za-z0-9._-]+$')
[[ ${#candidates[@]} -eq 1 && -x "${candidates[0]}" ]]
binary=${candidates[0]}
# Verify exact package runtime/resource closure from the matching source commit.
[[ "${GITHUB_SHA:-}" =~ ^[0-9a-f]{40}$ && "$GITHUB_SHA" == "${EXPECTED_SHA:-}" ]]
source_root=$(dirname "$(dirname "$script")")
[[ $(git -C "$source_root" rev-parse HEAD) == "$EXPECTED_SHA" ]]
mapfile -t runtime_pins < <(dpkg-query -L "$package" | grep -E '^/usr/lib/[^/]+/local-runtime/RUNTIME-SHA256SUMS$')
[[ ${#runtime_pins[@]} -eq 1 ]]
resource_root=$(dirname "$(dirname "${runtime_pins[0]}")")
python3 -B "$source_root/scripts/verify-bundled-resources.py" --platform linux --resource-root "$resource_root"

root=$(mktemp -d /tmp/pidailey-smoke.XXXXXXXX)
profile="$root/profile"
chmod 0711 "$root"
smoke_user="pidailey-smoke-$$"
created=0
clean_outer() {
  if [[ "$created" == 1 ]]; then
    sudo -n pkill -TERM -u "$smoke_user" || true
    sleep 1
    sudo -n pkill -KILL -u "$smoke_user" || true
    sudo -n userdel "$smoke_user" || true
  fi
  # Remove only the fresh, exact mktemp directory created above.
  if [[ "$root" == /tmp/pidailey-smoke.* && -d "$root" && ! -L "$root" ]]; then
    sudo -n rm -rf -- "$root"
  fi
}
trap clean_outer EXIT
! getent passwd "$smoke_user" >/dev/null || exit 1
sudo -n useradd --system --user-group --no-create-home --home-dir "$profile/home" --shell /usr/sbin/nologin "$smoke_user"
created=1
sudo -n install -d -m 700 -o "$smoke_user" -g "$smoke_user" "$profile"
sudo -n install -d -m 700 -o "$smoke_user" -g "$smoke_user" "$profile"/{home,config,cache,data,state,runtime}
sudo -n install -m 700 -o "$smoke_user" -g "$smoke_user" "$script" "$profile/smoke.sh"
timeout --kill-after=10s 240s sudo -n unshare --net -- bash -c '
 set -euo pipefail
 links=$(ip -o link show) || exit 1
 v4=$(ip -4 route show default) || exit 1
 v6=$(ip -6 route show default) || exit 1
 [[ $(printf "%s\n" "$links" | cut -d: -f2 | tr -d " ") == lo && -z "$v4" && -z "$v6" ]] || exit 1
 cd /tmp
 exec runuser -u "$1" -- env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin LANG=C.UTF-8 USER="$1" LOGNAME="$1" GITHUB_ACTIONS=true RUNNER_OS=Linux HOME="$2/home" XDG_CONFIG_HOME="$2/config" XDG_CACHE_HOME="$2/cache" XDG_DATA_HOME="$2/data" XDG_STATE_HOME="$2/state" XDG_RUNTIME_DIR="$2/runtime" GDK_BACKEND=x11 dbus-run-session -- xvfb-run -a -s "-screen 0 1600x1000x24 -nolisten tcp" bash "$2/smoke.sh" --inside "$2" "$3" "$4"
' _ "$smoke_user" "$profile" "$binary" "$mode"
