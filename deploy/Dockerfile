# Waypoint server, by Cairn Foundry: the shared workspace over HTTP, the web front and MCP.
#
#   docker build -t waypoint-server -f deploy/Dockerfile .
#   docker run -d --name waypoint -p 127.0.0.1:8470:8470 -v waypoint-data:/data waypoint-server
#   (plain HTTP: publish on the loopback only and let a TLS proxy face the network, see deploy/README.md)
#   docker exec -it waypoint waypoint-server user add <handle> --name "<display name>" --admin
#
# The build context is the root of the repository; Dockerfile.dockerignore next to this file trims it.

# The web front, built once for every platform.
FROM --platform=$BUILDPLATFORM node:26-bookworm-slim AS front
WORKDIR /src/front
COPY front/package.json front/pnpm-workspace.yaml front/pnpm-lock.yaml ./
# Node 25 and later no longer ship corepack: install the pnpm that package.json pins.
RUN npm install --global --no-fund --no-audit "$(node -p "require('./package.json').packageManager")"
COPY front/client/package.json client/
RUN pnpm install --frozen-lockfile --filter @waypoint/desktop...
COPY front ./
RUN pnpm web:build

# The server binary.
FROM rust:1-bookworm AS server
WORKDIR /src/crates
COPY crates ./
RUN cargo build --release --locked -p waypoint-server

FROM debian:bookworm-slim
RUN useradd --system --uid 10001 --home-dir /data --shell /usr/sbin/nologin waypoint \
    && mkdir -p /data /srv/waypoint \
    && chown waypoint:waypoint /data
COPY --from=server /src/crates/target/release/waypoint-server /usr/local/bin/waypoint-server
COPY --from=front /src/front/dist /srv/waypoint/web
ENV WAYPOINT_BIND=0.0.0.0:8470 \
    WAYPOINT_DATA=/data \
    WAYPOINT_WEB=/srv/waypoint/web
VOLUME /data
EXPOSE 8470
USER waypoint
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s CMD ["waypoint-server", "health"]
ENTRYPOINT ["waypoint-server"]
CMD ["serve"]
