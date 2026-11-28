# The runner image of the Swift lane (ci/lanes/swift.sh): the apps' logic
# package (apple/HearthKit) compiled and tested on Linux against the
# core's Linux library, so most Swift changes need no Mac (plan 7.1).
# Swift 6.1 and Rust 1.100.0, pinned.
FROM swift:6.1.2-noble
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends curl ca-certificates build-essential rsync \
 && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain 1.100.0 \
 && chmod -R a+rwX /usr/local/rustup /usr/local/cargo
