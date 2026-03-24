FROM rust:alpine3.23 AS builder
WORKDIR /usr/src/torialink-api
RUN apk add curl
COPY . .
RUN cargo build --release -p torialink-api

FROM alpine:3.23
COPY --from=builder /usr/src/torialink-api/target/release/torialink-api /usr/bin/torialink-api
EXPOSE 3000
CMD ["/usr/bin/torialink-api"]
