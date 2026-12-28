#!/bin/bash
# Checks the ownership fix of entrypoint.sh: only the files of another owner are changed.
# Runs without root: a chown placed first in PATH records its arguments instead.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The function alone, without the rest of the entrypoint
eval "$(sed -n '/^fix_ownership() {/,/^}/p' "$here/entrypoint.sh")"
if ! declare -F fix_ownership > /dev/null; then
    echo "fix_ownership not found in entrypoint.sh" >&2
    exit 1
fi

changed="$work/changed"
mkdir "$work/bin"
cat > "$work/bin/chown" <<'FAKE'
#!/bin/bash
[ "$1" = -h ] && [ "$2" = rustatio:rustatio ] || { echo "unexpected chown $*" >&2; exit 1; }
shift 2
printf '%s\n' "$@" >> "$CHANGED"
FAKE
chmod +x "$work/bin/chown"
export PATH="$work/bin:$PATH" CHANGED="$changed"

data="$work/data"
mkdir -p "$data/sub"
touch "$data/mine" "$data/sub/mine"
ln -s /etc/hostname "$data/link"

# Everything belongs to the current user: nothing to change
PUID=$(id -u)
PGID=$(id -g)
: > "$changed"
fix_ownership "$data"
if [ -s "$changed" ]; then
    echo "FAIL: files of the right owner were changed:" >&2
    cat "$changed" >&2
    exit 1
fi

# Another owner expected: every entry is changed, the link itself (-h), not its target
PUID=$((PUID + 1))
: > "$changed"
fix_ownership "$data"
for entry in "$data" "$data/mine" "$data/sub" "$data/sub/mine" "$data/link"; do
    if ! grep -qxF "$entry" "$changed"; then
        echo "FAIL: $entry was not changed" >&2
        exit 1
    fi
done
if grep -qxF /etc/hostname "$changed"; then
    echo "FAIL: the target of a link was changed" >&2
    exit 1
fi

# Only the group differs
PUID=$(id -u)
PGID=$((PGID + 1))
: > "$changed"
fix_ownership "$data"
if [ "$(wc -l < "$changed")" -ne 5 ]; then
    echo "FAIL: a wrong group must be fixed too" >&2
    exit 1
fi

echo "entrypoint ownership: ok"
