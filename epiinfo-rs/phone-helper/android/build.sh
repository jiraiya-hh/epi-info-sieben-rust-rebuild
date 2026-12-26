#!/bin/sh
# Builds out/sieben-link.apk without Android Studio: the NDK's linker, and
# aapt2, ecj, d8 and apksig from the folder ANDROID_OPEN_TOOLS.
# `build.sh virtual` makes out/virtual.apk for a virtual phone on this computer.
set -eu
cd "$(dirname "$0")/.."
T=${ANDROID_OPEN_TOOLS:-$HOME/.local/share/android-open-tools}
KEY=${SIEBEN_LINK_KEY:-$HOME/.local/share/sieben-link-key/release.keystore}
export RUSTUP_HOME="$T/rustup" CARGO_HOME="$T/cargo" PATH="$T/cargo/bin:$PATH"
ROOT=$(ls -d "$T"/dl/android-all-*.jar)
BIN=$(ls -d "$T"/ndk/*/toolchains/llvm/prebuilt/linux-x86_64/bin)
APK=sieben-link; [ "${1:-}" != virtual ] || APK=virtual
rm -rf out; mkdir -p out/classes out/dex out/apk/lib/arm64-v8a out/apk/lib/armeabi-v7a out/apk/lib/x86_64

export CC_aarch64_linux_android="$BIN/aarch64-linux-android26-clang" AR_aarch64_linux_android="$BIN/llvm-ar"
export CC_armv7_linux_androideabi="$BIN/armv7a-linux-androideabi26-clang" AR_armv7_linux_androideabi="$BIN/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$CC_armv7_linux_androideabi"
export CC_x86_64_linux_android="$BIN/x86_64-linux-android26-clang" AR_x86_64_linux_android="$BIN/llvm-ar"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$CC_x86_64_linux_android"
# 16 KB pages: newer Android devices refuse smaller ones. The name of the home folder stays out.
export RUSTFLAGS="-Clink-arg=-Wl,-zmax-page-size=16384 --remap-path-prefix=$HOME=home"
if [ $APK = virtual ]; then
	cargo build --release --lib -j6 --target x86_64-linux-android
	cp target/x86_64-linux-android/release/libsieben_link.so out/apk/lib/x86_64/
else
	rmdir out/apk/lib/x86_64
	cargo build --release --lib -j6 --target aarch64-linux-android --target armv7-linux-androideabi
	cp target/aarch64-linux-android/release/libsieben_link.so out/apk/lib/arm64-v8a/
	cp target/armv7-linux-androideabi/release/libsieben_link.so out/apk/lib/armeabi-v7a/
fi
if grep -aqr "$HOME" out/apk/lib; then echo "The program names the home folder."; exit 1; fi

java android/JavaBase.java out/java-base.jar
"$T/aapt2/aapt2" compile --dir android/res -o out/res.zip
"$T/aapt2/aapt2" link -I "$ROOT" --manifest android/AndroidManifest.xml --java out/gen -o out/base.apk out/res.zip
java -jar "$T"/dl/ecj-*.jar -8 -proc:none -bootclasspath "out/java-base.jar:$ROOT" -d out/classes android/java out/gen
java -cp "$T"/dl/r8-*.jar com.android.tools.r8.D8 --release --min-api 26 --lib out/java-base.jar --lib "$ROOT" --output out/dex $(find out/classes -name '*.class')
python3 android/pack.py out/base.apk out/dex/classes.dex out/apk out/unsigned.apk

# The key says that an update comes from the same maker. Made once; its password is a file beside it.
if [ ! -f "$KEY" ]; then
	(umask 077; mkdir -p "$(dirname "$KEY")"; head -c 24 /dev/urandom | base64 > "$KEY.password"
	keytool -genkeypair -keystore "$KEY" -storetype PKCS12 -storepass:file "$KEY.password" -alias link \
		-keyalg RSA -keysize 3072 -validity 10950 -dname "CN=Sieben Link")
fi
java -cp "$T"/dl/apksig-*.jar android/Sign.java "$KEY" out/unsigned.apk out/$APK.apk
ls -l out/$APK.apk
