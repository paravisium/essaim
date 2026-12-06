FROM rust:1.85-slim-bookworm AS builder
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release -p essaim

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates clamav clamav-freshclam i2pd \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -m -u 10001 -s /usr/sbin/nologin essaim \
    && mkdir -p /data /data/i2pd \
    && chown -R essaim:essaim /data

COPY --from=builder /src/target/release/essaim /usr/local/bin/essaim

USER essaim
ENV ESSAIM_HOME=/data
ENV ESSAIM_NO_BROWSER=1
ENV ESSAIM_I2P_PROXY=socks5h://127.0.0.1:4447
VOLUME ["/data"]
EXPOSE 4747

ENTRYPOINT ["/bin/sh", "-c", "i2pd --datadir=/data/i2pd --socksproxy.enabled=true --socksproxy.address=127.0.0.1 --socksproxy.port=4447 --daemon && sleep 2 && exec essaim serveur --adresse 0.0.0.0:4747 --i2p-proxy \"$ESSAIM_I2P_PROXY\""]
