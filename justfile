set shell := ["bash", "-euo", "pipefail", "-c"]

version := `sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1`

# List recipes
default:
    @just --list

# Build the app (release)
build:
    cargo build --release

# Run the app from this checkout (release)
run: build
    ./target/release/michi-editor

# Run the app (debug build)
dev:
    cargo run

# Run every test
test:
    cargo test

# Install for the current user under ~/.local
install: build
    dist/stage.sh target/release/michi-editor "" "$HOME/.local"

# Build the tarball, deb and rpm into target/packages (the AppImage needs appimagetool; CI builds it)
package: build
    dist/package/tarball.sh target/release/michi-editor target/packages
    dist/package/deb.sh target/release/michi-editor target/packages
    dist/package/rpm.sh target/release/michi-editor target/packages

# Format the code
fmt:
    cargo fmt

# Check formatting and run clippy with warnings as errors
lint:
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo clippy --all-targets --release -- -D warnings

# Everything that must pass before a commit
check: lint test

# The whole release, e.g. `just release 0.2.0`: checks, version bump and tag; GitHub then builds and publishes it
release ver:
    #!/usr/bin/env bash
    set -euo pipefail
    v={{ ver }} tag=v{{ ver }} current={{ version }}
    fail() { echo "release: $*" >&2; exit 1; }
    last=$(git describe --tags --abbrev=0 --match 'v*' --exclude 'v*-*' 2>/dev/null || true)
    last=${last#v}
    last=${last:-0.0.0}

    [[ $v =~ ^[0-9]+\.[0-9]+\.[0-9]+(-rc[0-9]+)?$ ]] || fail "give the version as x.y.z or x.y.z-rcN, e.g. just release 0.2.0"
    [[ ${v%%-*} != "$last" && $(printf '%s\n%s\n' "$last" "${v%%-*}" | sort -V | tail -1) == "${v%%-*}" ]] || fail "$v is not newer than the last release ($last)"
    [[ -n $(dist/release-notes.sh Unreleased) ]] || fail "CHANGELOG.md has nothing under ## Unreleased"
    [[ $(git branch --show-current) == main ]] || fail "switch to main first"
    [[ -z $(git status --porcelain) ]] || fail "commit or stash your changes first"
    git fetch -q origin
    [[ $(git rev-list --count HEAD..origin/main) == 0 ]] || fail "main is behind origin/main; pull first"
    ! git rev-parse -q --verify "refs/tags/$tag" >/dev/null || fail "tag $tag already exists"
    ! git ls-remote --exit-code --tags origin "$tag" >/dev/null || fail "tag $tag already exists on origin"
    gh auth status >/dev/null 2>&1 || fail "gh is not logged in; run gh auth login"

    echo "==> lint and tests"
    just check

    echo "==> version $v (last release: $last)"
    if [[ $v != "$current" ]]; then
        sed -i "0,/^version = \".*\"/s//version = \"$v\"/" Cargo.toml
        cargo update -w --offline -q
    fi
    # the release entry AppStream shows, unless the metainfo already has it
    meta=dist/com.michilinux.MichiEditor.metainfo.xml
    # a stable release drops the rc entries: AppStream wants the versions in order, and 0.1.0-rc1 sorts after 0.1.0
    [[ $v == *-rc* ]] || sed -i '/<release version="[^"]*-rc[0-9]*"/d' "$meta"
    grep -q "version=\"$v\"" "$meta" || sed -i "s|<releases>|<releases>\n    <release version=\"$v\" date=\"$(date +%F)\"/>|" "$meta"
    sed -i "s/^## Unreleased$/## Unreleased\n\n## $v - $(date +%F)/" CHANGELOG.md
    git commit -qam "michi-editor $v"

    # Everything after this is public and can't be taken back.
    read -rp "Push $tag and let GitHub build and publish the release? [y/N] " answer
    if [[ $answer != [yY] ]]; then
        echo "Stopped before pushing. To undo the version commit: git reset --hard HEAD~1"
        exit 1
    fi

    echo "==> tag and push"
    git tag -s "$tag" -m "michi-editor $v"
    git push -q origin main "$tag"
    echo "Pushed $tag. GitHub is building the release: gh run list --workflow release.yml"

# Remove build output
clean:
    cargo clean
