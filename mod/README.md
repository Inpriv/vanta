# Vanta client mod

Fabric client mod that renders Vanta cosmetics on Minecraft 26.3.

## Build

The build uses the locally installed game jar and libraries through `javac`;
there is no Gradle/Loom project because 26.3 ships named classes.

```sh
./build.sh
```

Overrides:

| Variable | Default |
| --- | --- |
| `JAVA_HOME` | `~/.local/share/vanta/runtimes/java-runtime-epsilon` |
| `VANTA_DATA` | `~/.local/share/vanta` |
| `MC_JAR` | `$VANTA_DATA/versions/26.3/26.3.jar` |

Output: `dist/vanta-client-<version>+26.3.jar`.

## Install

Copy the jar into an instance's `mods/` folder. The launcher does this
automatically when the Cosmetics setting is enabled and the API has a build for
the instance's game version. Fabric API is required for the mod's bundled font
and textures; the launcher installs it when the instance does not have it.

Runtime configuration lives in `config/vanta/config.json`; see
[`docs/COSMETICS.md`](../docs/COSMETICS.md).

## Scope

- Tab header branding, badge and ping in the player list.
- Uploaded skins for the local player and other Vanta clients.
- No blocks, items, commands or server-side behaviour; vanilla clients are
  unaffected.
