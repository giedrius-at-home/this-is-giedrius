#!/usr/bin/env bash
# NEVO-online (RIVM), the Dutch food composition table: what 100 g of a
# food holds. Move takes a food's energy, protein, carbohydrate, fat and
# fibre from it when the food names no pack.
#
# usage: app/server/deploy/fetch-nevo.sh --i-agree [folder]   (default: ./food-tables)
#
# RIVM gives the download only to who agrees with its conditions of use;
# sending this form is you agreeing, so read them first:
#   https://www.rivm.nl/documenten/condition-of-use-nevo-online-2025
# In short: use the data unchanged, cite "NEVO online, version 2025/9.0.
# RIVM, Bilthoven" (Move shows the line they ask for on the food page), and
# do not charge anyone for it. The files are yours under those conditions;
# they do not belong in git.
#
# It sends RIVM's own form (the "I agree" box ticked), follows the answer
# to the dataset's page, downloads the archive and puts the table (one
# NEVO*.csv) in the folder. If RIVM has changed the form, do the same three
# clicks in a browser and put the CSV from the archive in the folder:
#   https://www.rivm.nl/en/dutch-food-composition-database/nevo-online-request-dataset
#
# A third argument is the answer page of an earlier run, to download again
# without sending the form again.
set -euo pipefail
if [ "${1:-}" != "--i-agree" ]; then
  sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'
  exit 1
fi
folder="${2:-food-tables}"
saved="${3:-}"
mkdir -p "$folder"
folder="$(cd "$folder" && pwd)"
form="https://www.rivm.nl/en/dutch-food-composition-database/nevo-online-request-dataset"
agent="Mozilla/5.0 (curl; personal food log)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
jar="$work/cookies"

if [ -n "$saved" ]; then
  cp "$saved" "$work/answer.html"
else
  page="$(curl -fsSL -m 60 -A "$agent" -c "$jar" "$form")"
  value() { grep -o "name=\"$1\" value=\"$2\"" <<<"$page" | head -1 | sed 's/.*value="\([^"]*\)"/\1/'; }
  build="$(value form_build_id '[^"]*')"
  id="$(value form_id 'webform_submission_nevo[^"]*')"
  if [ -z "$build" ] || [ -z "$id" ]; then
    echo "The form has changed; use a browser: $form" >&2
    exit 1
  fi
  curl -fsSL -m 60 -A "$agent" -b "$jar" -c "$jar" "$form" \
    --data-urlencode "i_agree[Conditions of use]=Conditions of use" \
    --data-urlencode "form_build_id=$build" \
    --data-urlencode "form_id=$id" \
    --data-urlencode "hurl=" \
    --data-urlencode "op=Submit" \
    -o "$work/answer.html"
fi

# The answer page links to a document page, and that one to the archive.
hrefs() { grep -o 'href="[^"]*"' | sed 's/^href="//; s/"$//; s/&amp;/\&/g'; }
absolute() { case "$1" in http*) echo "$1" ;; *) echo "https://www.rivm.nl$1" ;; esac; }
archives() { hrefs | grep -iE '/NEVO[^/]*\.zip(\?|$)' || true; }
main="$(sed -n '/<main/,/<\/main>/p' "$work/answer.html")"
links="$(archives <<<"$main")"
for page in $(hrefs <<<"$main" | grep -E '/documenten/' | sort -u); do
  links="$links
$(curl -fsSL -m 60 -A "$agent" "$(absolute "$page")" | sed -n '/<main/,/<\/main>/p' | archives)"
done
link="$(grep -v '^$' <<<"$links" | sort -u | tail -1 || true)"
if [ -z "$link" ]; then
  cp "$work/answer.html" "$folder/nevo-answer.html"
  echo "No archive linked on the answer page; look at $folder/nevo-answer.html" >&2
  exit 1
fi
echo "downloading $(absolute "$link")"
curl -fSL -m 600 -A "$agent" -o "$work/nevo.zip" "$(absolute "$link")"
mkdir "$work/unpacked"
python3 -I -m zipfile -e "$work/nevo.zip" "$work/unpacked"
# The table itself is "NEVO2025_v9.0.csv"; the archive's other files (the
# sources per figure, the spreadsheet, the manuals) are not needed.
table="$(find "$work/unpacked" -name 'NEVO*.csv' ! -name 'NEVO*_*_*' | sort | tail -1)"
if [ -z "$table" ]; then
  echo "No NEVO*.csv in the archive:" >&2
  find "$work/unpacked" -type f >&2
  exit 1
fi
cp "$table" "$folder/"
echo "$(($(wc -l <"$table") - 1)) foods -> $folder/$(basename "$table")"
