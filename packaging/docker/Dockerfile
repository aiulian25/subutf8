# The SubUTF8 container: the static program, built here from source, MKVToolNix, which reads
# the subtitles inside videos, and Tesseract with its fast English and Romanian models, which
# reads those made of pictures, on the Alpine Linux system they need.
# The desktop packages are made from this same program, so every build converts identically.
ARG RUST_VERSION=1.98.1
ARG ALPINE_VERSION=3.24

FROM rust:${RUST_VERSION}-alpine${ALPINE_VERSION} AS build
WORKDIR /workspace
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    cargo build --release --locked -p subutf8-app \
    && packaging/collect-licenses.sh subutf8-app:x86_64-unknown-linux-musl >THIRD-PARTY-LICENSES.txt
# /data holds the settings and the history. Any PUID must be able to write to a new named
# volume there, which starts as a copy of this folder, so it is writable by all, like /tmp.
RUN install -d -m 1777 /rootfs/data

# Alpine with every security fix released so far: scripts/build-release.sh never takes this
# stage from the build cache. The image copies it whole, so no layer keeps older files, and
# trivy still reads its package list. Alpine's empty mount points are removed: the app would
# take /mnt and /media for mounted folders (TARGET-02), and Browse would list cdrom, floppy
# and usb.
FROM alpine:${ALPINE_VERSION} AS runtime-root
# hadolint ignore=DL3018
RUN apk upgrade --no-cache \
    && apk add --no-cache mkvtoolnix tesseract-ocr \
    && rmdir /media/cdrom /media/floppy /media/usb /media /mnt

# Tesseract's fast English and Romanian models, the files Debian, Ubuntu and Fedora install:
# Alpine packages the older standard ones, which misread more subtitles (VIDEO-08). Each file is
# checked against its SHA-256, and their licence goes to /licenses, saying where they come from.
FROM alpine:${ALPINE_VERSION} AS tesseract-models
ARG TESSDATA_FAST_FILES=https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast
ARG TESSDATA_FAST_VERSION=4.1.0
ARG TESSDATA_FAST_ENGLISH_SHA256=7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2
ARG TESSDATA_FAST_ROMANIAN_SHA256=9adfde6b51ba4b97efd10ea37c3070fd3fc2bad7815e81f5c3c198cd96216cc9
ARG TESSDATA_FAST_LICENSE_SHA256=cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30
RUN release="$TESSDATA_FAST_FILES/$TESSDATA_FAST_VERSION" \
    && mkdir /tessdata /notices \
    && wget -q -O /tessdata/eng.traineddata "$release/eng.traineddata" \
    && wget -q -O /tessdata/ron.traineddata "$release/ron.traineddata" \
    && wget -q -O /tmp/LICENSE "$release/LICENSE" \
    && printf '%s  %s\n' \
        "$TESSDATA_FAST_ENGLISH_SHA256" /tessdata/eng.traineddata \
        "$TESSDATA_FAST_ROMANIAN_SHA256" /tessdata/ron.traineddata \
        "$TESSDATA_FAST_LICENSE_SHA256" /tmp/LICENSE >/tmp/models.sha256 \
    && sha256sum -c /tmp/models.sha256 \
    && printf '%s\n' \
        "eng.traineddata and ron.traineddata in /usr/share/tessdata, Tesseract's fast English and" \
        "Romanian models, come unchanged from release $TESSDATA_FAST_VERSION of" \
        "https://github.com/tesseract-ocr/tessdata_fast, under this licence:" \
        >/notices/TESSERACT-MODELS.txt \
    && cat /tmp/LICENSE >>/notices/TESSERACT-MODELS.txt

FROM alpine:${ALPINE_VERSION} AS alpine-notices
# hadolint ignore=DL3018
RUN apk add --no-cache spdx-licenses-text
COPY --from=runtime-root /lib/apk/db/installed /runtime/installed
COPY packaging/docker/alpine-notices.sh /usr/local/bin/
RUN alpine-notices.sh /runtime/installed /notices

FROM scratch
ARG VERSION=dev
LABEL org.opencontainers.image.title="SubUTF8" \
      org.opencontainers.image.description="Convert subtitles to UTF-8 and extract them from videos" \
      org.opencontainers.image.source="https://github.com/aiulian25/subutf8" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.version="$VERSION"
# hadolint ignore=DL3067
COPY --from=runtime-root / /
COPY --from=build /workspace/target/release/subutf8 /subutf8
COPY --from=build /workspace/LICENSE /workspace/THIRD-PARTY-LICENSES.txt /licenses/
COPY --from=alpine-notices /notices/ /licenses/
COPY --from=tesseract-models /notices/ /licenses/
COPY --from=tesseract-models /tessdata/ /usr/share/tessdata/
COPY --from=build /rootfs/ /
# Alpine's usual PATH, which scratch does not set; the app finds MKVToolNix and Tesseract on it.
ENV PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
    SUBUTF8_MODE=container \
    SUBUTF8_DATA_DIR=/data
USER 65532:65532
EXPOSE 61880
ENTRYPOINT ["/subutf8"]
