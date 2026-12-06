# Cosmetics

Cosmetics are split into three pieces:

```
server/   FastAPI + SQLite service (profiles, skins, presence, mod releases)
mod/      Fabric client mod for Minecraft 26.3 (tab list, badges, skins)
crates/   Launcher page, API client and instance sync
```

The launcher works without the mod: it can upload and preview a skin. The mod
adds the in-game parts and shares the uploaded skin with other Vanta players.

## Server

Requirements: Docker with the Compose plugin. The service listens on
`127.0.0.1:8787`; only the optional Caddy container is exposed publicly.

```sh
cd server
cp .env.example .env
# VANTA_SECRET and VANTA_ADMIN_TOKEN: openssl rand -hex 32
docker compose up -d --build
curl http://127.0.0.1:8787/health
```

Storage lives in the `vanta_data` volume (`vanta.db`, `skins/`, `mods/`). The
container runs as an unprivileged user and the database is never published.

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/health` | Liveness and schema check |
| `GET` | `/api/v1/client/version` | API, server, Minecraft and loader support |
| `GET` | `/api/v1/cosmetics` | Badge and branding catalog |
| `POST` | `/api/v1/auth/device` | Token for an offline UUID (unverified) |
| `POST` | `/api/v1/auth/minecraft` | Verify a Minecraft access token with Mojang |
| `GET` | `/api/v1/profile/{uuid}` | Public profile and skin metadata |
| `PUT` | `/api/v1/profile/{uuid}` | Update the caller's own profile |
| `POST` | `/api/v1/skins/upload` | Multipart PNG upload, validated and size-capped |
| `GET` | `/api/v1/skins/{uuid}` | PNG with `ETag`; supports `If-None-Match` |
| `DELETE` | `/api/v1/skins/{uuid}` | Remove the caller's skin |
| `POST` | `/api/v1/clients/heartbeat` | Presence from the mod |
| `GET` | `/api/v1/clients?uuids=…` | Presence, badge and model for up to 100 UUIDs |
| `GET` | `/api/v1/mod/latest?mc=&loader=` | Latest client build for a game version |
| `GET` | `/api/v1/mod/download/{file}` | Mod jar |
| `POST` | `/api/v1/admin/mods` | Publish a jar (`X-Vanta-Admin`) |

Tokens are HMAC-SHA256 bearer tokens with an expiry (`VANTA_TOKEN_TTL_DAYS`,
default 30). Writes verify that the token subject matches the UUID in the path.
Writes are rate limited per IP; reads use a higher bucket so a tab list full of
skins does not trip the limiter. Requests are logged as JSON on stdout.

PNG uploads are parsed as far as the chunk level: signature, CRCs, IHDR
geometry (64×64 or 64×32), bit depth 8, colour type 2/3/6, no interlacing,
IDAT present, exact end at IEND. The limit is 512 KiB (`VANTA_MAX_SKIN_BYTES`).
No image decoder runs on uploaded data.

### Publishing a mod build

```sh
docker compose exec -T api python -m app.manage publish-mod \
  /path/in/container/vanta-client-0.2.0+26.3.jar \
  --mc 26.3 --loader fabric --version 0.2.0 --notes "…"
```

The jar must first be copied into the container (`docker cp`) or written to the
volume. Publishing replaces older rows for the same game version and loader.

### HTTPS

The `caddy` service is behind the `tls` profile:

```sh
VANTA_HOST=api.getvanta.xyz docker compose --profile tls up -d
```

`api.getvanta.xyz` must resolve directly to the host (Cloudflare proxy off) so
Caddy can complete TLS-ALPN on port 443. Port 80 is left alone. During testing
without a DNS record, `VANTA_HOST=<ip>.sslip.io` gives a trusted certificate
without touching any zone.

## Client mod

The mod targets Minecraft 26.3 and Fabric Loader 0.20.1+ on Java 25. Its
branding font and textures are mod resources, so Fabric API's resource loader
must be installed for them to load; the launcher adds Fabric API automatically
when it installs the mod. Build against an installed client jar:

```sh
./mod/build.sh
# JAVA_HOME, VANTA_DATA, MC_JAR and the library paths can be overridden
```

The jar is written to `mod/dist/`. At runtime it reads
`config/vanta/config.json`:

```json
{
  "enabled": true,
  "apiUrl": "https://api.getvanta.xyz",
  "badges": true,
  "ping": true,
  "skins": true,
  "header": true,
  "refreshSeconds": 60
}
```

Presence is sent every refresh; the online player list is queried in one request
and skins are fetched with conditional requests keyed by their SHA-256 digest.
The local player's skin can be supplied without the API through
`config/vanta/local-skin.png` and `local-skin.model` (`classic` or `slim`); the
launcher writes both files into every Fabric instance when a skin is synced.

Mixins:

- `PlayerTabOverlayMixin` adds the Vanta mark to the header and a badge/ping to
  player names. Server text that already contains the bare `U+E000` mark is
  rebuilt with the bitmap-font style instead of being duplicated; the server's
  footer is left untouched.
- `PlayerInfoMixin` and `AbstractClientPlayerMixin` return uploaded skins.
- `MinecraftMixin` drives refresh, presence and the local skin check.

Skins are registered as dynamic textures on the render thread and stored in a
`PlayerSkin`. The texture is registered under the path the renderer asks for
(`textures/<asset>.png`, not the bare asset id); otherwise 26.3 renders the
player with the missing-texture colour. Text uses a bitmap font
(`vanta:gui/logo.png`) at `U+E000`; the mark is the same pixel V as the launcher
icon and is drawn in white.

## Launcher

The Cosmetics page is available from the sidebar once it compiles with the rest
of the Slint UI. It:

- Creates a device token on first use and stores it in the OS keychain.
- Pushes the model and client metadata, then downloads the current skin.
- Resolves the active account name through Mojang and uses that account's
  current skin when no Vanta skin has been uploaded. This also works for
  offline profiles that use the name of a real Minecraft account.
- Offers **Use account skin** to publish the resolved skin to Vanta and
  **Revert** to remove the uploaded skin and return to the account skin.
- Renders a flat character preview from the 64×64 texture.
- Writes `local-skin.png`/`local-skin.model` into Fabric and Quilt instances.
- Before launch, downloads the mod matching the instance's game version,
  verifies its SHA-256, removes older `vanta-client-*` builds and writes the
  instance `config/vanta/config.json`.

The API URL comes from `VANTA_API_URL` or `cosmetics_url` in the config file;
Settings only exposes the toggle for automatic mod installation. A failure to
reach the API never blocks a launch.

## Limitations

- Device tokens identify an offline UUID but are not proof of ownership. The
  Microsoft endpoint is implemented, but the launcher currently uses device
  auth for both account kinds, so `verified` stays false for now.
- Heartbeats are unauthenticated, so presence can be spoofed. They are only
  used for cosmetic display and expire after ten minutes without an update.
- Capes are represented in the API and catalog but not rendered; the list is
  intentionally empty so adding them later does not change the wire format.
- The mod is client-side. Servers may replace the tab list at any time; the
  header mixin merges rather than replaces server text, but a server can still
  overwrite it afterwards.
- Only Minecraft versions with a published jar are supported (currently 26.3),
  and only Fabric/Quilt instances are synced.
- Account skin lookup uses the public Mojang profile endpoints and the active
  username. An offline name that does not exist, or a rename that has not
  propagated, leaves the page without an account skin.
