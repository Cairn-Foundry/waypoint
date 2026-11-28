# Waypoint server, by Cairn Foundry: the shared workspace over HTTP, the web front and MCP.
#
#   docker build -t waypoint-server .
#   docker run -d --name waypoint -p 127.0.0.1:8470:8470 -v waypoint-data:/data waypoint-server
#   (plain HTTP: publish on the loopback only and let a TLS proxy face the network, see docs/server.md)
#   docker exec -it waypoint waypoint-server user add <handle> --name "<display name>" --admin

# The web front, built once for every platform.
FROM --platform=$BUILDPLATFORM node:22-bookworm-slim AS front
WORKDIR /src
RUN corepack enable
COPY package.json pnpm-workspace.yaml pnpm-lock.yaml ./
COPY packages/client/package.json packages/client/
COPY apps/desktop/package.json apps/desktop/
RUN pnpm install --frozen-lockfile --filter @waypoint/desktop...
COPY packages packages
COPY apps/desktop apps/desktop
RUN pnpm --filter @waypoint/desktop web:build

# The server binary.
FROM rust:1-bookworm AS server
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p waypoint-server

FROM debian:bookworm-slim
RUN useradd --system --uid 10001 --home-dir /data --shell /usr/sbin/nologin waypoint \
    && mkdir -p /data /srv/waypoint \
    && chown waypoint:waypoint /data
COPY --from=server /src/target/release/waypoint-server /usr/local/bin/waypoint-server
COPY --from=front /src/apps/desktop/dist /srv/waypoint/web
ENV WAYPOINT_BIND=0.0.0.0:8470 \
    WAYPOINT_DATA=/data \
    WAYPOINT_WEB=/srv/waypoint/web
VOLUME /data
EXPOSE 8470
USER waypoint
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s CMD ["waypoint-server", "health"]
ENTRYPOINT ["waypoint-server"]
CMD ["serve"]
