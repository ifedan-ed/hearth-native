# The runner image of the core and Android lanes (ci/lanes/core.sh,
# ci/lanes/android.sh), on the test machine (testrun native) and anywhere else
# with Docker. Everything pinned: a newer tool never fails a build that
# passed yesterday. Raised on purpose, in a commit of its own.
#
# - Rust 1.100.0 (core/rust-toolchain.toml) with the Android targets,
#   rustfmt and clippy; cargo-ndk to build the core for Android.
# - JDK 21, Gradle 8.14.3 (the apps' build runs `gradle`, no wrapper jar
#   in git), the Android SDK (platform 36, build-tools 36.0.0, NDK r28c),
#   the emulator and one system image (API 35, x86_64, Google APIs) for
#   the KVM emulator.
FROM rust:1.100.0-trixie
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      openjdk-21-jdk-headless unzip curl rsync procps file \
      libpulse0 libgl1 libnss3 libxcomposite1 libxcursor1 libxdamage1 libxi6 libxtst6 libasound2 \
      libxkbfile1 libdbus-1-3 libx11-xcb1 libxrandr2 libgbm1 libdrm2 libbsd0 \
 && rm -rf /var/lib/apt/lists/*
RUN rustup toolchain install 1.100.0 --profile minimal --component rustfmt,clippy \
      --target aarch64-linux-android,x86_64-linux-android \
 && cargo install cargo-ndk --version 3.5.4 --locked \
 && rm -rf /usr/local/cargo/registry
ENV GRADLE_VERSION=8.14.3
RUN curl -fsSL -o /tmp/gradle.zip https://services.gradle.org/distributions/gradle-${GRADLE_VERSION}-bin.zip \
 && unzip -q /tmp/gradle.zip -d /opt && ln -s /opt/gradle-${GRADLE_VERSION}/bin/gradle /usr/local/bin/gradle && rm /tmp/gradle.zip
ENV ANDROID_HOME=/opt/android-sdk ANDROID_SDK_ROOT=/opt/android-sdk
RUN mkdir -p $ANDROID_HOME/cmdline-tools \
 && curl -fsSL -o /tmp/tools.zip https://dl.google.com/android/repository/commandlinetools-linux-13114758_latest.zip \
 && unzip -q /tmp/tools.zip -d $ANDROID_HOME/cmdline-tools && mv $ANDROID_HOME/cmdline-tools/cmdline-tools $ANDROID_HOME/cmdline-tools/latest \
 && rm /tmp/tools.zip \
 && yes | $ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager --licenses >/dev/null \
 && $ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager --install \
      "platform-tools" "platforms;android-36" "build-tools;36.0.0" "ndk;28.2.13676358" \
      "emulator" "system-images;android-35;google_apis;x86_64" >/dev/null \
 && chmod -R a+rX $ANDROID_HOME
ENV ANDROID_NDK_HOME=/opt/android-sdk/ndk/28.2.13676358
ENV PATH=$PATH:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$ANDROID_HOME/build-tools/36.0.0
# The runner's user is not root (the test machine's job runs as its own user):
# rustup and cargo must be usable by anyone.
RUN chmod -R a+rwX /usr/local/rustup /usr/local/cargo
