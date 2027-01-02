root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
version=$(sed -n 's/^pub const CURRENT_VERSION: str = "\(.*\)"$/\1/p' packages/core/release_check.blood)
[ -n "$version" ] || { echo "no CURRENT_VERSION in packages/core/release_check.blood" >&2; exit 1; }
build_dir=${BUILD_DIR:-$root/target/release-blood}
dist=${DIST:-$root/dist}
mkdir -p "$build_dir" "$dist"
# A release must start on each processor of its kind, not only on ones as new as that of the build machine.
export BLOOD_CPU=${BLOOD_CPU:-generic}

# release_build ENTRY OUT [TARGET]
release_build() { blood build "$1" --release -o "$2" ${3:+--target "$3"}; }
