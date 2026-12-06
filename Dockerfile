FROM rust:1.85-slim-bookworm AS builder
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release -p essaim

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates clamav clamav-freshclam \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -m -u 10001 -s /usr/sbin/nologin essaim \
    && mkdir -p /data \
    && chown essaim:essaim /data

COPY --from=builder /src/target/release/essaim /usr/local/bin/essaim

USER essaim
ENV ESSAIM_HOME=/data
ENV ESSAIM_NO_BROWSER=1
VOLUME ["/data"]
EXPOSE 4747

ENTRYPOINT ["essaim"]
CMD ["serveur", "--adresse", "0.0.0.0:4747"]
