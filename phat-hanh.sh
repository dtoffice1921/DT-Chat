#!/bin/bash
# Phát hành bản mới DT Chat lên GitHub Releases, để nút "Cập nhật" trong app tự tải về.
#
# Cách dùng (chạy trên Mac, trong thư mục dt-chat):
#   ./phat-hanh.sh 0.2.1 "Sửa thanh tab"
# Bản phát hành lên kho công khai github.com/dtoffice1921/DT-Chat (đổi bằng biến DTCHAT_REPO nếu cần).
#
# Cần có: Rust + Tauri CLI (như hướng dẫn), GitHub CLI `gh` đã đăng nhập (gh auth login),
# và khoá ký tạo một lần:  cargo tauri signer generate -w ~/.tauri/dtchat.key
# GIỮ KÍN tệp ~/.tauri/dtchat.key: ai có nó mới phát hành được bản cập nhật mà app chấp nhận.
set -euo pipefail

VERSION="${1:?Cách dùng: ./phat-hanh.sh 0.2.1 \"Ghi chú\"}"
NOTES="${2:-DT Chat $VERSION}"
REPO="${DTCHAT_REPO:-dtoffice1921/DT-Chat}"
KEY="${DTCHAT_KEY:-$HOME/.tauri/dtchat.key}"

cd "$(dirname "$0")/src-tauri"
[ -f "$KEY" ] || { echo "Chưa có khoá ký. Chạy: cargo tauri signer generate -w $KEY"; exit 1; }
[ -f "$KEY.pub" ] || { echo "Không thấy $KEY.pub"; exit 1; }
command -v gh >/dev/null || { echo "Chưa có GitHub CLI. Cài: brew install gh, rồi gh auth login"; exit 1; }
gh auth status >/dev/null 2>&1 || { echo "GitHub CLI chưa đăng nhập. Chạy: gh auth login"; exit 1; }

# Kho mới tạo còn trống thì GitHub không cho tạo bản phát hành: thêm một tệp README trước.
if ! gh api "repos/$REPO/commits?per_page=1" >/dev/null 2>&1; then
  echo "Kho $REPO còn trống, thêm README.md để tạo được bản phát hành…"
  README_B64="$(printf '# DT Chat\n\nNơi phát hành bản mới của DT Chat. App tự tải bản mới từ mục Releases.\n' | base64)"
  gh api -X PUT "repos/$REPO/contents/README.md" -f message="Tạo kho phát hành DT Chat" -f content="$README_B64" >/dev/null
fi

# Ghi số phiên bản vào tauri.conf.json và Cargo.toml (phải lớn hơn bản đang chạy).
python3 - "$VERSION" <<'PY'
import json, re, sys
v = sys.argv[1]
c = json.load(open("tauri.conf.json")); c["version"] = v
json.dump(c, open("tauri.conf.json", "w"), ensure_ascii=False, indent=2); open("tauri.conf.json", "a").write("\n")
t = open("Cargo.toml").read()
t = re.sub(r'(?m)^version = "[^"]*"', f'version = "{v}"', t, count=1)
open("Cargo.toml", "w").write(t)
PY

export DTCHAT_UPDATER_PUBKEY="$(cat "$KEY.pub")"
export DTCHAT_UPDATE_URL="https://github.com/$REPO/releases/latest/download/latest.json"
export TAURI_SIGNING_PRIVATE_KEY="$(cat "$KEY")"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}"

EXTRA_CONFIG="$(python3 -c 'import json,os; print(json.dumps({"bundle":{"createUpdaterArtifacts":True},"plugins":{"updater":{"pubkey":os.environ["DTCHAT_UPDATER_PUBKEY"].strip(),"endpoints":[os.environ["DTCHAT_UPDATE_URL"]]}}}))')"
cargo tauri build --bundles app --config "$EXTRA_CONFIG"

B="target/release/bundle/macos"
TGZ="$B/DT Chat.app.tar.gz"
[ -f "$TGZ" ] && [ -f "$TGZ.sig" ] || { echo "Không thấy $TGZ hoặc tệp chữ ký .sig"; exit 1; }
OUT="$(mktemp -d)"
ASSET="DT-Chat_${VERSION}_aarch64.app.tar.gz"
cp "$TGZ" "$OUT/$ASSET"

python3 - "$VERSION" "$NOTES" "$REPO" "$ASSET" "$TGZ.sig" "$OUT/latest.json" <<'PY'
import json, sys, datetime
v, notes, repo, asset, sig, out = sys.argv[1:]
data = {
    "version": v,
    "notes": notes,
    "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "platforms": {
        "darwin-aarch64": {
            "signature": open(sig).read().strip(),
            "url": f"https://github.com/{repo}/releases/download/v{v}/{asset}",
        }
    },
}
json.dump(data, open(out, "w"), ensure_ascii=False, indent=2)
PY

gh release create "v$VERSION" "$OUT/$ASSET" "$OUT/latest.json" --repo "$REPO" --title "DT Chat $VERSION" --notes "$NOTES"
echo
echo "Xong. Bản $VERSION đã lên https://github.com/$REPO/releases"
echo "App cũ (đã cài từ bản dựng bằng kịch bản này) sẽ thấy nút Cập nhật."
echo "Bản app mới ở: $(pwd)/$B/DT Chat.app"
