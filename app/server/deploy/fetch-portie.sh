#!/usr/bin/env bash
# Portie-online (RIVM): what a piece, a slice, a glass or a spoon of a food
# weighs in the Netherlands. Move weighs "2 eggs" by it instead of by a guess.
#
# usage: app/server/deploy/fetch-portie.sh [folder]     (default: ./food-tables)
#
# It saves the "Maten" list of every food group as the site's own "Download
# deze lijst" gives it, one CSV per group, and the version in
# portie-version.txt. Columns: Productnaam; NEVO-code; NEVO-naam; Maat;
# Hoeveelheid; Eenheid; Maat-Toelichting.
#
# RIVM's conditions: use the data unchanged and cite it, "Portie-online
# versie 2026/2.0, RIVM, Bilthoven" (Move shows that line on the food page).
#   https://www.rivm.nl/portiegrootte-voedingsmiddelen/copyright-en-disclaimer
# The files are yours under those conditions; they do not belong in git.
#
# The server reads the folder `food-tables/` beside Move's data, at start
# and every two minutes when a file has changed (app/server/README.md).
set -euo pipefail
folder="${1:-food-tables}"
mkdir -p "$folder"
cd "$folder"
site="https://portie-online.rivm.nl"
agent="Mozilla/5.0 (curl; personal food log)"
jar="$(mktemp)"
trap 'rm -f "$jar"' EXIT

# "De huidige versie is 2.0 (19-01-2026)." is cited as 2026/2.0.
version="$(curl -fsSL -m 60 -A "$agent" -c "$jar" "$site/" \
  | sed -n 's/.*huidige versie is \([0-9.]*[0-9]\) ([0-9]*-[0-9]*-\([0-9]\{4\}\)).*/\2\/\1/p' | head -1)"
if [ -n "$version" ]; then
  echo "$version" >portie-version.txt
  echo "Portie-online $version"
else
  echo "The version was not found on $site; the citation will name none." >&2
fi

# The site keeps the selection in a session: search a group, tick all of
# it ("Details"), then download. A pause between groups keeps it gentle.
for group in $(seq 1 27); do
  page="$(curl -fsSL -m 60 -A "$agent" -b "$jar" -c "$jar" \
    "$site/?zoekterm=&groepfilter=$group&btnSubmit=Zoek")"
  ids="$(grep -o 'name="productenList" value="[0-9]*"' <<<"$page" \
    | grep -o '[0-9]*' | sed 's/^/productenList=/' | paste -sd'&' || true)"
  if [ -z "$ids" ]; then
    echo "group $group: no foods" >&2
    continue
  fi
  # Ticking all of the group, as the page's own form does (a GET).
  curl -fsSL -m 60 -A "$agent" -b "$jar" -c "$jar" -G "$site/" \
    --data "zoekterm=&groepfilter=$group&VasthoudenSelectie=false&btnSubmit=Details&$ids" \
    -o /dev/null
  out="portie-maten-$(printf '%02d' "$group").csv"
  curl -fsSL -m 60 -A "$agent" -b "$jar" -c "$jar" "$site/Home/DownloadCSV" -o "$out.partial"
  mv "$out.partial" "$out"
  echo "group $group: $(($(wc -l <"$out") - 1)) measures -> $out"
  sleep 2
done
