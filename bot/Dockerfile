FROM rust:alpine3.23 AS builder
WORKDIR /usr/src/torialink
COPY . .
RUN cargo build --release -p torialink

FROM alpine:3.23
COPY --from=builder /usr/src/torialink/target/release/torialink /usr/bin/torialink
CMD ["/usr/bin/torialink"]
