# The island's backend in a container.
#
#   docker build -f deploy/Dockerfile -t island .
#   docker run --rm --stop-timeout 300 -p 127.0.0.1:8080:8080 \
#     -e ISLAND_CONTROL_TOKEN=... -e ISLAND_READ_TOKEN=... \
#     -e ISLAND_BEHIND_TLS_PROXY=1 \
#     -v island-data:/var/lib/island island
#
# The backend only. `island-ui` draws a window and does not belong in a
# container; the web dashboard is served by this same binary with
# --frontend-only, or exported to files with `island export`.

FROM rust:1.97.0-bookworm AS build
WORKDIR /src

# The manifests first, so a change to the source does not re-fetch the
# whole dependency tree.
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates crates
COPY apps apps
# The founders' fixtures are compiled into the binary (`include_str!`).
COPY fixtures fixtures
# `-p island` and not the workspace: `island_ui` is in the workspace, pulls
# in Bevy, and takes nine minutes to build for a window this image will
# never open. Naming the package builds only what the backend needs, and
# leaves the source tree the one the tests run against.
# Optional BuildKit trust bundle for networks with a private CA.
RUN --mount=type=secret,id=ca,target=/etc/ssl/certs/ca-certificates.crt cargo build --release -p island --locked

FROM debian:bookworm-20261005-slim
# curl is for the healthcheck below and nothing else. A healthcheck that
# only proved the binary exists would pass on a backend that had stopped
# answering, which is the one thing it is for.
RUN apt-get update \
 && apt-get install -y --no-install-recommends curl ca-certificates \
 && rm -rf /var/lib/apt/lists/*
RUN useradd --system --home /var/lib/island --create-home island
COPY --from=build /src/target/release/island /usr/local/bin/island
# The scenario and its canon, and the reference packs the founders' labour
# is costed from: the island cannot bootstrap without them. The binary
# looks for the packs where it was built unless told otherwise, and that
# path is in the build stage, not here.
COPY fixtures/island /usr/local/share/island/fixtures/island
COPY fixtures/reference /usr/local/share/island/fixtures/reference
ENV ISLAND_REFERENCE_DIR=/usr/local/share/island/fixtures/reference
COPY docs/island/DEPLOYMENT.md /usr/share/doc/island/DEPLOYMENT.md
# Source checkouts can have owner-only permissions. Keep inputs root-owned.
RUN chmod -R a+rX /usr/local/share/island /usr/share/doc/island

USER island
WORKDIR /var/lib/island
VOLUME /var/lib/island
EXPOSE 8080

# No token is baked in. Non-loopback binds fail closed unless
# ISLAND_CONTROL_TOKEN, ISLAND_READ_TOKEN, and ISLAND_BEHIND_TLS_PROXY=1
# are all configured.
ENV ISLAND_BIND=0.0.0.0:8080

# A container that cannot answer is a container that should be replaced.
# `/api/health` needs no token, which is exactly why it exists -- a
# healthcheck that had to carry one would mean putting a secret in this
# file. The start period is generous because the full island takes a
# moment to bootstrap before it serves anything.
HEALTHCHECK --interval=30s --timeout=5s --start-period=180s --retries=3 \
  CMD curl -fsS "http://127.0.0.1:${ISLAND_BIND##*:}/api/health" || exit 1

ENTRYPOINT ["/bin/sh", "-c", "exec island serve \
  --scenario /usr/local/share/island/fixtures/island/default_scenario.json \
  --bind \"$ISLAND_BIND\" \
  --data-dir /var/lib/island/people \
  --snapshot-dir /var/lib/island/snapshots \
  --autosave 30 --resume \
  --log /var/lib/island/commands.jsonl"]
