#!/usr/bin/env bash
# `lepton migrate --into` and the build of what it made, on Linux: small Tauri and Wails
# projects, with Vite and with a page that had no bundler. Nothing is opened.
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

wails() { # <project> <major> <what Go embeds>
  mkdir -p "$1/frontend"
  printf 'module x\n\nrequire github.com/wailsapp/wails/v%s v%s.2.0\n' "$2" "$2" > "$1/go.mod"
  printf 'package main\n\n//go:embed all:%s\nvar assets embed.FS\n\n' "$3" > "$1/main.go"
  printf '%s\n' 'type App struct{}' '' 'func (a *App) Greet(name string) string { return name }' \
    '' 'func (a *App) Test() {}' > "$1/app.go"
}
# Wails 2: `wailsjs`, written by Wails, calls Go through `window.go`.
wailsjs() { # <project>
  mkdir -p "$1/frontend/wailsjs/go/main" "$1/frontend/src"
  printf '%s\n' "export function Greet(a) { return window['go']['main']['App']['Greet'](a); }" \
    "export function Test() { return window['go']['main']['App']['Test'](); }" \
    > "$1/frontend/wailsjs/go/main/App.js"
  printf '%s\n' "import { Greet, Test } from '../wailsjs/go/main/App.js';" "Greet('x'); Test();" \
    > "$1/frontend/src/main.js"
}

wails two 2 frontend/out
wailsjs two
echo '{ "name": "two", "frontend:build": "npm run build", "frontend:dev:watcher": "npm run dev" }' \
  > two/wails.json
cat >> two/main.go <<'GO'
func main() {
	wails.Run(&options.App{
		Title:  "Two",
		Width:  640,
		Height: 480,
		Bind: []interface{}{
			&App{},
		},
	})
}
GO
echo '{ "name": "two", "private": true, "type": "module", "scripts": { "dev": "vite",
  "build": "vite build --outDir out" }, "devDependencies": { "vite": "^8.3.0" } }' \
  > two/frontend/package.json
echo "${page/.\/main/.\/src\/main}" > two/frontend/index.html

wails two-plain 2 frontend/src
wailsjs two-plain
cp two/main.go two-plain/main.go
sed -i 's|frontend/out|frontend/src|' two-plain/main.go
echo '{ "name": "two-plain" }' > two-plain/wails.json
echo "$page" > two-plain/frontend/src/index.html

wails three 3 frontend/dist
cat >> three/main.go <<'GO'
func main() {
	app := application.New(application.Options{
		Services: []application.Service{application.NewService(&App{})},
	})
	app.Window.New()
}
GO
echo '{ "name": "three", "private": true, "type": "module", "scripts": { "dev": "vite",
  "build": "vite build" }, "dependencies": { "@wailsio/runtime": "^3.2.0" },
  "devDependencies": { "vite": "^8.3.0" } }' > three/frontend/package.json
echo "$page" > three/frontend/index.html
mkdir -p three/frontend/bindings/x
printf '%s\n' 'import { Call } from "@wailsio/runtime";' \
  'export function Greet(a) { return Call.ByID(1, a); }' \
  'export function Test() { return Call.ByID(2); }' > three/frontend/bindings/x/app.js
printf '%s\n' 'import { Window } from "@wailsio/runtime";' \
  'import * as App from "./bindings/x/app.js";' 'App.Greet("x"); App.Test(); Window.Minimise();' \
  > three/frontend/main.js

for project in tauri:bundled tauri:plain wails:two wails:two-plain wails:three; do
  framework=${project%%:*}
  name=${project#*:}
  cp -a "$name" "$name-before"
  echo "::group::$name: migrate"
  "$lepton" migrate "$framework" "$name" --into "$name-new"
  diff -r --no-dereference "$name-before" "$name"
  cat "$name-new/MIGRATION.md"
  echo "::endgroup::"
  test ! -e "$name-new/link" # a link out of the project is not followed
  test ! -e "$name-new/src-tauri"
  test ! -e "$name-new/go.mod"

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
echo "all were moved and built; the old projects are as they were"
