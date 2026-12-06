#!/usr/bin/env bash
# Builds the Vanta client mod against the Minecraft 26.3 client jar.
set -euo pipefail

root="$(cd "$(dirname "$0")" && pwd)"
jdk="${JAVA_HOME:-$HOME/.local/share/vanta/runtimes/java-runtime-epsilon}"
data="${VANTA_DATA:-$HOME/.local/share/vanta}"
mc_jar="${MC_JAR:-$data/versions/26.3/26.3.jar}"
lib="$data/libraries"
cp="$mc_jar"
cp+=":$lib/net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar"
cp+=":$lib/net/fabricmc/sponge-mixin/0.17.5+mixin.0.8.7/sponge-mixin-0.17.5+mixin.0.8.7.jar"
cp+=":$lib/com/google/code/gson/gson/2.14.0/gson-2.14.0.jar"
cp+=":$lib/com/mojang/authlib/10.0.77/authlib-10.0.77.jar"
cp+=":$lib/com/mojang/brigadier/1.3.11/brigadier-1.3.11.jar"
cp+=":$lib/org/slf4j/slf4j-api/2.0.17/slf4j-api-2.0.17.jar"
cp+=":$lib/com/mojang/datafixerupper/10.0.21/datafixerupper-10.0.21.jar"
cp+=":$lib/org/jspecify/jspecify/1.0.0/jspecify-1.0.0.jar"
cp+=":$lib/it/unimi/dsi/fastutil/8.5.18/fastutil-8.5.18.jar"

for file in "$jdk/bin/javac" "$mc_jar"; do
    if [ ! -e "$file" ]; then
        echo "missing $file" >&2
        exit 1
    fi
done

rm -rf "$root/build"
mkdir -p "$root/build/classes" "$root/dist"

find "$root/src/main/java" -name '*.java' -print0 \
    | xargs -0 "$jdk/bin/javac" -encoding UTF-8 --release 25 -cp "$cp" -d "$root/build/classes"

cp -R "$root/src/main/resources/." "$root/build/classes/"

"$jdk/bin/jar" --create --file "$root/dist/vanta-client-0.2.0+26.3.jar" -C "$root/build/classes" .

sha256sum "$root/dist/vanta-client-0.2.0+26.3.jar"
