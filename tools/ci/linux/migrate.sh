#!/usr/bin/env bash
# `lepton migrate tauri --into` and the build of what it made, on Linux: two small Tauri
# projects, one with Vite and one whose page had no bundler. Nothing is opened.
#
#   tools/ci/linux/migrate.sh <lepton> <empty directory>
#
# @lepton-desk/api comes from this checkout: the CLI's own version may not be on npm yet.
set -euo pipefail
lepton=$(realpath "$1")
repo=$(cd "$(dirname "$0")/../../.." && pwd)
mkdir -p "$2"
cd "$2"
export NO_COLOR=1

backend() { # <project> <tauri.conf.json>
  mkdir -p "$1/src-tauri/src"
  printf '%s\n' "$2" > "$1/src-tauri/tauri.conf.json"
  printf '[package]\nname = "%s"\nversion = "0.3.0"\n\n[dependencies]\ntauri = "2"\n' "$1" \
    > "$1/src-tauri/Cargo.toml"
  # `test` is a word Zig keeps.
  printf '%s\n' '#[tauri::command]' 'fn greet(name: &str) -> String { name.into() }' \
    '#[tauri::command]' 'fn test() {}' > "$1/src-tauri/src/lib.rs"
}
page='<!doctype html><title>x</title><script type="module" src="./main.js"></script>'

backend bundled '{"productName":"Bundled App","version":"1.0.0","identifier":"com.example.bundled",
  "build":{"beforeDevCommand":"npm run web:dev","beforeBuildCommand":"npm run web:build","frontendDist":"../out"},
  "app":{"windows":[{"title":"Bundled","width":640,"height":480}]}}'
cat > bundled/package.json <<'JSON'
{ "name": "bundled", "private": true, "type": "module",
  "scripts": { "dev": "tauri dev", "build": "tauri build", "tauri": "tauri",
    "web:dev": "vite", "web:build": "vite build --outDir out" },
  "dependencies": { "@tauri-apps/api": "^2" },
  "devDependencies": { "@tauri-apps/cli": "^2", "vite": "^8.3.0" } }
JSON
echo "$page" > bundled/index.html
printf '%s\n' "import { invoke } from '@tauri-apps/api/core';" "invoke('greet');" > bundled/main.js
ln -s /etc/hostname bundled/link

backend plain '{"productName":"Plain","identifier":"com.example.plain","build":{"frontendDist":"../src"}}'
echo '{ "name": "plain", "private": true, "type": "module", "scripts": { "tauri": "tauri" } }' \
  > plain/package.json
mkdir plain/src
echo "$page" > plain/src/index.html
echo "console.log(1)" > plain/src/main.js

for name in bundled plain; do
  cp -a "$name" "$name-before"
  echo "::group::$name: migrate"
  "$lepton" migrate tauri "$name" --into "$name-new"
  diff -r --no-dereference "$name-before" "$name"
  cat "$name-new/MIGRATION.md"
  echo "::endgroup::"
  test ! -e "$name-new/link" # a link out of the project is not followed
  test ! -e "$name-new/src-tauri"

  echo "::group::$name: build"
  cd "$name-new"
  REPO=$repo node -e '
    const fs = require("fs");
    const pkg = JSON.parse(fs.readFileSync("package.json", "utf8"));
    pkg.dependencies["@lepton-desk/api"] = `file:${process.env.REPO}/packages/api`;
    delete pkg.devDependencies["@lepton-desk/cli"];
    fs.writeFileSync("package.json", JSON.stringify(pkg, null, 2));
  '
  npm install --ignore-scripts --no-audit --no-fund
  "$lepton" build --linux
  cd ..
  echo "::endgroup::"
  grep -q '"app.greet": true' "$name-new/src/lepton-commands.d.ts"
  grep -q '"app.test": true' "$name-new/src/lepton-commands.d.ts"
  find "$name-new/src-lepton/zig-out/bin" -type f -executable -print | grep .
  find "$name-new/src-lepton/zig-out/share" -path '*/dist/index.html' -print | grep .
done
echo "both were moved and built; the old projects are as they were"
