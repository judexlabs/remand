#!/usr/bin/env sh
set -eu

REPO="judexlabs/remand"
INSTALL_DIR="${REMAND_INSTALL_DIR:-${HOME}/.local/bin}"
BASE_URL="${REMAND_RELEASE_BASE_URL:-https://github.com/${REPO}/releases/download}"

err() {
  printf '%s\n' "remand install error: $*" >&2
  exit 1
}

need_cmd() {
  command -v "$1" >/dev/null 2>&1 || err "required command not found: $1"
}

fetch_to() {
  url="$1"
  dest="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$url" -o "$dest"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$dest" "$url"
  else
    err "either curl or wget is required"
  fi
}

fetch_stdout() {
  url="$1"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$url"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO- "$url"
  else
    err "either curl or wget is required"
  fi
}

compute_sha256() {
  file="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$file" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$file" | awk '{print $1}'
  else
    err "either sha256sum or shasum is required to verify checksums"
  fi
}

detect_target() {
  os_name="${REMAND_UNAME_S:-$(uname -s)}"
  arch_name="${REMAND_UNAME_M:-$(uname -m)}"

  case "${os_name}:${arch_name}" in
    Darwin:arm64 | Darwin:aarch64)
      printf '%s\n' "aarch64-apple-darwin"
      ;;
    Darwin:x86_64 | Darwin:amd64)
      printf '%s\n' "x86_64-apple-darwin"
      ;;
    Linux:x86_64 | Linux:amd64)
      printf '%s\n' "x86_64-unknown-linux-gnu"
      ;;
    Linux:aarch64 | Linux:arm64)
      printf '%s\n' "aarch64-unknown-linux-gnu"
      ;;
    *)
      err "unsupported platform ${os_name}/${arch_name}; install from crates.io with: cargo install remand-cli"
      ;;
  esac
}

resolve_version() {
  if [ -n "${REMAND_VERSION:-}" ]; then
    printf '%s\n' "${REMAND_VERSION#remand@}"
    return
  fi

  need_cmd sed
  api_url="https://api.github.com/repos/${REPO}/releases/latest"
  tag_name="$(fetch_stdout "$api_url" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
  [ -n "$tag_name" ] || err "failed to resolve latest release tag from ${api_url}"
  printf '%s\n' "${tag_name#remand@}"
}

main() {
  need_cmd tar
  need_cmd mktemp
  need_cmd awk

  target="$(detect_target)"
  version="$(resolve_version)"
  [ -n "$version" ] || err "resolved empty version"

  archive_dir="remand-${version}-${target}"
  archive_name="${archive_dir}.tar.gz"
  release_url="${BASE_URL%/}/remand@${version}"

  TMPDIR_WORK="$(mktemp -d)"
  trap 'rm -rf "$TMPDIR_WORK"' EXIT INT TERM

  archive_path="${TMPDIR_WORK}/${archive_name}"
  sums_path="${TMPDIR_WORK}/SHA256SUMS.txt"

  printf 'Downloading %s (%s)...\n' "$archive_name" "$version"
  fetch_to "${release_url}/${archive_name}" "$archive_path"
  fetch_to "${release_url}/SHA256SUMS.txt" "$sums_path"

  expected="$(awk -v name="$archive_name" '$2 == name || $2 == "*" name { print $1; exit }' "$sums_path")"
  [ -n "$expected" ] || err "checksum entry not found for ${archive_name} in SHA256SUMS.txt"

  actual="$(compute_sha256 "$archive_path")"
  [ "$actual" = "$expected" ] || err "SHA-256 mismatch for ${archive_name} (expected ${expected}, got ${actual})"

  tar -xzf "$archive_path" -C "$TMPDIR_WORK"
  extracted_bin="${TMPDIR_WORK}/${archive_dir}/remand"
  [ -f "$extracted_bin" ] || err "expected binary missing inside archive: ${archive_dir}/remand"

  mkdir -p "$INSTALL_DIR"
  chmod +x "$extracted_bin"
  mv "$extracted_bin" "${INSTALL_DIR}/remand"

  installed_ver="$("${INSTALL_DIR}/remand" --version)"
  printf 'Installed %s to %s/remand\n' "$installed_ver" "$INSTALL_DIR"

  case ":${PATH}:" in
    *":${INSTALL_DIR}:"*) ;;
    *)
      printf 'Add %s to your PATH:\n  export PATH="%s:$PATH"\n' "$INSTALL_DIR" "$INSTALL_DIR"
      ;;
  esac
}

main "$@"
