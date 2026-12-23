# syntax=docker/dockerfile:1
#
# The collector as one static program in an empty container. Its trusted
# roots are built in.
FROM rust:1.99.1-alpine@sha256:44819b27be4c97b0e4d7203bd2e02c4820f97700211b6a37fb4c246a2de59383 AS build
RUN apk add --no-cache cmake make musl-dev
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src src
RUN cargo build --release --locked

FROM scratch
COPY --from=build /build/target/release/yori-usage /yori-usage
USER 65532:65532
ENTRYPOINT ["/yori-usage"]
