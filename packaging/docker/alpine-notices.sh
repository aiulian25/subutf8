#!/bin/sh
# Writes the notices for the Alpine Linux packages in the Docker image into OUTPUT_FOLDER:
# ALPINE-PACKAGES.txt gives the written offer of their sources, then each package with its
# version, its licence and the build script Alpine made it from, at the exact commit;
# alpine-licences/ holds the text of every licence they name.
# Usage: alpine-notices.sh PACKAGE_DATABASE OUTPUT_FOLDER
# Runs in the image build, on the image's Alpine release, with spdx-licenses-text installed.
set -eu -o pipefail

readonly database="$1"
readonly output="$2"
readonly licence_texts=/usr/share/spdx/text
readonly build_scripts=https://gitlab.alpinelinux.org/alpine/aports/-/blob
readonly source_archives=https://distfiles.alpinelinux.org/distfiles
readonly requests=https://github.com/aiulian25/subutf8/issues

release="v$(cut -d . -f 1,2 /etc/alpine-release)"
readonly release
repositories="$(mktemp)"
readonly repositories
mkdir -p "$output/alpine-licences"

# Which of Alpine's repositories each package comes from, such as main or community.
# shellcheck disable=SC2046 # one word per package name
apk policy --no-cache $(awk '/^P:/ { print substr($0, 3) }' "$database") | awk '
    /^[^ ]/ { name = $1 }
    /^ +https?:\/\// && !(name in found) {
        found[name] = 1
        count = split($1, part, "/")
        print name, part[count]
    }
' >"$repositories"

{
    cat <<EOF
Alpine Linux packages in the SubUTF8 Docker image

Besides SubUTF8 itself (see LICENSE and THIRD-PARTY-LICENSES.txt) and Tesseract's English and
Romanian models (see TESSERACT-MODELS.txt), this image holds MKVToolNix and Tesseract, which
read the subtitles inside videos, and the Alpine Linux $release system they run on: the
packages below, unchanged as Alpine built them. Each line gives a package's name, version and
licence, and the build script Alpine made it from, at the exact commit. A build script names
the package's source archives and holds Alpine's patches; Alpine keeps copies of the archives
at $source_archives/$release/. The licence texts are in alpine-licences/.

Written offer: for at least three years after this image is published, the SubUTF8
contributors will give anyone a complete, machine-readable copy of the corresponding source
code of these packages, for a charge no more than the cost of providing it. Ask at
$requests.

EOF
    awk -v build_scripts="$build_scripts" '
        function finish_package() {
            if (name == "") return
            if (commit == "" || !(name in repository)) {
                print "No build script is known for " name > "/dev/stderr"
                failed = 1
            }
            print name " " version " (" licence ") " build_scripts "/" commit "/" repository[name] "/" origin "/APKBUILD"
            name = ""
            commit = ""
        }
        FILENAME == ARGV[1] { repository[$1] = $2; next }
        /^P:/ { name = substr($0, 3) }
        /^V:/ { version = substr($0, 3) }
        /^L:/ { licence = substr($0, 3) }
        /^o:/ { origin = substr($0, 3) }
        /^c:/ { commit = substr($0, 3) }
        /^$/ { finish_package() }
        END { finish_package(); exit failed }
    ' "$repositories" "$database" | sort
} >"$output/ALPINE-PACKAGES.txt"

# Licence expressions also hold AND, OR and WITH, and names with no standard text, such as
# Public-Domain: there is no file for those.
awk '/^L:/ { print substr($0, 3) }' "$database" | tr ' ()' '\n\n\n' | sort -u |
    while read -r identifier; do
        if [ -f "$licence_texts/$identifier.txt" ]; then
            cp "$licence_texts/$identifier.txt" "$output/alpine-licences/"
        fi
    done
